// The adapter through a real axum router, plus the shared conformance corpus
// asserted end to end rather than against the core directly.
//
// What is NOT here is the condition matrix, fail-open and the selectors: those
// are framework-independent and are asserted once for Rust, in the base SDK's
// tests/middleware.rs. Repeating them per adapter is how two adapters end up
// disagreeing about which copy is right.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use axum::Router;
use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::extract::{ConnectInfo, State};
use axum::response::IntoResponse;
use axum::routing::get;
use http::{Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt;
use vpndetection::middleware::{Condition, OnMissingField, Options, from_json, header, xff};
use vpndetection_axum::{Found, MaybeFound, VPNDetection};

const PUBLIC_IP: &str = "45.83.91.1";

/// A stub API, served by axum on a random port, that answers every lookup from
/// one body and records what it was asked about - so "never touched the
/// network" is asserted rather than assumed.
struct Api {
    base_url: String,
    asked: Arc<Mutex<Vec<String>>>,
    authorizations: Arc<Mutex<Vec<Option<String>>>>,
}

impl Api {
    async fn serving(body: Value, status: StatusCode) -> Self {
        Self::answering(body, status, Vec::new()).await
    }

    /// [`Api::serving`] with response headers of its own.
    async fn answering(body: Value, status: StatusCode, headers: Vec<(String, String)>) -> Self {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let authorizations = Arc::new(Mutex::new(Vec::new()));
        let app = Router::new().route("/{ip}", get(answer)).with_state(Canned {
            body,
            status,
            headers,
            asked: Arc::clone(&asked),
            authorizations: Arc::clone(&authorizations),
        });

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });
        Self { base_url: format!("http://{addr}"), asked, authorizations }
    }

    async fn ok(body: Value) -> Self {
        Self::serving(body, StatusCode::OK).await
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    fn authorizations(&self) -> Vec<Option<String>> {
        self.authorizations.lock().unwrap().clone()
    }

    /// The stub's options, with a key: a layer built without one warns of it.
    fn options(&self) -> Options {
        Options::new().base_url(&self.base_url).api_key("key")
    }
}

#[derive(Clone)]
struct Canned {
    body: Value,
    status: StatusCode,
    headers: Vec<(String, String)>,
    asked: Arc<Mutex<Vec<String>>>,
    authorizations: Arc<Mutex<Vec<Option<String>>>>,
}

async fn answer(
    State(canned): State<Canned>,
    axum::extract::Path(ip): axum::extract::Path<String>,
    headers: http::HeaderMap,
) -> impl IntoResponse {
    canned.asked.lock().unwrap().push(ip.clone());
    let authorization = headers.get(http::header::AUTHORIZATION);
    canned
        .authorizations
        .lock()
        .unwrap()
        .push(authorization.and_then(|v| v.to_str().ok()).map(str::to_owned));
    let mut body = canned.body.clone();
    if let Some(object) = body.as_object_mut() {
        object.insert("ip".into(), json!(ip));
    }
    let mut response = (canned.status, axum::Json(body)).into_response();
    for (name, value) in &canned.headers {
        let name: http::HeaderName = name.parse().expect("a header name");
        response.headers_mut().insert(name, value.parse().expect("a header value"));
    }
    response
}

/// An app whose one handler reports back what the middleware attached.
fn app(guard: VPNDetection) -> Router {
    Router::new()
        .route(
            "/{*rest}",
            get(|found: MaybeFound| async move {
                let MaybeFound(found) = found;
                axum::Json(json!({
                    "attached": found.is_some(),
                    "ip": found.as_ref().and_then(|f| f.ip.clone()),
                    "is_vpn": found.as_ref().and_then(|f| f.result.as_ref()).and_then(|r| r.is_vpn),
                    "is_bogon": found.as_ref().and_then(|f| f.result.as_ref()).map(|r| r.is_bogon),
                    "error": found.as_ref().and_then(|f| f.error.as_ref()).map(|e| e.to_string()),
                }))
            }),
        )
        .layer(guard)
}

