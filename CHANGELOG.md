# Changelog

What each release changed for you, newest first. Each line is a commit's summary, linked to its full description and diff. Releases before 3.0.3 are described by their release commits.

## 5.0.13 - 2027-01-01

### Fixes

- Require vpndetection 7.4.2 and reject an empty block condition list ([`4635137`](https://github.com/vpndetection-io/sdk-rust-axum/commit/4635137e002cfabf5c377e1e7e585af8dcd172e8))

## 5.0.12 - 2026-12-29

### Fixes

- Require vpndetection 7.4.1: read an address with its port, refuse a stray @ ([`62f104d`](https://github.com/vpndetection-io/sdk-rust-axum/commit/62f104d5c1581aa1a85609fa86cf123878ce2b1f))

## 5.0.11 - 2026-12-28

### Features

- Require vpndetection 7.4.0: a proxy's match, long batches, 5 more crawlers ([`22a0ed1`](https://github.com/vpndetection-io/sdk-rust-axum/commit/22a0ed138fc1c62c8e5ca6bf8a2af4d6cad9b541))

## 5.0.10 - 2026-12-27

### Fixes

- Require vpndetection 7.3.2: a wrong base URL is logged, a login in it never printed ([`8435b7b`](https://github.com/vpndetection-io/sdk-rust-axum/commit/8435b7b5c02e0faa51685705ff797bab315c5d51))

## 5.0.9 - 2026-12-26

### Fixes

- Require vpndetection 7.3.1: empty any-of entries ignored, 8 more crawlers ([`ba1d49e`](https://github.com/vpndetection-io/sdk-rust-axum/commit/ba1d49e28d008ae226d9560055281c5f43333cbf))

## 5.0.8 - 2026-12-25

### Features

- Require vpndetection 7.3.0: text that is no IP address is never sent ([`bb40dd6`](https://github.com/vpndetection-io/sdk-rust-axum/commit/bb40dd601f4da55a7ddf6705d441c07df8b72118))

## 5.0.7 - 2026-12-24

### Features

- Require vpndetection 7.2.0: a wrong or revoked key is logged, and more ([`156693c`](https://github.com/vpndetection-io/sdk-rust-axum/commit/156693c478804d89ac87cd9e520c80040b7b952f))

### Fixes

- Read a header line that holds bytes past ASCII ([`35f84a4`](https://github.com/vpndetection-io/sdk-rust-axum/commit/35f84a463072d1d914d744a6e4975f9b7175bd93))
- Answer a 500 with internal error, and log the reason ([`2a68d66`](https://github.com/vpndetection-io/sdk-rust-axum/commit/2a68d668293f07c0bf3adb539aea07122763b5ae))
- Read the address axum's MockConnectInfo gives, as axum does ([`74d16a8`](https://github.com/vpndetection-io/sdk-rust-axum/commit/74d16a82f5f1ce706104403f4041f5fb7b51599f))

## 5.0.6 - 2026-12-23

### Fixes

- Require vpndetection 7.1.4: allow_bots fixes, and dependencies past their advisories ([`5138225`](https://github.com/vpndetection-io/sdk-rust-axum/commit/5138225a23e430da760a5f58c20a2d5eabd8c068))

## 5.0.5 - 2026-12-22

### Fixes

- Require vpndetection 7.1.3: zoned bogons answered locally ([`017e394`](https://github.com/vpndetection-io/sdk-rust-axum/commit/017e39481dcd9e90656fe9442ba589a57db53f0d))

## 5.0.4 - 2026-12-17

### Fixes

- Require vpndetection 7.1.2: serde_json past three advisories, one cache entry for every spelling of an IPv6 address ([`3d1113a`](https://github.com/vpndetection-io/sdk-rust-axum/commit/3d1113ab6e9557aed12eeb5e6cca88d7a001c789))

## 5.0.3 - 2026-12-09

### Fixes

- Require vpndetection 7.1.1: a NaN in a block condition is refused, a misspelled bound operator is reported, and an optional detail member is no plan gap ([`ffdd982`](https://github.com/vpndetection-io/sdk-rust-axum/commit/ffdd98258e0d1fa8be84c3cc67360758b63cdb1a))
- README: a list member matches when any element does ([`3d55a06`](https://github.com/vpndetection-io/sdk-rust-axum/commit/3d55a06d76a27a3d6021dbd4aef1917a84814195))

## 5.0.2 - 2026-12-05

### Features

- Require vpndetection 7.1.0: ISP proxies, and a spent quota logged once a minute ([`54c23b5`](https://github.com/vpndetection-io/sdk-rust-axum/commit/54c23b529de1454920e980bd262b6f44151e0247))

## 5.0.1 - 2026-12-04

### Fixes

- Read every X-Forwarded-For line as one list ([`d8737f6`](https://github.com/vpndetection-io/sdk-rust-axum/commit/d8737f6144b8f0dc833f9be8015408f1b6667127))

## 5.0.0 - 2026-11-29

### Breaking changes

- Require vpndetection 7.0.0: a capped lookup is a failed lookup, logged once a minute ([`7d85b39`](https://github.com/vpndetection-io/sdk-rust-axum/commit/7d85b3906ba91585dc71dcd07bfa312cbf4c4439))

## 4.0.13 - 2026-11-29

### Features

- Require vpndetection 6.8.0: an answer without is_vpn reads ([`4462aad`](https://github.com/vpndetection-io/sdk-rust-axum/commit/4462aaddd3e9fb7a82ee275d1742c12bcaddf787))

## 4.0.12 - 2026-11-28

### Fixes

- Require vpndetection 6.7.1: a bogon's answer reports no missing member ([`097c963`](https://github.com/vpndetection-io/sdk-rust-axum/commit/097c9636ab44fa10dddf2169bef778572e8a53b7))

## 4.0.11 - 2026-11-27

### Features

- Require vpndetection 6.7.0: a keyless answer without the AS's type reads ([`c73d1e8`](https://github.com/vpndetection-io/sdk-rust-axum/commit/c73d1e840389df11904bdc816fecfb6e10a44812))

## 4.0.10 - 2026-11-26

### Fixes

- Require vpndetection 6.6.1: a condition on the verdict is no plan gap for a request that sent no agent ([`2bd2d86`](https://github.com/vpndetection-io/sdk-rust-axum/commit/2bd2d86291db0e2b0620c788a0f618e9d6fe7b16))

## 4.0.9 - 2026-11-26

### Features

- Require vpndetection 6.6.0: allow_bots sends only a crawler's User-Agent, at most four an address ([`102c225`](https://github.com/vpndetection-io/sdk-rust-axum/commit/102c2254474be75b1e4f5e280b72c22447f0d847))

## 4.0.8 - 2026-11-25

### Fixes

- Require vpndetection 6.5.1: the README and doc comments name the Data plan ([`d161e24`](https://github.com/vpndetection-io/sdk-rust-axum/commit/d161e2461b37dc7f296cd9fba94b8b5ef7b0b260))

## 4.0.7 - 2026-11-24

### Fixes

- Require vpndetection 6.5.0: a condition on a list member matches any element ([`c17b808`](https://github.com/vpndetection-io/sdk-rust-axum/commit/c17b80890224af723237e03b607072d77878903d))

## 4.0.6 - 2026-11-24

### Features

- Require vpndetection 6.4.0: allow_bots lets a verified crawler through ([`5b522a1`](https://github.com/vpndetection-io/sdk-rust-axum/commit/5b522a1cfdb8ac2c23b0b1cd7fe1958d637236a8))
- README: let verified crawlers through with allow_bots ([`f461b63`](https://github.com/vpndetection-io/sdk-rust-axum/commit/f461b635a38cc3192704db3758c2aa0ce2da8747))

## 4.0.5 - 2026-11-23

### Fixes

- Require vpndetection 6.3.1: futures-util 0.3.31, past RUSTSEC-2020-0062 ([`3058197`](https://github.com/vpndetection-io/sdk-rust-axum/commit/305819738f0247a182e51d37325d7cc79f9ae323))
- Require futures-util 0.3.31, past RUSTSEC-2020-0062 ([`c02d1de`](https://github.com/vpndetection-io/sdk-rust-axum/commit/c02d1de0c8b5070d2bebee00ab2760c71568d4a6))

## 4.0.4 - 2026-11-22

### Features

- Require vpndetection 6.3.0: is_bot and bot, and an AS without its country or RPKI status refused ([`2a7f766`](https://github.com/vpndetection-io/sdk-rust-axum/commit/2a7f76690a64413477dd6372a2bca0f92ddeac6a))

## 4.0.3 - 2026-11-20

### Features

- Require vpndetection 6.2.0: the network, service, company and abuse members ([`7068698`](https://github.com/vpndetection-io/sdk-rust-axum/commit/7068698b9d109ca6fc20481334571a5277616f44))

## 4.0.2 - 2026-11-19

### Fixes

- Require vpndetection 6.1.1: re-pinned to spec 2026.11.18 ([`b0c302c`](https://github.com/vpndetection-io/sdk-rust-axum/commit/b0c302c32598841d700b76bd0b26eb0a048b8f76))

## 4.0.1 - 2026-11-18

### Fixes

- Require vpndetection 6.1.0: cap_reached past a paid plan's overage cap ([`eeb5b4a`](https://github.com/vpndetection-io/sdk-rust-axum/commit/eeb5b4a62d342680b9d92fbe61c4cf2a159596c5))

## 4.0.0 - 2026-11-16

### Breaking changes

- Require vpndetection 6.0.0: a vocabulary value the API adds comes back as served ([`cb19041`](https://github.com/vpndetection-io/sdk-rust-axum/commit/cb1904157322f7cf0c01d040754d354d25d4255e))

## 3.0.33 - 2026-11-16

### Fixes

- Require vpndetection 5.14.0: any AS number reads, and the plan's name ([`ca3f856`](https://github.com/vpndetection-io/sdk-rust-axum/commit/ca3f8562141e62927ce0c99f6277c0dc5675e9f2))

## 3.0.32 - 2026-11-15

### Fixes

- README: add both crates, since the examples name the base crate ([`5b62a35`](https://github.com/vpndetection-io/sdk-rust-axum/commit/5b62a3569c6f7c272fcf7c220bf6824963771ddb))

## 3.0.31 - 2026-11-14

### Fixes

- Require vpndetection 5.13.0: is_bogon on every answer, and provider_name beside each provider ([`4c5858e`](https://github.com/vpndetection-io/sdk-rust-axum/commit/4c5858e023893cdc2ad2759fa4c3a1b17d36f808))

## 3.0.30 - 2026-11-11

### Fixes

- Require vpndetection 5.12.1: the free plan's daily trial, never a trial key ([`a9a5083`](https://github.com/vpndetection-io/sdk-rust-axum/commit/a9a5083b7d7d43d4aadefbd65c1aa0441039ab20))

## 3.0.29 - 2026-11-11

### Features

- Require vpndetection 5.12.0: trial_expired on a trial key's answers ([`e8d52ff`](https://github.com/vpndetection-io/sdk-rust-axum/commit/e8d52ff4bc56e7964239fbf8225ff5ac8b68f34f))

## 3.0.28 - 2026-11-11

### Fixes

- Require vpndetection 5.11.2: the Unlimited tier and its terms ([`c3687c7`](https://github.com/vpndetection-io/sdk-rust-axum/commit/c3687c77b3694195471fbf0d85f6534bc51ee15d))

## 3.0.27 - 2026-11-11

### Fixes

- Require vpndetection 5.11.1: plainer words on lookups without a key ([`f92c23e`](https://github.com/vpndetection-io/sdk-rust-axum/commit/f92c23e0708c901cb28e730656990cb87e0476db))

## 3.0.26 - 2026-11-11

### Features

- Require vpndetection 5.11.0: a lookup without a key answers more ([`9301ee2`](https://github.com/vpndetection-io/sdk-rust-axum/commit/9301ee260b353562bb527e71e0d33a83171088ff))

## 3.0.25 - 2026-11-07

### Features

- Require vpndetection 5.10.0: downloads take the build a webhook names ([`31ec68d`](https://github.com/vpndetection-io/sdk-rust-axum/commit/31ec68d745c51994dc86ddbd090f49623e36458f))

## 3.0.24 - 2026-11-04

### Fixes

- Require vpndetection 5.9.6, which fails only the address of a batch entry it cannot read ([`ba0d9f3`](https://github.com/vpndetection-io/sdk-rust-axum/commit/ba0d9f33735aec86ff49fac9edb69faeb8503767))

## 3.0.23 - 2026-11-02

### Fixes

- Require vpndetection 5.9.5: a metadata sample row that is no object is refused ([`1dc6999`](https://github.com/vpndetection-io/sdk-rust-axum/commit/1dc6999400a03c7316d12dbf6502599749110f73))

## 3.0.22 - 2026-10-30

### Fixes

- Require vpndetection 5.9.4: a lowercase t or z in a date-time reads ([`28d5b89`](https://github.com/vpndetection-io/sdk-rust-axum/commit/28d5b890589a0c04f298422119352d28354a845c))

## 3.0.21 - 2026-10-26

### Fixes

- Require vpndetection 5.9.3: re-pinned to the 2026.10.25 spec ([`2f561de`](https://github.com/vpndetection-io/sdk-rust-axum/commit/2f561de1ca2b2221e150d8ca3f8170f1d58759ec))

## 3.0.20 - 2026-10-24

### Fixes

- Require vpndetection 5.9.2, which requires tokio 1.53.3 ([`4f5103d`](https://github.com/vpndetection-io/sdk-rust-axum/commit/4f5103d3da40d989766577f4bbacbad36729f1d3))

## 3.0.19 - 2026-10-23

### Fixes

- Require vpndetection 5.9.1, which reads dates and Retry-After strictly ([`37e5c01`](https://github.com/vpndetection-io/sdk-rust-axum/commit/37e5c01bf1c90306920e7295fc85e79b2188585e))
- Test the layer built as the README builds it ([`c834ed0`](https://github.com/vpndetection-io/sdk-rust-axum/commit/c834ed01907dca3a26e4a9280e1b599498865fbf))

## 3.0.18 - 2026-10-21

### Fixes

- Require vpndetection 5.9.0, which adds oauth().register ([`7c7b468`](https://github.com/vpndetection-io/sdk-rust-axum/commit/7c7b468df8957a827053a0e3f50d7960691067db))

## 3.0.17 - 2026-10-20

### Features

- Require vpndetection 5.8.0: lookup results carry location and asn ([`2751c4e`](https://github.com/vpndetection-io/sdk-rust-axum/commit/2751c4e0a06e855f15795e71cb0069fae1843ff9))

## 3.0.16 - 2026-10-19

### Fixes

- Require vpndetection 5.7.0: num_ports and num_proxies in the pubproxy detail ([`6f64304`](https://github.com/vpndetection-io/sdk-rust-axum/commit/6f643047c647843e44fdef8ff4b3b819bcded530))

## 3.0.15 - 2026-10-18

### Fixes

- Require vpndetection 5.6.0: is_pubproxy and the pubproxy detail ([`d1e1ca0`](https://github.com/vpndetection-io/sdk-rust-axum/commit/d1e1ca0e0067324e8777d4d19a19733ac1da85dd))

## 3.0.14 - 2026-10-17

### Fixes

- Require vpndetection 5.5.0: builds beside reqwest 0.13.2 and newer ([`8e5f29a`](https://github.com/vpndetection-io/sdk-rust-axum/commit/8e5f29ab17f01075b9c4525c4ca83d5bfb590e5a))

## 3.0.13 - 2026-10-16

### Fixes

- Require vpndetection 5.4.3: the spec re-pinned to 2026.10.15 ([`b9fbcb8`](https://github.com/vpndetection-io/sdk-rust-axum/commit/b9fbcb8d0be996214db3ddca623350855a010776))

## 3.0.12 - 2026-10-10

### Fixes

- Require vpndetection 5.4.2: the spec re-pinned to 2026.10.09 ([`9715f65`](https://github.com/vpndetection-io/sdk-rust-axum/commit/9715f65a98d21615ab368361f633cdfed0fbd1d6))

## 3.0.11 - 2026-10-09

### Fixes

- Require vpndetection 5.4.1: an unreadable download link is retried ([`fe3bfb6`](https://github.com/vpndetection-io/sdk-rust-axum/commit/fe3bfb6f53faa7eb745b50d613211029e4fb9d4a))

## 3.0.10 - 2026-10-05

### Features

- Require vpndetection 5.4.0: the authorization code sign-in ([`361532e`](https://github.com/vpndetection-io/sdk-rust-axum/commit/361532e43ccd24fd17de9a369c937202f72751d3))

## 3.0.9 - 2026-10-04

### Fixes

- Require vpndetection 5.3.4, re-pinned to spec 2026.10.03 ([`70e29f1`](https://github.com/vpndetection-io/sdk-rust-axum/commit/70e29f1f59ae3556fc92e9d042e6afea3cf68c03))

## 3.0.8 - 2026-10-02

### Fixes

- Require vpndetection 5.3.3: tokio and chrono floors past their advisories ([`db21ce8`](https://github.com/vpndetection-io/sdk-rust-axum/commit/db21ce80ba3a2d136679996157cac873dcbcb89f))

## 3.0.7 - 2026-09-29

### Fixes

- Require vpndetection 5.3.2: 26 more reserved ranges are answered locally ([`2c8b655`](https://github.com/vpndetection-io/sdk-rust-axum/commit/2c8b655e3258061f1ed091aa40a577f245b85810))

## 3.0.6 - 2026-09-28

### Fixes

- Require vpndetection 5.3.1: IPv4-mapped visitors are looked up, not waved through ([`b968999`](https://github.com/vpndetection-io/sdk-rust-axum/commit/b96899925254e1639e92de2fecb52f17decd4562))

## 3.0.5 - 2026-09-27

### Features

- Require vpndetection 5.3.0: OauthMetadata carries client_id_metadata_document_supported ([`d2c76e0`](https://github.com/vpndetection-io/sdk-rust-axum/commit/d2c76e07037b7320f6f8da798a64b0ab970b13ca))

## 3.0.4 - 2026-09-26

### Fixes

- Require vpndetection 5.2.4: download_bytes no longer aborts the process ([`7fe52a8`](https://github.com/vpndetection-io/sdk-rust-axum/commit/7fe52a8acb043fe78251c62e06e458780da9decb))

## 3.0.3 - 2026-09-25

### Fixes

- Require vpndetection 5.2.3 ([`d7721fb`](https://github.com/vpndetection-io/sdk-rust-axum/commit/d7721fb0d7408bd8f23651af28fa329a8f7066df))
