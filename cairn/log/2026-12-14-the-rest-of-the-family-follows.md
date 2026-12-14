---
cairn: log
change: the-rest-of-the-family-follows
landed: 2026-12-14
---

# The rest of the family follows

io-gcal follows io-free's change the-core-knows-no-request (rulings of 2026-12-13), as io-jmap, io-msgraph and io-gmail did on 2026-12-13: io-free keeps the coroutine machinery and defines no request, the network requests moving to io-net and the std hosts out of io-free-hosts into one crate per domain. io-free's change the-rest-of-the-family-follows moves the libraries the applications still in production need. Nothing io-gcal does changes; the paths it names moved.

`GcalRun` and `GcalRunAsync` are bound by `io_net::NetIo` instead of `io_free::net::NetIo`, `GcalSession::profile` is an `io_net::connect::NetProfile`, and the network errors reaching a caller through io-http's `HttpSendError` are `io_net::NetError`. The `client` feature pulls io-net beside io-free, pinned by git in `[patch.crates-io]` as io-free is. The dev-dependency on io-free-hosts (`std`, `env`, `time`, `rustls-ring`) is replaced by io-net-std (`rustls-ring`), io-env-std and io-time-std, pinned the same way with io-env and io-time, which they and io-oauth take.

The doctests of src/lib.rs and src/v3/client.rs name `net: io_net_std;`. examples/std_gcal.rs and the live suite (tests/google.rs) name `net: io_net_std;` and `env: io_env_std;` in their catalogue, the live suite `time: io_time_std;` too, and take `NetView` from `io_net_std::view`. The canned net module (tests/scripted/net.rs) takes `Handle` from `io_free::buffer`, the network requests and `NetSlot` from `io_net`, and answers reads through `io_net::NetAnswer::filled`. The pump now forgets a stream's buffer as it hands its close out, so the module no longer removes it by hand. tests/client.rs and tests/send.rs take `NetError` and `NetProfile` from io-net.

Tests: unchanged, 161 passed with the defaults (10 ignored, the live suite among them), 215 with all features (13 ignored), 1 with none (1 ignored), 54 with `ical` alone (1 ignored).

Capabilities moved: client, testing (paths only).
