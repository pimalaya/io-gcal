---
cairn: spec
capability: client
status: current
---

# Client

Behind the `client` feature, the `GcalClient` and `GcalClientAsync` trait pair runs the coroutines of the requests capability over a host the application implements; behind `std`, `GcalClientStd` is a ready host over pimalaya-stream, built from the runtime-free `GcalClientOptions` (`connect`). This file states the contract both keep.

### Requirement: The client trait pair runs coroutines over Http
`GcalClient` and `GcalClientAsync`, `GcalClientError` and `IO` SHALL build under the `client` feature with no std, pulling neither pimalaya-stream nor `rand`. Each trait SHALL require `run`, running a coroutine over io-http's `Http` vocabulary, and `http_auth` (the whole `Authorization` header value, a `SecretString`), and SHALL give every method as a default over them, from one list expanded twice, named Target_Verb with a singular target (`event_list`, `event_instance_list`, `acl_rule_list`, `calendar_list_entry_list`, `setting_list`, their watches alike), plus `raw`, which sends a request the caller built through `gcal_send`; the async twin's futures SHALL be `Send`. `GcalClientError::http_send_error` SHALL give the `HttpSendError` an exchange failed with, walking the source chain with io-http's `http_send_error`, `None` for a failure of the Calendar API's own and for a request refused before any byte of it was sent.

#### Scenario: A connection lost under a method
- GIVEN a client whose host fails the request with `Net(Eof)`
- WHEN `event_delete` runs
- THEN it fails with `Send(Send(Net(Eof)))` and `http_send_error` gives `Net(Eof)`

### Requirement: A host never follows a redirect
A host answering the requests of `Http` SHALL hand a 3xx response back unchanged and SHALL NOT follow it itself: every request carries the `Authorization` of `http_auth`, which following would send to an origin the coroutine never chose. A coroutine for which a redirect belongs to the protocol asks io-http's `HttpRedirectDecide` first; no Calendar coroutine does. The docs of `GcalClient` and `GcalClientAsync` SHALL say so, with the profile the host stamps (`HttpYield::set_profile`) and the read deadline `run` owes the coroutines, which read with none of their own.

### Requirement: The std client keeps one connection per origin
`GcalClientStd` (`std` feature) SHALL answer the requests of `Http` with io-http's `HttpClientStd`, its `HttpLayer` keeping one connection per origin over pimalaya-stream's `NetHost`, a read waiting `read_timeout`, 60 s by default (`GCAL_READ_TIMEOUT`, io-http's own), which bounds the connect, the TLS handshake and each write too. It SHALL offer `http/1.1` through ALPN unless `tls.rustls.alpn` names protocols, which then replace it. `GcalClientStd::new` SHALL take the header value as a `SecretString` and `GcalClientOptions`, and SHALL send nothing. Its `Debug` SHALL NOT show the credential. The crate SHALL pick no TLS provider. The layer resends a request of a safe method (GET) once on a new connection when a reused one fails before any byte of the response, io-http's family policy. A write lost that way (PUT, DELETE, POST, PATCH) SHALL fail with the network error that lost it, written once, which `GcalClientError::http_send_error` finds: its first attempt may have landed, so the caller reads the resource again before sending it again. Sent again after a landed first attempt, a guarded `events.update` or `events.delete` would fail with 412, the caller's own write having moved the etag; an unguarded DELETE (`calendars.delete`, `acl.delete`, `calendarList.delete`, `events.delete` without an etag) with 404 or 410, the resource already gone; and an unguarded update asking `sendUpdates` (`events.update`) or `sendNotifications` (`acl.update`) would be applied twice and might notify twice. The docs of `GcalClientStd`, `GcalClient` and `GcalClientAsync` SHALL say so.

### Requirement: The client modules split by concern
`v3::client` SHALL hold the trait pair, the macro expanding them and `IO`; `v3::client::error` SHALL hold `GcalClientError`; `v3::client::std` (`std` feature) SHALL hold `GcalClientStd`; `v3::client::connect` (`connect` feature) SHALL hold `GcalClientOptions` and `GCAL_READ_TIMEOUT`, which need no runtime, so a future async client (client/tokio.rs beside client/std.rs) takes the same options. `connect` SHALL pull pimalaya-stream with `std` and without `net`, and `std` SHALL imply `connect`. No module SHALL re-export another's items.

#### Scenario: The options without a runtime
- GIVEN io-gcal built with `--no-default-features --features connect`
- WHEN a caller builds `GcalClientOptions::default()`
- THEN it compiles, pimalaya-stream's `net` off, and `read_timeout` is 60 s
