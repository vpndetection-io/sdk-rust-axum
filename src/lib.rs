//! The official [axum](https://github.com/tokio-rs/axum) middleware for the
//! [VPNDetection](https://vpndetection.io) API.
//!
//! It classifies the visitor behind each request - VPN, residential proxy, Tor,
//! hosting, CDN, relay - and puts the answer on the request. Blocking is
//! opt-in.
//!
//! It is a [`tower_layer::Layer`], so it also wraps a tower service on its own,
//! as long as that service answers with axum's `Response`.
//!
//! ```no_run
//! use axum::{Router, routing::get};
//! use vpndetection_axum::{Found, VPNDetection};
//!
//! # async fn run() -> Result<(), Box<dyn std::error::Error>> {
//! let guard = VPNDetection::new(
//!     vpndetection::middleware::Options::new().api_key(std::env::var("VPNDETECTION_API_KEY")?),
//! )?;
//!
//! let app: Router = Router::new().route("/", get(hello)).layer(guard);
//!
//! async fn hello(Found(found): Found) -> &'static str {
//!     match found.result.as_ref().and_then(|r| r.is_vpn) {
//!         Some(true) => "Hello, VPN user",
//!         _ => "Hello",
//!     }
//! }
//! # Ok(())
//! # }
//! ```
//!
//! A lookup past the organization's quota is a failed one: `vpndetection`
//! raises `quota_exceeded`, so the request passes with no answer attached and no
//! condition evaluated (`fail_closed` refuses it), and the error is logged once
//! a minute through [`vpndetection::middleware::Options::on_error`].
//!
//! By default nothing is blocked. Every request carries a
//! [`vpndetection::middleware::Lookup`] and your own handlers decide what that
//! means - which is usually what you want, because whether a VPN visitor is a
//! problem depends entirely on what they are doing.
//!
//! # Where the client address comes from
//!
//! By default the middleware reads axum's [`axum::extract::ConnectInfo`], which
//! is the socket peer - and which is **absent unless you served the app with
//! [`axum::Router::into_make_service_with_connect_info`]**. Behind nginx, a
//! load balancer or a CDN, that peer is your proxy: a datacenter address, so a
//! hosting rule would block every visitor you have. Name your edge's header
//! instead:
//!
//! ```
//! # use vpndetection::middleware::Options;
//! Options::new().ip_selector(vpndetection::middleware::header("CF-Connecting-IP"));
//! ```

