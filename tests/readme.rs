// Every code block in README.md, compiled but never run.
//
// The README is the API contract customers actually read, so a rename or a
// signature change that invalidates it should fail the build rather than reach
// a reader. Mirror any README edit here.
#![allow(unused, path_statements, clippy::no_effect, clippy::let_and_return)]

use std::net::SocketAddr;

use axum::{Router, routing::post};
use vpndetection_axum::middleware::{Lookup, Options};
use vpndetection_axum::{Found, VPNDetection};

/// What stands between a set of answers and its reward.
fn judge(visitor: &Lookup) -> &'static str {
    let Some(result) = &visitor.result else {
        eprintln!("paid unchecked to {:?}: {:?}", visitor.ip, visitor.error);
        return "record";
    };
    if result.is_relay == Some(true) {
        "allow" // an iPhone's Private Relay, or an office
    } else if result.is_tor == Some(true) || result.is_vpn == Some(true) {
        "ask"
    } else {
        "allow"
    }
}

async fn answers(Found(visitor): Found) -> &'static str {
    match judge(&visitor) {
        "ask" => "Thank you. Type in the code we've texted you, and the reward is yours.",
        _ => "Thank you. The reward is in your account.",
    }
}

async fn getting_started() -> Result<(), Box<dyn std::error::Error>> {
    let key = std::env::var("VPNDETECTION_API_KEY")?;
    let guard = VPNDetection::new(Options::new().api_key(key))?;
    let app = Router::new().route("/answers", post(answers)).route_layer(guard);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await?;
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

async fn a_visitor_on_a_vpn(app: Router) -> Outcome<()> {
    use axum::{body::Body, extract::ConnectInfo, http::Request};
    use tower::ServiceExt; // cargo add --dev tower --features util

    let mut request = Request::post("/answers").body(Body::empty())?;
    request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([154, 47, 27, 200], 443))));

    let answer = app.oneshot(request).await?;
    Ok(())
}

fn behind_a_proxy(key: String) -> Options {
    use vpndetection_axum::middleware::xff;

    let options = Options::new().api_key(key).ip_selector(xff(1));
    options
}

fn one_handler(guard: VPNDetection) -> Router {
    use vpndetection_axum::middleware::header;

    let _ = Options::new().ip_selector(header("CF-Connecting-IP"));
    Router::new().route("/answers", post(answers).layer(guard.clone()))
}

fn refusing(key: String) -> Outcome<VPNDetection> {
    use axum::{http::StatusCode, response::IntoResponse};
    use vpndetection_axum::middleware::Condition;

    let guard = VPNDetection::new(Options::new().api_key(key).block_condition(vec![
        Condition::from([("is_tor", true)]),
        Condition::from([("vpn", Condition::from([("provider", vec!["airvpn", "mullvad"])]))]),
    ]))?
    .on_blocked(|_request, _visitor| {
        (StatusCode::FORBIDDEN, "We can't pay for answers sent over Tor or this VPN.")
            .into_response()
    });
    Ok(guard)
}

// The README logs through tracing, which this crate does not depend on.
fn logging(key: String) -> Options {
    use std::sync::Arc;

    let options = Options::new()
        .api_key(key)
        .on_warn(Arc::new(|line| eprintln!("{line}")))
        .on_error(Arc::new(|line| eprintln!("{line}")));
    options
}

fn the_table(guard: VPNDetection) -> Outcome<VPNDetection> {
    use axum::http::Method;
    use vpndetection_axum::middleware::{Bound, OnMissingField, from_json};

    let _ = Options::new()
        .allow_bots(true)
        .fail_closed(true)
        .on_missing_field(OnMissingField::Fail)
        .block_condition(from_json(&serde_json::json!({ "is_tor": true }))?);
    Bound::gte(5.0);
    Ok(guard.skip(|request| request.method == Method::GET))
}

async fn may_run_without(vpndetection_axum::MaybeFound(visitor): vpndetection_axum::MaybeFound) {}

fn a_none(result: &vpndetection::Lookup) {
    result.is_hosting == Some(true); // false as well when nobody looked
    result.is_hosting.is_none(); // your plan doesn't answer it
}
