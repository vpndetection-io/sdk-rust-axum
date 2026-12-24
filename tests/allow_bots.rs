// `allow_bots` through a real axum router, built as the README builds it: the
// request's own User-Agent reaches the API, and a verified crawler passes the
// condition it otherwise meets. Every peer is a PUBLIC address, since a bogon
// is answered locally and would pass all of this vacuously. The per-address
// bound and the agents never sent run with the client's cache off, or a repeat
// never reaches the stub.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::routing::get;
use http::{Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt;
use vpndetection::Client;
use vpndetection::middleware::{Condition, OnMissingField, Options};
use vpndetection_axum::{MaybeFound, VPNDetection};

const PEER: &str = "66.249.66.1";
const GOOGLEBOT: &str = "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)";

/// The `user_agent` and the key each lookup carried.
type Seen = Arc<Mutex<Vec<(Option<String>, Option<String>)>>>;

/// A stub API answering every lookup with one verdict (or, given a bare answer,
/// each lookup carrying an agent with the verdict and one carrying none with
/// that), recording what each lookup carried.
#[derive(Clone)]
struct Api {
    verdict: Option<&'static str>,
    /// The `bot` member a lookup carrying no agent is answered with.
    bare_bot: Option<Value>,
    seen: Seen,
    ips: Arc<Mutex<Vec<String>>>,
}

impl Api {
    async fn start(verdict: Option<&'static str>) -> (String, Self) {
        Self::start_with(verdict, None).await
    }

    /// A lookup carrying an agent is answered with `verdict`, one carrying none
    /// with `bare_bot` as its `bot` member.
    async fn start_with(verdict: Option<&'static str>, bare_bot: Option<Value>) -> (String, Self) {
        let api = Self {
            verdict,
            bare_bot,
            seen: Arc::new(Mutex::new(Vec::new())),
            ips: Arc::new(Mutex::new(Vec::new())),
        };
        let app = Router::new().route("/{ip}", get(lookup)).with_state(api.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });
        (format!("http://{addr}"), api)
    }

    fn agents(&self) -> Vec<Option<String>> {
        self.seen.lock().unwrap().iter().map(|(agent, _)| agent.clone()).collect()
    }
}

async fn lookup(
    State(api): State<Api>,
    Path(ip): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: http::HeaderMap,
) -> axum::Json<Value> {
    let key = headers.get(http::header::AUTHORIZATION).and_then(|v| v.to_str().ok());
    api.seen.lock().unwrap().push((query.get("user_agent").cloned(), key.map(str::to_owned)));
    api.ips.lock().unwrap().push(ip.clone());
    let mut body = json!({ "ip": ip, "is_vpn": false, "is_hosting": true });
    let sent_agent = query.contains_key("user_agent");
    match (&api.bare_bot, sent_agent) {
        // A stub with a bare answer serves a verdict only to the agent it was sent.
        (Some(bot), false) => body["bot"] = bot.clone(),
        _ => {
            if let Some(verdict) = api.verdict {
                body["user_agent"] =
                    json!({ "agent": "Googlebot", "kind": "bot", "verdict": verdict });
            }
        }
    }
    axum::Json(body)
}

/// The README's build, pointed at the stub: a key, `allow_bots` as given, and
/// a condition refusing a hosting address.
fn app(base_url: &str, allow_bots: bool) -> Router {
    let options = Options::new()
        .api_key("key")
        .allow_bots(allow_bots)
        .block_condition(vec![Condition::from([("is_hosting", true)])])
        .base_url(base_url);
    Router::new()
        .route(
            "/",
            get(|MaybeFound(found): MaybeFound| async move {
                let result = found.as_ref().and_then(|f| f.result.as_ref());
                let verdict =
                    result.and_then(|r| r.user_agent.as_ref()).map(|ua| ua.verdict.to_string());
                axum::Json(json!({ "attached": result.is_some(), "verdict": verdict }))
            }),
        )
        .layer(VPNDetection::new(options).expect("build"))
}