/// One request through the whole stack. `peer` is what
/// `into_make_service_with_connect_info` would have put there.
async fn call(
    app: Router,
    path: &str,
    peer: Option<&str>,
    headers: &[(&str, &str)],
) -> (StatusCode, Value) {
    let mut request = Request::builder().uri(path);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut request = request.body(Body::empty()).expect("request");
    if let Some(peer) = peer {
        let addr: SocketAddr = format!("{peer}:54321").parse().expect("peer");
        request.extensions_mut().insert(ConnectInfo(addr));
    }
    let answer = app.oneshot(request).await.expect("call");
    let status = answer.status();
    let bytes = axum::body::to_bytes(answer.into_body(), 64 * 1024).await.expect("body");
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn guard(options: Options) -> VPNDetection {
    VPNDetection::new(options).expect("build")
}

#[tokio::test]
async fn enriches_the_request_and_leaves_the_decision_to_the_handler() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let app = app(guard(api.options()));

    let (status, body) = call(app, "/anything", Some(PUBLIC_IP), &[]).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["attached"], json!(true));
    assert_eq!(body["is_vpn"], json!(true));
    assert_eq!(body["ip"], json!(PUBLIC_IP));
    assert_eq!(api.asked(), vec![PUBLIC_IP]);
}

#[tokio::test]
async fn blocks_before_the_handler_runs() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let app = app(guard(api.options().block_condition(vec![Condition::from([("is_vpn", true)])])));

    let (status, body) = call(app, "/anything", Some(PUBLIC_IP), &[]).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({ "error": "access denied" }));
    assert!(body.get("attached").is_none(), "the handler answered a blocked request");
}

#[tokio::test]
async fn on_blocked_replaces_the_refusal() {
    let api = Api::ok(json!({ "is_vpn": true, "vpn": { "provider": "nordvpn" } })).await;
    let app = app(guard(api.options().block_condition(vec![Condition::from([("is_vpn", true)])]))
        .on_blocked(|_parts, found| {
            let provider = found
                .result
                .as_ref()
                .and_then(|r| r.vpn.as_ref())
                .and_then(|v| v.provider.clone())
                .unwrap_or_default();
            (StatusCode::from_u16(451).expect("status"), provider).into_response()
        }));

    let answer = app
        .oneshot({
            let mut request = Request::builder().uri("/x").body(Body::empty()).expect("request");
            request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([45, 83, 91, 1], 1))));
            request
        })
        .await
        .expect("call");

    assert_eq!(answer.status().as_u16(), 451);
    let bytes = axum::body::to_bytes(answer.into_body(), 1024).await.expect("body");
    assert_eq!(&bytes[..], b"nordvpn");
}

#[tokio::test]
async fn skip_leaves_the_request_untouched() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let app = app(guard(api.options().block_condition(vec![Condition::from([("is_vpn", true)])]))
        .skip(|parts| parts.uri.path().starts_with("/healthz")));

    let (status, body) = call(app, "/healthz/live", Some(PUBLIC_IP), &[]).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["attached"], json!(false));
    assert!(api.asked().is_empty());
}

#[tokio::test]
async fn a_failing_lookup_lets_the_visitor_through() {
    let api = Api::serving(json!({ "error": "boom" }), StatusCode::INTERNAL_SERVER_ERROR).await;
    let app = app(guard(
        api.options().retries(0).block_condition(vec![Condition::from([("is_vpn", true)])]),
    ));

    let (status, body) = call(app, "/x", Some(PUBLIC_IP), &[]).await;

    assert_eq!(status, StatusCode::OK, "our outage must not become theirs");
    assert!(body["error"].as_str().expect("an error").contains("server_error"));
}

// The test that matters. Every other assertion here would pass whether or not
// the selector is right, because a direct connection has nothing to confuse.
#[tokio::test]
async fn a_forged_x_forwarded_for_is_ignored_by_default() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let default = app(guard(api.options()));

    let (_, body) = call(default, "/x", Some("10.0.0.7"), &[("X-Forwarded-For", PUBLIC_IP)]).await;

    assert_eq!(body["ip"], json!("10.0.0.7"), "ConnectInfo is the socket peer, not the header");
    assert_eq!(body["is_bogon"], json!(true));
    assert!(api.asked().is_empty(), "and a bogon is answered locally, so nothing was asked");

    let trusting = Api::ok(json!({ "is_vpn": true })).await;
    let explicit = app(guard(trusting.options().ip_selector(xff(0))));
    let (_, body) = call(explicit, "/x", Some("10.0.0.7"), &[("X-Forwarded-For", PUBLIC_IP)]).await;
    assert_eq!(body["ip"], json!(PUBLIC_IP));
    assert_eq!(trusting.asked(), vec![PUBLIC_IP]);
}

#[tokio::test]
async fn a_header_selector_reads_the_edge_that_writes_it() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let app = app(guard(api.options().ip_selector(header("CF-Connecting-IP"))));

    call(app, "/x", Some("10.0.0.7"), &[("CF-Connecting-IP", "45.83.91.9")]).await;

    assert_eq!(api.asked(), vec!["45.83.91.9"]);
}