use std::collections::{BTreeSet, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use axum::extract::connect_info::MockConnectInfo;
use axum::extract::{ConnectInfo, MatchedPath};
use axum::response::{IntoResponse, Response};
use futures_util::future::BoxFuture;
use http::{Request, StatusCode};
use vpndetection::middleware::{ConditionError, Core, Lookup, Options, RequestView, Warn};

pub use vpndetection::middleware;

/// How a blocked request is answered, and which requests are classified at all.
///
/// Both are here rather than in [`Options`] because both need the framework's
/// own request type, which the shared core deliberately does not know.
type Blocked = Arc<dyn Fn(&http::request::Parts, &Lookup) -> Response + Send + Sync>;
type Skip = Arc<dyn Fn(&http::request::Parts) -> bool + Send + Sync>;

/// How often one reason for a `500` is logged, at most, per layer.
const LOG_EVERY: Duration = Duration::from_secs(60);

/// The middleware, as a [`tower_layer::Layer`].
///
/// `.layer(guard)` on a [`axum::Router`], or around any tower service that
/// answers with axum's `Response`.
///
/// A condition naming a member the plan does not serve, with
/// [`middleware::OnMissingField::Fail`], answers `500` with
/// `{"error":"internal error"}`, so a visitor learns nothing of your rule. The
/// reason goes to [`Options::on_error`], each one at most once a minute.
#[derive(Clone)]
pub struct VPNDetection {
    core: Core,
    on_blocked: Blocked,
    skip: Option<Skip>,
    failures: Failures,
}

impl VPNDetection {
    /// Builds the middleware, refusing a condition that constrains nothing and
    /// building a client when [`Options::client`] was not set.
    pub fn new(options: Options) -> Result<Self, vpndetection::Error> {
        let failures = Failures { on_error: options.on_error.clone(), logged: Arc::default() };
        Ok(Self { core: Core::new(options)?, on_blocked: Arc::new(refuse), skip: None, failures })
    }

    /// Answers a request the condition matched, replacing the `403`.
    ///
    /// The handler never runs either way.
    ///
    /// ```
    /// # use axum::response::IntoResponse;
    /// # use vpndetection::middleware::Options;
    /// # fn f() -> Result<(), vpndetection::Error> {
    /// vpndetection_axum::VPNDetection::new(Options::new())?
    ///     .on_blocked(|_parts, found| {
    ///         let why = found.result.as_ref().and_then(|r| r.vpn.as_ref());
    ///         (axum::http::StatusCode::FORBIDDEN, format!("{why:?}")).into_response()
    ///     });
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn on_blocked<F>(mut self, on_blocked: F) -> Self
    where
        F: Fn(&http::request::Parts, &Lookup) -> Response + Send + Sync + 'static,
    {
        self.on_blocked = Arc::new(on_blocked);
        self
    }

    /// Skip classification for a request entirely - health checks, static
    /// assets, anything an app-wide layer would otherwise pay for.
    #[must_use]
    pub fn skip<F>(mut self, skip: F) -> Self
    where
        F: Fn(&http::request::Parts) -> bool + Send + Sync + 'static,
    {
        self.skip = Some(Arc::new(skip));
        self
    }
}

impl<S> tower_layer::Layer<S> for VPNDetection {
    type Service = VPNDetectionService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        VPNDetectionService {
            inner,
            core: self.core.clone(),
            on_blocked: Arc::clone(&self.on_blocked),
            skip: self.skip.clone(),
            failures: self.failures.clone(),
        }
    }
}

/// What [`VPNDetection`] wraps a service in. You never name this type.
#[derive(Clone)]
pub struct VPNDetectionService<S> {
    inner: S,
    core: Core,
    on_blocked: Blocked,
    skip: Option<Skip>,
    failures: Failures,
}

impl<S, B> tower_service::Service<Request<B>> for VPNDetectionService<S>
where
    S: tower_service::Service<Request<B>, Response = Response> + Clone + Send + 'static,
    S::Future: Send + 'static,
    B: Send + 'static,
{
    type Response = Response;
    type Error = S::Error;
    type Future = BoxFuture<'static, Result<Response, S::Error>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request<B>) -> Self::Future {
        // The CLONE is the one that was polled ready; `self.inner` may not be.
        // Swapping rather than cloning in place is the tower idiom, and getting
        // it backwards is how a middleware calls a service that was never
        // readied.
        let clone = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, clone);
        let core = self.core.clone();
        let on_blocked = Arc::clone(&self.on_blocked);
        let skip = self.skip.clone();
        let failures = self.failures.clone();

        Box::pin(async move {
            let (mut parts, body) = request.into_parts();
            if skip.is_some_and(|skip| skip(&parts)) {
                return inner.call(Request::from_parts(parts, body)).await;
            }

            let found = {
                // Every line of a repeated header, joined as one list (RFC 9110
                // section 5.3): reading the first alone let a visitor's own
                // `X-Forwarded-For` line stand in front of the proxy's. A line
                // is read whatever bytes it holds, since dropping one a proxy
                // appended to a visitor's loses the visitor's address.
                let header = |name: &str| {
                    let mut lines = parts
                        .headers
                        .get_all(name)
                        .iter()
                        .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned());
                    let first = lines.next()?;
                    Some(lines.fold(first, |joined, line| joined + ", " + &line))
                };
                // As axum's own extractor reads it: the connection's address,
                // or the one a test put there with `MockConnectInfo`.
                let framework_ip = || {
                    let connected = parts.extensions.get::<ConnectInfo<SocketAddr>>();
                    let mocked = || parts.extensions.get::<MockConnectInfo<SocketAddr>>();
                    connected
                        .map(|ConnectInfo(addr)| *addr)
                        .or_else(|| mocked().map(|MockConnectInfo(addr)| *addr))
                        .map(|addr| addr.ip().to_string())
                };
                core.evaluate(&RequestView { header: &header, framework_ip: &framework_ip }).await
            };
            let found = match found {
                Ok(found) => found,
                // A condition naming a member the plan does not serve, with
                // OnMissingField::Fail. A LOOKUP failure never lands here: it
                // rides on Lookup::error and the visitor is let through.
                Err(error) => {
                    failures.log(&error, Instant::now());
                    return Ok(internal_error());
                }
            };

            if found.blocked {
                return Ok(on_blocked(&parts, &found));
            }
            parts.extensions.insert(found);
            inner.call(Request::from_parts(parts, body)).await
        })
    }
}