async fn call(app: Router, user_agent: Option<&str>) -> (StatusCode, Value) {
    call_from(app, PEER, user_agent).await
}

async fn call_from(app: Router, peer: &str, user_agent: Option<&str>) -> (StatusCode, Value) {
    let mut request = Request::builder().uri("/");
    if let Some(agent) = user_agent {
        request = request.header(http::header::USER_AGENT, agent);
    }
    let mut request = request.body(Body::empty()).expect("request");
    // The request is built by hand, so no client put a User-Agent of its own on it.
    assert_eq!(request.headers().contains_key(http::header::USER_AGENT), user_agent.is_some());
    let addr = SocketAddr::new(peer.parse::<IpAddr>().expect("peer"), 54321);
    request.extensions_mut().insert(ConnectInfo(addr));
    let answer = app.oneshot(request).await.expect("call");
    let status = answer.status();
    let bytes = axum::body::to_bytes(answer.into_body(), 64 * 1024).await.expect("body");
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn a_verified_crawler_passes_the_condition_it_otherwise_meets() {
    let (base_url, api) = Api::start(Some("verified")).await;
    let (status, body) = call(app(&base_url, true), Some(GOOGLEBOT)).await;
    assert_eq!(status, StatusCode::OK, "a verified crawler was refused");
    assert_eq!(body, json!({ "attached": true, "verdict": "verified" }));
    assert_eq!(
        *api.seen.lock().unwrap(),
        [(Some(GOOGLEBOT.to_owned()), Some("Bearer key".to_owned()))],
        "the request's own agent and the key reach the API"
    );
}

#[tokio::test]
async fn a_spoofed_or_not_bot_verdict_is_refused() {
    for verdict in ["spoofed", "not_bot"] {
        let (base_url, api) = Api::start(Some(verdict)).await;
        let (status, _) = call(app(&base_url, true), Some(GOOGLEBOT)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{verdict}");
        assert_eq!(api.agents(), [Some(GOOGLEBOT.to_owned())], "{verdict}");
    }
}

#[tokio::test]
async fn off_sends_no_agent() {
    let (base_url, api) = Api::start(Some("verified")).await;
    let (status, _) = call(app(&base_url, false), Some(GOOGLEBOT)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a verdict never asked for let the request through");
    assert_eq!(api.agents(), [None]);
}

#[tokio::test]
async fn a_request_without_a_user_agent_sends_none() {
    let (base_url, api) = Api::start(None).await;
    let (status, _) = call(app(&base_url, true), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(api.agents(), [None]);
}

/// A bogon peer, local development behind no proxy, sending a crawler's agent
/// under a condition naming the verdict: the core answers it locally and the
/// request passes, rather than answering 500 under `Fail` or logging a plan gap
/// under `Warn`. Every other test here has a public peer, which this one does
/// not stand in for.
#[tokio::test]
async fn a_bogon_peer_with_a_crawler_agent_is_no_plan_gap() {
    for peer in ["127.0.0.1", "10.0.0.1", "::1"] {
        for action in [OnMissingField::Fail, OnMissingField::Warn] {
            let (base_url, api) = Api::start(Some("spoofed")).await;
            let warned = Arc::new(Mutex::new(Vec::<String>::new()));
            let sink = Arc::clone(&warned);
            let options = Options::new()
                .api_key("key")
                .allow_bots(true)
                .on_missing_field(action)
                .on_warn(Arc::new(move |message: &str| {
                    sink.lock().unwrap().push(message.to_owned())
                }))
                .block_condition(vec![Condition::from([(
                    "user_agent",
                    Condition::from([("verdict", "spoofed")]),
                )])])
                .base_url(&base_url);
            let app = Router::new()
                .route(
                    "/",
                    get(|MaybeFound(found): MaybeFound| async move {
                        let result = found.as_ref().and_then(|f| f.result.as_ref());
                        axum::Json(json!({ "bogon": result.map(|r| r.is_bogon) }))
                    }),
                )
                .layer(VPNDetection::new(options).expect("build"));

            let (status, body) = call_from(app, peer, Some(GOOGLEBOT)).await;
            assert_eq!(status, StatusCode::OK, "{peer}, {action:?}: {body}");
            assert_eq!(body, json!({ "bogon": true }), "{peer}, {action:?}");
            assert_eq!(
                api.agents(),
                Vec::<Option<String>>::new(),
                "{peer}, {action:?}: reached the API"
            );
            let warned = warned.lock().unwrap();
            assert!(
                warned.iter().all(|message| !message.contains("does not include")),
                "{peer}, {action:?}: {warned:?}"
            );
        }
    }
}

/// A crawler's agent, distinct per `n`, naming a crawler on the generic terms
/// (`bot`, `+http`) alone so it is no one the core knows by name.
fn crawler(n: u32) -> String {
    format!("Mozilla/5.0 (compatible; TestBot{n}/1.0; +http://testbot{n}.example/info)")
}

const CHROME: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) \
Chrome/120.0.0.0 Safari/537.36";

/// The layer mounted as the README mounts it, but on a client with its cache
/// off, so a repeat of an agent reaches the stub again.
fn uncached_app(base_url: &str, options: impl FnOnce(Options) -> Options) -> Router {
    let client =
        Client::builder().api_key("key").base_url(base_url).no_cache().build().expect("client");
    let options = options(
        Options::new()
            .client(client)
            .allow_bots(true)
            .block_condition(vec![Condition::from([("is_hosting", true)])]),
    );
    Router::new()
        .route("/", get(|| async { "ok" }))
        .layer(VPNDetection::new(options).expect("build"))
}

async fn status(app: &Router, peer: &str, user_agent: Option<&str>) -> u16 {
    call_from(app.clone(), peer, user_agent).await.0.as_u16()
}

/// Five crawler agents from one address: four reach the API as agents, the
/// fifth is sent bare and the request refused unless the bare answer says the
/// address's operator vouches for it. A repeat is sent again, and another
/// address has its own four.
#[tokio::test]
async fn a_fifth_agent_from_one_address_is_sent_bare_and_passes_only_when_bot_verified() {
    for (bare_bot, fifth) in [(json!({}), 403), (json!({ "verified": true }), 200)] {
        let (base_url, api) = Api::start_with(Some("verified"), Some(bare_bot.clone())).await;
        let app = uncached_app(&base_url, |options| options);
        let agents: Vec<String> = (1..=5).map(crawler).collect();

        let mut statuses = Vec::new();
        for agent in &agents {
            statuses.push(status(&app, PEER, Some(agent)).await);
        }
        assert_eq!(statuses, [200, 200, 200, 200, fifth], "{bare_bot}");
        let mut want: Vec<Option<String>> = agents[..4].iter().cloned().map(Some).collect();
        want.push(None);
        assert_eq!(
            api.agents(),
            want,
            "{bare_bot}: four agents are sent, the fifth lookup is bare"
        );

        assert_eq!(status(&app, PEER, Some(&agents[0])).await, 200, "{bare_bot}: a known agent");
        assert_eq!(api.agents().get(5), Some(&Some(agents[0].clone())), "{bare_bot}: resent");

        let other = "66.249.66.9";
        assert_eq!(status(&app, other, Some(&agents[4])).await, 200, "{bare_bot}: other address");
        assert_eq!(api.agents().get(6), Some(&Some(agents[4].clone())), "{bare_bot}: its own four");
        let ips = api.ips.lock().unwrap().clone();
        assert_eq!(ips.len(), 7, "{bare_bot}");
        assert_eq!(ips[6], other, "{bare_bot}");
        assert!(ips[..6].iter().all(|ip| ip == PEER), "{bare_bot}: {ips:?}");
    }
}

/// A browser's agent is never sent, even where the stub would answer `verified`
/// to any agent it is given: the lookup is bare and the condition refuses.
#[tokio::test]
async fn a_browser_agent_is_never_sent() {
    let (base_url, api) = Api::start_with(Some("verified"), Some(json!({}))).await;
    let app = uncached_app(&base_url, |options| options);
    assert_eq!(status(&app, PEER, Some(CHROME)).await, 403, "a browser passed as a verified bot");
    assert_eq!(api.agents(), [None]);
}

/// A condition on `user_agent` meets no gap on a request that sent no agent, a
/// browser's included: under `Fail` the request is no 500.
#[tokio::test]
async fn a_user_agent_condition_with_no_agent_sent_is_no_plan_gap() {
    for user_agent in [None, Some(CHROME)] {
        let (base_url, api) = Api::start_with(None, Some(json!({}))).await;
        let app = uncached_app(&base_url, |options| {
            options.on_missing_field(OnMissingField::Fail).block_condition(vec![Condition::from([
                ("user_agent", Condition::from([("verdict", "spoofed")])),
            ])])
        });
        assert_eq!(status(&app, PEER, user_agent).await, 200, "{user_agent:?}");
        assert_eq!(api.agents(), [None], "{user_agent:?}");
    }
}

/// An agent past the 1,024 bytes the API reads is cut there, between two
/// characters, so the lookup is served and a refused visitor stays refused.
#[tokio::test]
async fn corpus_long_agents_stay_refused() {
    let corpus: Value =
        serde_json::from_str(include_str!("../testdata/testdata.json")).expect("the corpus");
    let case = &corpus["middleware"]["longAgent"];
    let ip = case["ip"].as_str().expect("an ip");
    for long in case["agents"].as_array().expect("agents") {
        let text = |name: &str| long[name].as_str().expect("text");
        let number = |name: &str| long[name].as_u64().expect("a number") as usize;
        let agent = format!("{}{}", text("prefix"), text("repeat").repeat(number("times")));

        let sent: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
        let seen = Arc::clone(&sent);
        let api = Router::new().route(
            "/{ip}",
            get(move |Path(ip): Path<String>, Query(query): Query<HashMap<String, String>>| {
                seen.lock().unwrap().push(query.get("user_agent").cloned());
                async move { axum::Json(json!({ "ip": ip, "is_vpn": true })) }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let base_url = format!("http://{}", listener.local_addr().expect("addr"));
        tokio::spawn(async move { axum::serve(listener, api).await.expect("serve") });

        let condition = vpndetection::middleware::from_json(&case["condition"]).expect("readable");
        let options = Options::new()
            .api_key("key")
            .base_url(base_url)
            .allow_bots(true)
            .block_condition(condition)
            .on_warn(Arc::new(|_: &str| {}));
        let app = Router::new()
            .route("/", get(|| async { "in" }))
            .layer(VPNDetection::new(options).expect("build"));
        let mut request = Request::builder().uri("/").body(Body::empty()).expect("request");
        let value = http::HeaderValue::from_bytes(agent.as_bytes()).expect("a header");
        request.headers_mut().insert(http::header::USER_AGENT, value);
        let addr = SocketAddr::new(ip.parse::<IpAddr>().expect("peer"), 54321);
        request.extensions_mut().insert(ConnectInfo(addr));

        let answer = app.oneshot(request).await.expect("call");

        assert_eq!(answer.status() == StatusCode::FORBIDDEN, case["expect"]["blocked"] == true);
        let sent = sent.lock().unwrap();
        assert_eq!(json!(sent.len()), case["expect"]["requests"], "{agent:.40}");
        let agent_sent = sent[0].as_deref().expect("an agent");
        assert_eq!(json!(agent_sent.len()), long["sentBytes"], "{agent:.40}");
        assert_eq!(agent_sent.as_bytes(), &agent.as_bytes()[..agent_sent.len()]);
    }
}