// Some proxies forward a visitor as `address:port`. Read as written it was no
// address, so the lookup failed and the visitor was let in.
#[tokio::test]
async fn an_address_a_proxy_wrote_with_its_port_is_still_refused() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let condition = from_json(&json!({ "is_vpn": true })).expect("condition");
    let guard = guard(api.options().block_condition(condition).ip_selector(xff(0)));
    let forwarded = [("x-forwarded-for", "45.83.91.1:51234")];

    let (status, _) = call(app(guard), "/anything", Some("10.0.0.1"), &forwarded).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(api.asked(), vec![PUBLIC_IP]);
}

/// A visitor can write any text into a header a selector trusts: `myip` there
/// was looked up as the server's own address.
#[tokio::test]
async fn a_selectors_text_that_is_no_address_is_never_sent() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let guarded = |fail_closed| {
        let options = api
            .options()
            .ip_selector(header("X-Client-IP"))
            .block_condition(vec![Condition::from([("is_vpn", true)])])
            .fail_closed(fail_closed);
        app(guard(options))
    };

    for text in ["myip", "batch", "example.com", "8.8.8.8:https"] {
        let forged = [("X-Client-IP", text)];
        let (status, body) = call(guarded(false), "/x", Some(PUBLIC_IP), &forged).await;
        assert_eq!(status, StatusCode::OK, "{text}: {body}");
        let error = body["error"].as_str().unwrap_or_default();
        assert!(error.contains("not a valid IP address"), "{text}: {body}");
        let (status, _) = call(guarded(true), "/x", Some(PUBLIC_IP), &forged).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{text}, fail_closed");
    }
    assert_eq!(api.asked(), Vec::<String>::new());
}

/// An entry of an any-of list that names nothing is ignored: it used to match
/// anything, so this condition refused a server on port 80.
#[tokio::test]
async fn an_any_of_entry_that_names_nothing_refuses_nobody_more() {
    let condition = json!({ "web": [{ "port": 443 }, { "port": null }] });
    for (port, want) in [(80, StatusCode::OK), (443, StatusCode::FORBIDDEN)] {
        let api = Api::ok(json!({
            "web": [{
                "port": port, "tls_ok": true, "session_ok": true, "status_code": 200,
                "server": "nginx", "location": "", "title": "", "cert_subject_cn": "",
                "cert_subject_o": "", "cert_issuer_dn": "", "cert_browser_trusted": false,
                "tls_version": "TLSv1.3", "first_seen": "2026-12-01", "last_seen": "2026-12-20",
            }]
        }))
        .await;
        let options = api.options().block_condition(from_json(&condition).expect("readable"));
        let (status, body) = call(app(guard(options)), "/x", Some(PUBLIC_IP), &[]).await;
        assert_eq!(status, want, "port {port}: {body}");
        assert_eq!(api.asked(), vec![PUBLIC_IP], "port {port}");
    }
}

#[tokio::test]
async fn depth_counts_trusted_hops_from_the_right() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let app = app(guard(api.options().ip_selector(xff(1))));

    call(
        app,
        "/x",
        Some("10.0.0.7"),
        &[("X-Forwarded-For", "45.83.91.1, 70.41.3.18, 150.172.238.178")],
    )
    .await;

    assert_eq!(api.asked(), vec!["150.172.238.178"]);
}

/// A proxy that adds a line of its own rather than appending to the visitor's
/// leaves two `X-Forwarded-For` lines, one list (RFC 9110 section 5.3): the
/// visitor's forged first line is not the trusted hop. Through 5.0.0 only the
/// first line was read.
#[tokio::test]
async fn a_repeated_x_forwarded_for_reads_as_one_list() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let app = app(guard(api.options().ip_selector(xff(1))));

    call(
        app,
        "/x",
        Some("10.0.0.7"),
        &[("X-Forwarded-For", PUBLIC_IP), ("X-Forwarded-For", "146.70.116.130")],
    )
    .await;

    assert_eq!(api.asked(), vec!["146.70.116.130"]);
}

// Serving without into_make_service_with_connect_info leaves no peer at all,
// which is a wiring mistake the middleware has to survive rather than panic on.
#[tokio::test]
async fn no_connect_info_warns_and_lets_the_visitor_through() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let warned = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&warned);
    let app = app(guard(
        api.options().block_condition(vec![Condition::from([("is_vpn", true)])]).on_warn(Arc::new(
            move |_| {
                counter.fetch_add(1, Ordering::SeqCst);
            },
        )),
    ));

    let (status, body) = call(app, "/x", None, &[]).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body["error"].as_str().expect("an error").contains("no client address"));
    assert_eq!(warned.load(Ordering::SeqCst), 1);
    assert!(api.asked().is_empty());
}