/// Where the reason for a `500` goes, shared by every clone of one layer.
#[derive(Clone)]
struct Failures {
    on_error: Option<Warn>,
    /// When each reason was last logged. The reasons are the condition's own
    /// members, so there are only so many of them.
    logged: Arc<Mutex<HashMap<String, Instant>>>,
}

impl Failures {
    /// Logs why a request was answered `500`, unless the same reason was logged
    /// within the last minute: which members are missing depends on the answer,
    /// so one reason must not silence another.
    fn log(&self, error: &ConditionError, now: Instant) {
        let error = error.to_string();
        let Ok(mut logged) = self.logged.lock() else { return };
        if logged.get(&error).is_some_and(|at| now.saturating_duration_since(*at) < LOG_EVERY) {
            return;
        }
        logged.insert(error.clone(), now);
        drop(logged);
        let reason = error.strip_prefix("vpndetection: ").unwrap_or(&error);
        let message = format!("a request was answered 500: {reason}");
        match &self.on_error {
            Some(log) => log(&message),
            None => eprintln!("[vpndetection] error: {message}"),
        }
    }
}

/// Prints why [`Found`] rejected, once for each route, named as the app wrote
/// it rather than as the visitor asked for it.
fn tell_not_behind_the_layer(route: Option<&MatchedPath>) {
    static TOLD: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let route = route.map_or("", MatchedPath::as_str);
    if !TOLD.lock().is_ok_and(|mut told| told.insert(route.to_owned())) {
        return;
    }
    let to = if route.is_empty() { String::new() } else { format!(" to {route}") };
    eprintln!(
        "[vpndetection] error: a request{to} was answered 500: the route is not behind the \
         VPNDetection layer, or `skip` claimed the request; extract MaybeFound instead"
    );
}

/// The body of a `500`, which tells a visitor nothing of the site's rule.
fn internal_error() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(http::header::CONTENT_TYPE, "application/json")],
        r#"{"error":"internal error"}"#,
    )
        .into_response()
}

fn refuse(_parts: &http::request::Parts, _found: &Lookup) -> Response {
    // Written out rather than serialized: one fixed object is not worth a
    // serde_json dependency in a crate that otherwise needs none.
    (
        StatusCode::FORBIDDEN,
        [(http::header::CONTENT_TYPE, "application/json")],
        r#"{"error":"access denied"}"#,
    )
        .into_response()
}

/// What the middleware found out about this visitor.
///
/// ```
/// use vpndetection_axum::Found;
///
/// async fn handler(Found(found): Found) -> String {
///     format!("{:?}", found.result.map(|r| r.is_vpn))
/// }
/// ```
///
/// Rejects with `500` when the middleware did not run for this route, which is
/// a wiring mistake rather than something a visitor can cause. Use
/// [`MaybeFound`] on a route that is deliberately outside the layer, or one
/// `skip` claims. The body says only `internal error`; the reason is printed to
/// standard error, once for each route.
#[derive(Debug, Clone)]
pub struct Found(pub Lookup);

/// [`Found`], for a route where the middleware may not have run.
#[derive(Debug, Clone)]
pub struct MaybeFound(pub Option<Lookup>);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Found {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<Lookup>().cloned().map(Self).ok_or_else(|| {
            tell_not_behind_the_layer(parts.extensions.get::<MatchedPath>());
            internal_error()
        })
    }
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for MaybeFound {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        Ok(Self(parts.extensions.get::<Lookup>().cloned()))
    }
}
