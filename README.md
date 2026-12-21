# [<img src="https://s3.vpndetection.io/vpndetection-public/brand/mark.svg" alt="VPNDetection" height="28"/>](https://vpndetection.io/?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum) VPNDetection axum Middleware

[![crates.io](https://img.shields.io/crates/v/vpndetection-axum.svg)](https://crates.io/crates/vpndetection-axum)
[![docs.rs](https://img.shields.io/docsrs/vpndetection-axum)](https://docs.rs/vpndetection-axum)
[![license](https://img.shields.io/github/license/vpndetection-io/sdk-rust-axum.svg)](LICENSE)

The official [axum](https://github.com/tokio-rs/axum) middleware for the [VPNDetection](https://vpndetection.io/?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum) API: it checks each visitor's IP for VPN, Tor and proxy use, and can block them with a 403.

It classifies the visitor behind each request as VPN, residential proxy, Tor, hosting, CDN or relay, and puts the answer on the request. Blocking is opt-in.

It is a `tower::Layer`, so it works in any tower stack, not only axum.

## Getting Started

```bash
cargo add vpndetection-axum vpndetection
```

Requires Rust 1.85 or newer, and axum 0.8.

**Start with a free API key**, no card needed: create one in the [console](https://app.vpndetection.io/?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum) and pass it in. A free key returns the core fields on its organization's quota: `is_vpn`, Tor and relay detection, country-level `location` and `asn` without its `type`, and no paid field. Past the quota, each lookup fails as `quota_exceeded` until the quota resets ([below](#when-a-lookup-fails)). A paid plan answers more fields, each plan its own set ([pricing](https://vpndetection.io/pricing?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum)): the hosting, CDN and proxy flags, the provider behind each flag, `is_bot` and `bot` (whether a bot uses the address, and whose) and the network's type among them. A field your plan does not answer is absent from the answer.

```rust
use axum::{Router, routing::get};
use vpndetection::middleware::Options;
use vpndetection_axum::{Found, VPNDetection};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let guard = VPNDetection::new(
        Options::new().api_key(std::env::var("VPNDETECTION_API_KEY")?),
    )?;

    let app = Router::new().route("/", get(hello)).layer(guard);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await?;
    Ok(())
}

async fn hello(Found(found): Found) -> &'static str {
    match found.result.as_ref().and_then(|r| r.is_vpn) {
        Some(true) => "Hello, VPN user",
        _ => "Hello",
    }
}
```

By default nothing is blocked. Every request carries a `Lookup` and your own code decides what to do with it, since whether a VPN visitor is a problem depends on what they're doing.

`Found` rejects with `500` on a route the layer does not cover, which is a wiring mistake rather than something a visitor can cause. Use `MaybeFound` where that is deliberate.

## Blocking

Set a `block_condition` and a matching request is answered with `403` and never reaches your handlers.

```rust
use vpndetection::middleware::{Condition, Options};

Options::new()
    .api_key(std::env::var("VPNDETECTION_API_KEY")?)
    .block_condition(vec![Condition::from([("is_vpn", true)])]);
# Ok::<(), Box<dyn std::error::Error>>(())
```

A condition is written in the shape of a result, keyed by the same names the API uses, and only the members you name are considered. That lets it reach the evidence, not just the flags:

```rust
use vpndetection::middleware::{Bound, Condition};

// one provider
Condition::new()
    .with("is_vpn", true)
    .with("vpn", Condition::from([("provider", "nordvpn")]));

// a numeric threshold
Condition::from([("resproxy", Condition::from([("hits", Bound::gte(5.0))]))]);

// any of these
Condition::from([("vpn", Condition::from([("confidence", vec!["high", "medium"])]))]);

// a list is OR
vec![
    Condition::from([("is_tor", true)]),
    Condition::from([("is_resproxy", true)]),
];

// a bot whose operator vouches for the address, on a plan that answers it
Condition::from([("bot", Condition::from([("verified", true)]))]);
```

Values are matched by equality, strings without regard to case. A `Vec` means any-of. `Bound::gte`, `gt`, `lte` and `lt` compare numbers and chain into a range (`Bound::gte(5.0).and_lt(100.0)`); every bound you give must hold. A term on a member the answer holds as a list (`web`, `pubproxy.protocols`, `bittorrent.clients`, `bot.agents`, `bot.categories`) matches when any element matches it: a value or a `Vec` is compared with each element, a nested term must match one element whole, and a bound holds for one element's number. A list the answer serves empty matches nothing, and is not reported as a member your plan lacks. Members set to `false` or `Value::Null` are ignored, so a condition states the signals you act on; one that constrains nothing would match every request, and is refused when the middleware is built rather than silently blocking all your traffic.

A policy that lives in your app's config rather than in its source is read with `from_json`, which takes the same shape:

```rust
let condition = vpndetection::middleware::from_json(&serde_json::json!({
    "is_vpn": true,
    "vpn": { "provider": ["nordvpn", "mullvad"] },
}))?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Let verified crawlers through

`allow_bots(true)` sends a request's own `User-Agent` with its lookup when it names a crawler, and a request whose answer's `user_agent` verdict is `verified`, a real Googlebot say, is never refused, whatever `block_condition` matches. The answer still reaches your handler, its `user_agent` naming the agent and the verdict:

```rust
use vpndetection::middleware::{Condition, Options};

Options::new()
    .api_key(std::env::var("VPNDETECTION_API_KEY")?)
    .allow_bots(true)
    .block_condition(vec![Condition::from([("is_hosting", true)])]);
# Ok::<(), Box<dyn std::error::Error>>(())
```

It is off by default, so the cache holds one answer per address rather than one per agent. Any other agent, or none, is not sent, since its verdict could only be `not_bot`. One address is looked up with at most four crawler agents an hour: past those its lookup sends none, and a request passes as a crawler only where the answer's `bot.verified` is true. A verdict comes with a plan that answers it: a free key's answer carries none, so nothing is let through and the middleware says so once, as `on_missing_field` says. `bot` comes with a plan that answers it too, so a free key gets no bot pass. With it on, a condition can name the verdict too: `Condition::from([("user_agent", Condition::from([("verdict", "spoofed")]))])` refuses a request posing as a crawler.

Replace the refusal with `on_blocked`:

```rust
# use axum::response::IntoResponse;
# use vpndetection::middleware::Options;
# fn f() -> Result<(), Box<dyn std::error::Error>> {
vpndetection_axum::VPNDetection::new(Options::new().api_key(std::env::var("VPNDETECTION_API_KEY")?))?
    .on_blocked(|_parts, _found| {
        (axum::http::StatusCode::FORBIDDEN, "VPN not allowed").into_response()
    });
# Ok(())
# }
```

## Where the client address comes from

Get this setting right, or none of the above works.

By default the middleware reads axum's `ConnectInfo<SocketAddr>`, which is the socket peer, and which is **absent entirely unless you serve the app with `into_make_service_with_connect_info`**, as the example above does. Behind nginx, a load balancer, or a CDN, that peer is your proxy, and that is the address that gets checked: VPN visitors pass unnoticed, and if it is a hosting address, a hosting rule blocks everyone. nginx on the same machine is `127.0.0.1` and a load balancer usually has a private address, which the middleware answers locally without a lookup, flagging nobody and logging a warning.

For an edge that writes the address into its own header, name the header:

```rust
use vpndetection::middleware::{Options, header};

Options::new().ip_selector(header("CF-Connecting-IP")); // or True-Client-IP
```

That header is read from every connection, whatever your proxy settings, so name it only when your edge is the one way in: let only its published address ranges reach the app, or have your own proxy drop the header from every other connection. Otherwise a visitor who reaches the app directly picks the address that gets looked up.

`xff(0)` reads the left-most `X-Forwarded-For` entry. The left-most entry is whatever the caller sent, since proxies append to that header, so trust it only when an edge you control overwrites it. If you know how many proxies sit in front, count from the right instead: `xff(1)` is the address your nearest proxy saw.

Anything else, pass your own closure. It receives a `RequestView` and returns an address:

```rust
use std::sync::Arc;
use vpndetection::middleware::{IpSelector, Options};

let mine: IpSelector = Arc::new(|view| (view.header)("x-real-ip"));
Options::new().ip_selector(mine);
```

If the address resolves to a private one, the middleware says so once through `on_warn`. That is expected on localhost and is the signal to fix your configuration anywhere else.

## When a lookup fails

The request is let through, and the reason is on `Lookup::error`. Our outage should not become yours, so a network failure, an exhausted quota or a rejected key all fail open.

A lookup past the organization's quota is a failed one. The API answers it with a `429`, which `vpndetection` raises as `quota_exceeded`, and so it does an answer whose `cap_reached` is true (none is today): the request is let through with no answer attached and no condition evaluated, or refused with `fail_closed`, and `Lookup::error` names `quota_exceeded`. Each such failure is logged as an error through `on_error` (`eprintln!` by default), at most once a minute per middleware however many requests are past the quota, so a site that fails open still hears of it.

```rust
# use vpndetection_axum::Found;
async fn handler(Found(found): Found) -> &'static str {
    if let Some(error) = &found.error {
        tracing::warn!(%error, "vpndetection unavailable");
    }
    "ok"
}
```

Set `fail_closed(true)` to block instead. Private addresses are answered locally and never fail, so this will not lock you out in development.

## Cost and latency

Answers are cached per middleware for an hour, so a returning visitor costs nothing, and private addresses never leave the process. A cache miss is one request to our API, bounded at 2500 ms by default and not retried: on a request path, failing open fast beats holding a visitor while we retry. Both are adjustable, and so is the cache, through a client you build yourself and pass as `client`.

Layer the routes that matter rather than the whole router, or skip what you do not care about:

```rust
# use vpndetection::middleware::Options;
# fn f() -> Result<(), Box<dyn std::error::Error>> {
vpndetection_axum::VPNDetection::new(Options::new().api_key(std::env::var("VPNDETECTION_API_KEY")?))?
    .skip(|parts| parts.uri.path().starts_with("/healthz"));
# Ok(())
# }
```

If you already hold a `vpndetection::Client`, pass it as `client` and the middleware will share it rather than building a second cache.

Beyond a few million distinct visitors a day, stop calling the API per request: [download the dataset](https://vpndetection.io/?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum#databases) and look addresses up locally instead.

## Absent is not false

A free key's answer leaves out `is_hosting`, `is_cdn`, the five proxy flags (`is_ispproxy` among them), `is_bot`, the carrier, satellite and service flags, `bot`, `user_agent`, `company`, `abuse` and the network's type in `asn`, and of the detail behind each flag it answers only Tor's and relay's. A field your plan does not include is `None`, which means "not in your plan" rather than "checked, and no", `is_vpn` and `asn.type` included.

```rust
# fn f(result: &vpndetection::Lookup) -> bool {
result.is_hosting.unwrap_or(false)   // when you only want the flag
# }
```

A `block_condition` naming a member your plan does not serve, `is_bot` or `asn.type` on a free key, can never match and is reported by its path, so the middleware warns once instead of failing silently. Set `on_missing_field(OnMissingField::Fail)` to make it an error.

## Other Libraries

There are official VPNDetection client libraries available for many languages including PHP, Python, Go, Java, Ruby, and many popular frameworks such as Django, Rails, and Laravel. See our GitHub at https://github.com/vpndetection-io for more.

## About VPNDetection

VPN Detection API: Accurate anonymity detection identifying VPNs, residential proxies, hosting servers, Tor nodes, CDNs, relays and more.

[<picture><source media="(prefers-color-scheme: dark)" srcset="https://s3.vpndetection.io/vpndetection-public/brand/logo-dark.svg"><img src="https://s3.vpndetection.io/vpndetection-public/brand/logo.svg" alt="VPNDetection" height="40"/></picture>](https://vpndetection.io/?utm_source=readme&utm_medium=referral&utm_campaign=sdk-rust-axum)

## License

This project is licensed under the [MIT License](LICENSE).