// An answer that leaves out `is_vpn` reads it absent, and a condition on it is a
// plan gap, warned once and never matched, so the request passes.
#[tokio::test]
async fn a_condition_on_an_is_vpn_the_answer_lacks_is_a_plan_gap() {
    let api = Api::ok(json!({ "is_relay": false, "is_tor": false })).await;
    let warnings = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&warnings);
    let guard = guard(
        api.options()
            .block_condition(vec![Condition::from([("is_vpn", true)])])
            .on_warn(Arc::new(move |m: &str| sink.lock().unwrap().push(m.to_owned()))),
    );

    for _ in 0..2 {
        let (status, body) = call(app(guard.clone()), "/x", Some(PUBLIC_IP), &[]).await;

        assert_eq!(status, StatusCode::OK, "a verdict the answer lacks never matches");
        assert_eq!(body["is_vpn"], Value::Null, "the public type reads it absent");
    }

    let warned = warnings.lock().unwrap();
    assert_eq!(warned.len(), 1, "warned once: {warned:?}");
    assert!(warned[0].contains("is_vpn"), "named: {}", warned[0]);
    assert_eq!(api.asked(), vec![PUBLIC_IP], "the second request came from the cache");
}

/// A header line holding bytes past ASCII is still read. Through 5.0.6 it was
/// dropped whole, so a visitor who wrote one into `X-Forwarded-For` ahead of a
/// proxy that appends to it had the proxy looked up instead of them.
#[tokio::test]
async fn a_header_line_holding_bytes_past_ascii_is_still_read() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let options = api
        .options()
        .ip_selector(xff(1))
        .block_condition(vec![Condition::from([("is_vpn", true)])]);
    let app = app(guard(options));
    let mut request = Request::builder().uri("/x").body(Body::empty()).expect("request");
    let line = http::HeaderValue::from_bytes(b"\xc3\xa9, 45.83.91.1").expect("a header");
    request.headers_mut().insert("x-forwarded-for", line);
    request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([10, 0, 0, 7], 443))));

    let answer = app.oneshot(request).await.expect("call");

    assert_eq!(answer.status(), StatusCode::FORBIDDEN);
    assert_eq!(api.asked(), vec![PUBLIC_IP]);
}

/// A `500` names nothing to the visitor. The reason goes to standard error,
/// read here from a process of its own, and once however many requests meet it.
/// Through 5.0.6 the body said which layer and extractor the site runs.
#[tokio::test]
async fn found_rejects_where_the_layer_is_not_mounted() {
    if std::env::var_os("FOUND_CHILD").is_none() {
        let child = std::process::Command::new(std::env::current_exe().expect("this test binary"))
            .args(["--exact", "found_rejects_where_the_layer_is_not_mounted", "--nocapture"])
            .env("FOUND_CHILD", "1")
            .output()
            .expect("run");
        let stderr = String::from_utf8_lossy(&child.stderr);
        assert!(child.status.success(), "{stderr}");
        assert_eq!(stderr.matches("extract MaybeFound instead").count(), 2, "{stderr}");
        for route in ["a request to /answers/{id} was", "a request to /b was"] {
            assert_eq!(stderr.matches(route).count(), 1, "{route}: {stderr}");
        }
        assert!(!stderr.contains("/answers/7"), "the visitor's path: {stderr}");
        return;
    }
    let unguarded: Router = Router::new()
        .route("/answers/{id}", get(|Found(_): Found| async { "unreachable" }))
        .route("/b", get(|Found(_): Found| async { "unreachable" }));

    for path in ["/answers/7", "/answers/7", "/b"] {
        let (status, body) = call(unguarded.clone(), path, Some(PUBLIC_IP), &[]).await;

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "a wiring mistake, not a visitor's");
        assert_eq!(body, json!({ "error": "internal error" }));
    }
}

/// With `OnMissingField::Fail`, a visitor is told nothing of the rule, and the
/// developer finds the member in the log, once. Through 5.0.6 it was the
/// reverse: the body named it and nothing was logged.
#[tokio::test]
async fn a_failed_condition_names_the_member_to_the_log_and_not_to_the_visitor() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let errors = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&errors);
    let guard = guard(
        api.options()
            .block_condition(vec![Condition::from([("is_hosting", true)])])
            .on_missing_field(OnMissingField::Fail)
            .on_error(Arc::new(move |m: &str| sink.lock().unwrap().push(m.to_owned()))),
    );

    for _ in 0..3 {
        let (status, body) = call(app(guard.clone()), "/x", Some(PUBLIC_IP), &[]).await;

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body, json!({ "error": "internal error" }));
    }

    let errors = errors.lock().unwrap();
    assert_eq!(errors.len(), 1, "once a minute, not once a request: {errors:?}");
    assert!(errors[0].contains("is_hosting"), "{}", errors[0]);
    assert!(errors[0].starts_with("a request was answered 500: block_condition"), "{errors:?}");
}

