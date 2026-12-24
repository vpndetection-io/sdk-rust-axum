# [<img src="https://s3.vpndetection.io/vpndetection-public/brand/mark.svg" alt="VPNDetection" height="28"/>](https://vpndetection.io/?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum) VPNDetection axum Middleware

[![crates.io](https://img.shields.io/crates/v/vpndetection-axum.svg)](https://crates.io/crates/vpndetection-axum)
[![docs.rs](https://img.shields.io/docsrs/vpndetection-axum)](https://docs.rs/vpndetection-axum)
[![license](https://img.shields.io/github/license/vpndetection-io/sdk-rust-axum.svg)](LICENSE)

A tower layer for axum that looks each visitor up, and an extractor that gives your handler the answer: a VPN, Tor, a proxy or a relay. The lookups go to the [VPNDetection](https://vpndetection.io/?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum) API, and nobody is refused until you ask for it.

## Getting Started

```bash
cargo add vpndetection-axum
```

It fits axum 0.8 on Rust 1.85 or newer. Get an API key first ([free](https://app.vpndetection.io/auth/signup?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum), without a card) and put it in `VPNDETECTION_API_KEY`.

Suppose you pay people to answer a survey. With a VPN, one of them can be the whole panel. This route looks at where a set of answers comes from before it pays:

```rust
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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let key = std::env::var("VPNDETECTION_API_KEY")?;
    let guard = VPNDetection::new(Options::new().api_key(key))?;
    let app = Router::new().route("/answers", post(answers)).route_layer(guard);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await?;
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}
```

Someone who browses over a VPN every day is still paid, one text message later. Pay each phone number once, and the person who is thirty people has a problem. If the lookup fails the reward is paid at once, and your log has the address.

## Serve it with the address, or nobody is checked

axum doesn't say who connected unless you ask, and that's what `into_make_service_with_connect_info` does. With a plain `axum::serve(listener, app)` the program compiles and runs, and pays everybody at once. Only the log knows:

```text
[vpndetection] could not resolve a client address from this request; pass an ip_selector that knows where yours comes from
paid unchecked to None: Some(Config("no client address on the request"))
```

A test that calls the router with tower's `oneshot` has no connection either, so give the request one. It's also how you play a visitor on a VPN. `154.47.27.200` is one of Aura's servers in Brussels:

```rust
use axum::{body::Body, extract::ConnectInfo, http::Request};
use tower::ServiceExt; // cargo add --dev tower --features util

let mut request = Request::post("/answers").body(Body::empty())?;
request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([154, 47, 27, 200], 443))));

let answer = app.oneshot(request).await?;
```

axum's `MockConnectInfo` works too, if you'd rather set one address for the whole app: `app.layer(MockConnectInfo(addr))`.

## Behind a proxy, count from the right

The connection now comes from your proxy, and axum has no setting for proxies it may trust. So tell the layer where the visitor's address is:

| In front of your app | Selector |
| --- | --- |
| nothing | none |
| a load balancer that adds to `X-Forwarded-For`, or nginx once you've set it to | `xff(1)` |
| a load balancer, and nginx behind it | `xff(2)` |
| nginx on a Unix socket, where the connection has no address | `xff(1)` |
| Cloudflare, and no way around it | `header("CF-Connecting-IP")` |

```rust
use vpndetection_axum::middleware::xff;

let options = Options::new().api_key(key).ip_selector(xff(1));
```

Both selectors believe whoever connects, so only the proxy should be able to reach the port. Don't count a proxy that isn't there. When the header has fewer entries than you count, and always with `xff(0)`, you get the one on the left, and visitors write that one themselves.

The address that was looked up is `visitor.ip`. If a live server logs `resolved the client address as 127.0.0.1`, or another private address, you're checking your own proxy, and it will never be on a VPN. [The visitor's address](https://docs.vpndetection.io/get-started/visitor-address?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum) shows what each kind of proxy sends.

## Use `route_layer`, so a 404 costs nothing

With `.layer(guard)` the check also runs for paths your app doesn't have. A scanner that tries `/wp-login.php` from a thousand addresses then costs you a thousand lookups. `.route_layer(guard)` waits until a route has matched.

To cover one handler, layer the method: `post(answers).layer(guard.clone())`. Clones share their cache, so an address checked in one place is known in the others. A route you add after the layer isn't covered, and there `Found` answers `500`. Use `MaybeFound` in a handler that may run without it.

## Refuse somebody before the handler

```rust
use axum::{http::StatusCode, response::IntoResponse};
use vpndetection_axum::middleware::Condition;

let guard = VPNDetection::new(Options::new().api_key(key).block_condition(vec![
    Condition::from([("is_tor", true)]),
    Condition::from([("vpn", Condition::from([("provider", vec!["airvpn", "mullvad"])]))]),
]))?
.on_blocked(|_request, _visitor| {
    (StatusCode::FORBIDDEN, "We can't pay for answers sent over Tor or this VPN.").into_response()
});
```

Whoever fits one condition of the list is refused, with a `403` unless `on_blocked` answers something else. To turn every VPN away, write `("is_vpn", true)` in a condition of its own. Naming the provider takes a [plan that answers it](https://vpndetection.io/pricing?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum). Two terms in one condition must both hold, a `vec!` as a value means any of them, and a number is compared with `Bound::gte(5.0)`.

The names are text, so the compiler can't catch `is_torr`. The layer warns once that your plan doesn't include it, and refuses nobody. It says nothing at all about a slip inside an object, such as `providr`, so test each condition with an address it should refuse. `on_missing_field(OnMissingField::Fail)` turns the warning into a `500`. The visitor reads only `internal error`, and the field's name goes to `on_error`, once a minute at most. Keep that to tests, and send them a public address, since `127.0.0.1` passes.

A condition has no "unless". `("is_relay", false)` is ignored, and a condition with nothing else in it stops the program as it starts. So a rule on `is_hosting` or `is_resproxy` belongs in `judge`, below the relay. In a condition it would refuse iPhones on Private Relay. [What a block condition can say](https://docs.vpndetection.io/get-started/web-apps?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum#what-a-block-condition-can-say) has more of them, and `from_json` reads them from your settings.

`allow_bots(true)` lets Googlebot and other crawlers past the condition when their owner vouches for the address. It needs a plan that answers `user_agent`. The header of a request that names a crawler is sent along with the address, for at most four different names an hour from one address, so nobody can invent names until your quota is gone.

## When no answer comes

The visitor gets in, whatever the condition says. `visitor.result` is `None` and `visitor.error` has the reason. With `fail_closed(true)` they get the `403` instead, for a route where that's the smaller harm.

The layer prints that your quota is used up, once a minute at most. It prints nothing about a revoked key or a lookup that timed out, so keep the `eprintln!` from `judge`. If it says `Unauthorized`, every visitor gets in unchecked until you change the key. To have the layer's own lines in your log as well, pass `on_warn` and `on_error`:

```rust
use std::sync::Arc;

let options = Options::new()
    .api_key(key)
    .on_warn(Arc::new(|line| tracing::warn!("{line}")))
    .on_error(Arc::new(|line| tracing::error!("{line}")));
```

## Options

| On `Options` | What it does | Default |
| --- | --- | --- |
| `api_key` | signs the lookups | |
| `client` | uses a `vpndetection::Client` you have, with its cache, timeout and retries | builds one |
| `timeout` | how long a visitor waits for an answer | 2.5 seconds |
| `retries` | tries again after a failure | 0 |
| `ip_selector` | `xff(n)`, `header(name)`, or an `Arc` of your own closure | the connection's address |
| `block_condition` | refuses whoever fits | refuses nobody |
| `allow_bots` | lets verified crawlers past it | `false` |
| `fail_closed` | refuses when there's no answer | `false` |
| `on_missing_field` | `Warn`, `Fail` or `Ignore` a field your plan lacks | `OnMissingField::Warn` |
| `on_warn`, `on_error` | take the layer's messages | stderr |

`on_blocked` and `skip` go on `VPNDetection` itself. `skip(|request| request.method == Method::GET)` leaves those requests alone, and `Found` answers `500` for them too.

An answer is kept for an hour, so most visitors wait once. If the lookups still add up, [weigh them against a file](https://docs.vpndetection.io/get-started/api-or-database?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum) on your own server. The layer also wraps other tower services, as long as they answer with axum's `Response`. A slim container image needs `ca-certificates`, or `VPNDetection::new` fails. The [Rust library's page](https://docs.vpndetection.io/sdks/rust?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum) says more about what's underneath.

## A flag can be `None`

```rust
result.is_hosting == Some(true); // false as well when nobody looked
result.is_hosting.is_none();     // your plan doesn't answer it
```

The first line can't tell you whether a rule works, so try the second one with your own key. [Plans and fields](https://docs.vpndetection.io/get-started/plans-and-fields?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum#a-missing-field-is-not-false) lists what comes with which plan.

## Other Libraries

There are official VPNDetection client libraries available for many languages including PHP, Python, Go, Java, Ruby, and many popular frameworks such as Django, Rails, and Laravel. See our GitHub at https://github.com/vpndetection-io for more.

## About VPNDetection

VPN Detection API: Accurate anonymity detection identifying VPNs, residential proxies, hosting servers, Tor nodes, CDNs, relays and more.

[<picture><source media="(prefers-color-scheme: dark)" srcset="https://s3.vpndetection.io/vpndetection-public/brand/logo-dark.svg"><img src="https://s3.vpndetection.io/vpndetection-public/brand/logo.svg" alt="VPNDetection" height="40"/></picture>](https://vpndetection.io/?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum)

## License

This project is licensed under the [MIT License](LICENSE).