/// One reason must not silence another: which member a request meets depends on
/// its answer and on the agent it sent.
#[tokio::test]
async fn each_reason_for_a_500_is_logged() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let errors = Lines::default();
    let sink = Arc::clone(&errors);
    let guard = guard(
        api.options()
            .allow_bots(true)
            .block_condition(vec![Condition::from([("is_hosting", true)])])
            .on_missing_field(OnMissingField::Fail)
            .on_error(Arc::new(move |m: &str| sink.lock().unwrap().push(m.to_owned()))),
    );
    let crawler = [("User-Agent", "Googlebot/2.1")];

    for headers in [&crawler[..], &[], &crawler[..], &[]] {
        let (status, _) = call(app(guard.clone()), "/x", Some(PUBLIC_IP), headers).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    }

    let errors = errors.lock().unwrap();
    assert_eq!(errors.len(), 2, "each reason once: {errors:?}");
    assert!(errors[0].contains("user_agent"), "{errors:?}");
    assert!(errors[1].contains("is_hosting"), "{errors:?}");
}

/// axum's own `ConnectInfo` extractor falls back to `MockConnectInfo`, and so
/// does the layer, so an app tested the way axum documents is checked in its
/// tests. A real connection's address wins over the mock.
#[tokio::test]
async fn mock_connect_info_is_read_as_axum_reads_it() {
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let refusing = api.options().block_condition(vec![Condition::from([("is_vpn", true)])]);
    let mocked =
        app(guard(refusing)).layer(MockConnectInfo(SocketAddr::from(([45, 83, 91, 1], 443))));

    let (status, _) = call(mocked.clone(), "/x", None, &[]).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(api.asked(), vec![PUBLIC_IP]);

    let (status, _) = call(mocked, "/x", Some("146.70.116.130"), &[]).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(api.asked(), vec![PUBLIC_IP, "146.70.116.130"]);
}

fn corpus_middleware() -> Value {
    let corpus: Value =
        serde_json::from_str(include_str!("../testdata/testdata.json")).expect("the corpus");
    corpus["middleware"].clone()
}

type Lines = Arc<Mutex<Vec<String>>>;

fn lines() -> (Lines, vpndetection::middleware::Warn) {
    let seen = Lines::default();
    let sink = Arc::clone(&seen);
    (seen, Arc::new(move |m: &str| sink.lock().unwrap().push(m.to_owned())))
}

/// A failed lookup lets the visitor through, or `fail_closed` refuses it, and is
/// told once a minute: a refused key as an error, a passing failure as a
/// warning, a bad request nowhere.
#[tokio::test]
async fn corpus_failed_lookups_are_told_once_a_minute() {
    let case = corpus_middleware()["failedLookups"].clone();
    let condition = from_json(&case["condition"]).expect("a readable condition");
    for failed in case["cases"].as_array().expect("cases") {
        let name = failed["name"].as_str().expect("a name");
        let status = failed["status"].as_u64().expect("a status") as u16;
        let headers = failed["headers"]
            .as_object()
            .expect("headers")
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().expect("a header").to_owned()))
            .collect::<Vec<_>>();
        for (fail_closed, want) in [(false, StatusCode::OK), (true, StatusCode::FORBIDDEN)] {
            let status = StatusCode::from_u16(status).expect("a status");
            let api = Api::answering(failed["body"].clone(), status, headers.clone()).await;
            let (errors, on_error) = lines();
            let (warnings, on_warn) = lines();
            let options = api
                .options()
                .block_condition(condition.clone())
                .fail_closed(fail_closed)
                .on_error(on_error)
                .on_warn(on_warn);
            let guard = guard(options);

            for _ in 0..3 {
                let (status, body) = call(app(guard.clone()), "/x", Some(PUBLIC_IP), &[]).await;
                assert_eq!(status, want, "{name}");
                if !fail_closed {
                    assert_eq!(body["is_vpn"], Value::Null, "{name}: no answer is attached");
                    assert!(body["error"].is_string(), "{name}: {body}");
                }
            }

            let errors = errors.lock().unwrap().clone();
            let warnings = warnings.lock().unwrap().clone();
            if failed["log"].is_null() {
                assert!(errors.is_empty() && warnings.is_empty(), "{name}: {errors:?}");
                continue;
            }
            let (told, other) = if failed["log"]["level"] == "error" {
                (errors, warnings)
            } else {
                (warnings, errors)
            };
            assert_eq!((told.len(), other.len()), (1, 0), "{name}: {told:?} {other:?}");
            let names = failed["log"]["names"].as_str().expect("names");
            assert!(told[0].contains(names), "{name}: {}", told[0]);
            for said in failed["body"].as_object().expect("a body").values() {
                assert!(!told[0].contains(said.as_str().expect("text")), "{name}: {}", told[0]);
            }
            assert!(!told[0].contains(PUBLIC_IP), "{name}: {}", told[0]);
        }
    }
}

/// A layer built with no key, or a blank one, says so once and still checks
/// visitors. A caller's own client is theirs to judge.
#[tokio::test]
async fn corpus_a_layer_built_with_no_key_warns_once() {
    let case = corpus_middleware()["noKey"].clone();
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let names = case["names"].as_str().expect("names");
    for key in case["keys"].as_array().expect("keys") {
        let (warnings, on_warn) = lines();
        let mut options = Options::new().base_url(&api.base_url).on_warn(on_warn);
        if let Some(key) = key.as_str() {
            options = options.api_key(key);
        }
        let guard = guard(options);
        for _ in 0..2 {
            let (_, body) = call(app(guard.clone()), "/x", Some(PUBLIC_IP), &[]).await;
            assert_eq!(body["is_vpn"], json!(true), "{key}: {body}");
        }
        let warnings = warnings.lock().unwrap();
        assert_eq!(json!(warnings.len()), case["warnings"], "{key}: {warnings:?}");
        assert!(warnings[0].contains(names), "{}", warnings[0]);
        assert!(warnings[0].contains("https://app.vpndetection.io"), "{}", warnings[0]);
    }

    let client = vpndetection::Client::builder().base_url(&api.base_url).build().expect("build");
    let (warnings, on_warn) = lines();
    guard(Options::new().client(client).on_warn(on_warn));
    assert!(warnings.lock().unwrap().is_empty(), "{:?}", warnings.lock());
}

/// The text after an address's `%` is the visitor's, so the warning of a client
/// address that is not public names the address without it.
#[tokio::test]
async fn corpus_a_zoned_address_is_named_without_its_zone() {
    let case = corpus_middleware()["bogonWarning"]["zoned"].clone();
    let ip = case["ip"].as_str().expect("an ip").to_owned();
    let api = Api::ok(json!({ "is_vpn": true })).await;
    let (warnings, on_warn) = lines();
    let selected = ip.clone();
    let options = api
        .options()
        .ip_selector(Arc::new(move |_: &vpndetection::middleware::RequestView<'_>| {
            Some(selected.clone())
        }))
        .on_warn(on_warn);

    call(app(guard(options)), "/x", Some(PUBLIC_IP), &[]).await;

    let warnings = warnings.lock().unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains(case["names"].as_str().expect("names")), "{}", warnings[0]);
    assert!(!warnings[0].contains(ip.split_once('%').expect("a zone").1), "{:?}", warnings[0]);
    assert!(api.asked().is_empty());
}

/// Built exactly as the README builds it, an API key and nothing else, and
/// served through `into_make_service_with_connect_info` on a real socket.
/// Every other test here hands the layer a stub's base URL. The visitor is the
/// loopback, a bogon answered locally, so the default API is never asked.
#[tokio::test]
async fn the_readme_build_serves_a_request() {
    for options in [Options::new().api_key("key"), Options::new()] {
        let guard = VPNDetection::new(options).expect("build");
        let app = Router::new()
            .route(
                "/",
                get(|Found(found): Found| async move {
                    let result = found.result.as_ref().expect("a result");
                    format!("bogon={} vpn={:?}", result.is_bogon, result.is_vpn)
                }),
            )
            .layer(guard);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
                .await
                .expect("serve");
        });

        let mut socket = tokio::net::TcpStream::connect(addr).await.expect("connect");
        socket
            .write_all(b"GET / HTTP/1.1\r\nHost: app\r\nConnection: close\r\n\r\n")
            .await
            .expect("send");
        let mut answer = String::new();
        socket.read_to_string(&mut answer).await.expect("read");

        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        assert!(answer.ends_with("bogon=true vpn=Some(false)"), "{answer}");
    }
}

/// The README's build again, from a PUBLIC peer with a forged
/// `X-Forwarded-For`, the lookup answered by a recording stub: a layer that
/// dropped the key, or read the header by default, would pass the test above,
/// since a loopback peer is answered with no request.
#[tokio::test]
async fn the_readme_key_reaches_the_api_for_a_public_peer() {
    for (options, sent) in
        [(Options::new().api_key("key"), Some("Bearer key")), (Options::new(), None)]
    {
        let api = Api::ok(json!({ "is_vpn": false })).await;
        let app = app(VPNDetection::new(options.base_url(&api.base_url)).expect("build"));

        let (status, body) =
            call(app, "/x", Some(PUBLIC_IP), &[("X-Forwarded-For", "1.1.1.1")]).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body["ip"],
            json!(PUBLIC_IP),
            "the default is the socket peer, never the header"
        );
        assert_eq!(body["is_vpn"], json!(false));
        assert_eq!(api.asked(), vec![PUBLIC_IP]);
        assert_eq!(
            api.authorizations(),
            vec![sent.map(str::to_owned)],
            "the key must reach the API"
        );
    }
}

#[tokio::test]
async fn corpus_conditions() {
    let corpus: Value =
        serde_json::from_str(include_str!("../testdata/testdata.json")).expect("the corpus");
    for case in corpus["middleware"]["conditions"].as_array().expect("conditions") {
        let why = format!("{}: {}", case["name"], case["why"]);
        let bogon = case["bogon"].as_str();
        let ip = bogon
            .or_else(|| case["body"]["ip"].as_str())
            .expect("every case names an address")
            .to_owned();
        let mut body = case["body"].clone();
        if let Some(object) = body.as_object_mut() {
            object.remove("ip");
        }
        let api = Api::ok(if body.is_object() { body } else { json!({}) }).await;

        let warnings = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&warnings);
        let app = app(guard(
            api.options()
                .block_condition(from_json(&case["condition"]).expect("a readable condition"))
                .ip_selector({
                    let ip = ip.clone();
                    Arc::new(move |_: &vpndetection::middleware::RequestView<'_>| Some(ip.clone()))
                })
                .on_warn(Arc::new(move |m: &str| sink.lock().unwrap().push(m.to_owned()))),
        ));

        let (status, _) = call(app, "/x", None, &[]).await;

        let blocked = case["expect"]["blocked"].as_bool().expect("blocked");
        assert_eq!(status, if blocked { StatusCode::FORBIDDEN } else { StatusCode::OK }, "{why}");

        let missing = case["expect"]["missing"].as_array().expect("missing");
        let reported: Vec<String> = warnings
            .lock()
            .unwrap()
            .iter()
            .filter(|w| w.contains("does not include"))
            .cloned()
            .collect();
        assert_eq!(reported.len(), usize::from(!missing.is_empty()), "{why}");
        for member in missing {
            assert!(reported[0].contains(member.as_str().expect("a member")), "{why}");
        }
    }
}

// The base refuses these in Core::new, and this pins that the adapter's own
// constructor reaches that check rather than building a guard that blocks every
// request.
#[test]
fn corpus_refuses_a_condition_that_constrains_nothing() {
    let corpus: Value =
        serde_json::from_str(include_str!("../testdata/testdata.json")).expect("the corpus");
    let cases = corpus["middleware"]["invalidConditions"].as_array().expect("invalidConditions");
    assert!(!cases.is_empty());
    for case in cases {
        let why = format!("{}: {}", case["name"], case["why"]);
        let condition = from_json(&case["condition"]).expect("a readable condition");
        let Err(error) = VPNDetection::new(Options::new().block_condition(condition)) else {
            panic!("accepted a condition that constrains nothing ({why})");
        };
        assert!(error.to_string().contains("constrains nothing"), "{why}");
    }
}

/// A capped lookup is a failed one: the visitor passes with nothing attached and
/// no condition evaluated, `fail_closed` refuses it, and the error is logged once
/// however many requests are capped, naming `quota_exceeded`.
#[tokio::test]
async fn a_capped_lookup_is_a_failed_lookup() {
    let corpus: Value =
        serde_json::from_str(include_str!("../testdata/testdata.json")).expect("the corpus");
    let case = &corpus["middleware"]["capped"];
    let condition = from_json(&case["condition"]).expect("a readable condition");
    let names = case["expect"]["log"]["names"].as_str().expect("names").to_owned();

    for (fail_closed, want) in [(false, StatusCode::OK), (true, StatusCode::FORBIDDEN)] {
        let api = Api::ok(case["body"].clone()).await;
        let errors = Arc::new(Mutex::new(Vec::<String>::new()));
        let warnings = Arc::new(Mutex::new(Vec::<String>::new()));
        let (error_sink, warn_sink) = (Arc::clone(&errors), Arc::clone(&warnings));
        let guard = guard(
            api.options()
                .block_condition(condition.clone())
                .fail_closed(fail_closed)
                .on_error(Arc::new(move |m: &str| error_sink.lock().unwrap().push(m.to_owned())))
                .on_warn(Arc::new(move |m: &str| warn_sink.lock().unwrap().push(m.to_owned()))),
        );

        for round in 0..3 {
            let (status, body) = call(app(guard.clone()), "/x", Some(PUBLIC_IP), &[]).await;

            assert_eq!(status, want, "fail_closed {fail_closed}, round {round}");
            if !fail_closed {
                assert_eq!(body["is_vpn"], Value::Null, "no answer is attached");
                assert!(
                    body["error"].as_str().expect("an error").contains("quota_exceeded"),
                    "{body}"
                );
            }
        }
        let errors = errors.lock().unwrap();
        assert_eq!(errors.len(), 1, "once a minute, not once a request: {errors:?}");
        assert!(errors[0].contains(&names), "naming quota_exceeded: {}", errors[0]);
        assert!(warnings.lock().unwrap().is_empty(), "no condition was evaluated");
    }
}

/// A key past its quota gets a `429` with no answer, the same failed lookup as a
/// capped one: the visitor passes with nothing attached, `fail_closed` refuses
/// it, and the error is logged once however many requests are refused, naming
/// `quota_exceeded`. A failure that is not a spent quota writes no such line.
#[tokio::test]
async fn a_spent_quota_is_a_failed_lookup() {
    let corpus: Value =
        serde_json::from_str(include_str!("../testdata/testdata.json")).expect("the corpus");
    let case = &corpus["middleware"]["quotaSpent"];
    let spent = StatusCode::from_u16(case["status"].as_u64().expect("a status") as u16).unwrap();
    assert_eq!(spent, StatusCode::TOO_MANY_REQUESTS);
    let condition = from_json(&case["condition"]).expect("a readable condition");
    let names = case["expect"]["log"]["names"].as_str().expect("names").to_owned();
    let said = case["body"]["error"].as_str().expect("the API's message").to_owned();

    for (fail_closed, want) in [(false, StatusCode::OK), (true, StatusCode::FORBIDDEN)] {
        let api = Api::serving(case["body"].clone(), spent).await;
        let errors = Arc::new(Mutex::new(Vec::<String>::new()));
        let warnings = Arc::new(Mutex::new(Vec::<String>::new()));
        let (error_sink, warn_sink) = (Arc::clone(&errors), Arc::clone(&warnings));
        let guard = guard(
            api.options()
                .block_condition(condition.clone())
                .fail_closed(fail_closed)
                .on_error(Arc::new(move |m: &str| error_sink.lock().unwrap().push(m.to_owned())))
                .on_warn(Arc::new(move |m: &str| warn_sink.lock().unwrap().push(m.to_owned()))),
        );

        for round in 0..3 {
            let (status, body) = call(app(guard.clone()), "/x", Some(PUBLIC_IP), &[]).await;

            assert_eq!(status, want, "fail_closed {fail_closed}, round {round}");
            if !fail_closed {
                assert_eq!(body["is_vpn"], Value::Null, "no answer is attached");
                assert!(
                    body["error"].as_str().expect("an error").contains("quota_exceeded"),
                    "{body}"
                );
            }
        }
        assert_eq!(api.asked().len(), 3, "a spent quota is never retried");
        let errors = errors.lock().unwrap();
        assert_eq!(errors.len(), 1, "once a minute, not once a request: {errors:?}");
        assert!(errors[0].contains(&names), "naming quota_exceeded: {}", errors[0]);
        assert!(errors[0].contains(&said), "saying what the API said: {}", errors[0]);
        assert!(warnings.lock().unwrap().is_empty(), "no condition was evaluated");
    }

    // An outage is a failed lookup too, and not this line.
    let api = Api::serving(json!({ "error": "down" }), StatusCode::INTERNAL_SERVER_ERROR).await;
    let errors = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&errors);
    let guard = guard(
        api.options()
            .block_condition(condition)
            .on_error(Arc::new(move |m: &str| sink.lock().unwrap().push(m.to_owned()))),
    );
    let (status, body) = call(app(guard), "/x", Some(PUBLIC_IP), &[]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["error"].is_string(), "the outage is on Lookup::error: {body}");
    assert!(errors.lock().unwrap().is_empty(), "an outage writes no quota line");
}

#[test]
fn an_empty_block_condition_list_is_refused_but_an_unset_option_is_valid() {
    VPNDetection::new(Options::new().api_key("key")).expect("no block condition");
    let empty = from_json(&json!([])).expect("an empty list");
    let Err(error) = VPNDetection::new(Options::new().api_key("key").block_condition(empty)) else {
        panic!("accepted an empty block condition list");
    };
    assert!(error.to_string().contains("constrains nothing"), "{error}");
}
