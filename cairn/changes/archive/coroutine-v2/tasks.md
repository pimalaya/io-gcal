---
cairn: tasks
change: coroutine-v2
---

# Tasks

## A. Read and snapshot

- [x] Read the briefs, io-free's core, io-http's exchange and `HttpUrlLog`, io-gtasks' port (send.rs, client.rs, script.rs, tests/common, its coroutine-v2 change), the family-migration and family-alignment rulings, io-gcal's cairn/spec and src/
- [x] Snapshot master: 221 tests listed with `--all-features` (220 unit and integration, the 9 live tests of tests/google.rs among them, ignored; 1 doc test, `no_run`), clippy clean, `--no-default-features` and `--no-default-features --features client` building; CI runs pimalaya/nix's tests workflow, coverage, and the live Google job

## B. Core

- [x] `gcal_send`, the one exchange (status, redirect as a value, `Retry-After`, a head refused by the host read as `InvalidRequest`), the request builders `gcal_request`, `gcal_request_json`, `gcal_request_with` (the `Authorization` value, the content type and the etag checked for control characters)
- [x] The 38 method coroutines as `async fn`s, same arguments after `io` and `http_auth`, same checks before any request, same logs but the request bodies
- [x] `GcalSendError::UnexpectedRedirect(Url)` with a hand-written `Debug`, both printing through io-http's `HttpUrlLog`; `GcalSendOutput` and `GcalApiError::keep_alive` gone; src/coroutine.rs gone

## C. Client, tests, docs

- [x] `GcalClient`/`GcalClientAsync` written once by `gcal_client_methods!` under `client`, plus `raw`; `GcalClientError` with `Send`, `Transport` and `http_send_error`; `GcalClientStd` and `GcalClientStdOptions` under `std` over io-http's `HttpClientStd`, 60 s reads, `http/1.1` by default, redacting `Debug`
- [x] TLS features, `vendored` and `anyhow` removed; io-free, io-http, io-oauth (dev) and pimalaya-stream by git pins on `coroutine-v2`; the live CI job runs with `--features ical` alone, its TLS provider from the pimalaya-stream dev dependency
- [x] Scripted hosts: src/script.rs (unit tests, the family shape, copied from io-gtasks) and tests/common/mod.rs (`exchange` and `layered` through io-http's real layer over canned bytes, `refused`, plus master's `assert_keeps_unknown`)
- [x] `[[test]]` entries declaring the feature each suite needs, so `--no-default-features --all-targets` builds
- [x] lib.rs header and example (a host answering `HttpSend` itself, now run), README, AGENTS.md, CHANGELOG, the std example

## Notes on master's tests

- Kept under their names: 216 of 220, one renamed and three removed (below). Every assertion on written bytes is kept through io-http's real layer (`exchange`); a constructor's `Err` reads as the coroutine failing with no request asked (`refused`); `.response` goes from every output.
- `authorizes_every_request` checks `host: www.googleapis.com`: master set `Host` by hand, io-http's serializer now writes it from the URL, lowercase.
- `refuses_to_follow_a_redirect` matches `UnexpectedRedirect(url)` and checks one request only was written.
- `refuses_a_token_a_method_or_a_content_type_holding_a_line_break`: the token is refused through the coroutine with no byte written, the method by the host's serializer inside io-http's real layer with no byte written, and the content type where the request is built (`gcal_request_with`), where master refused all three at the first resume.
- tests/paths.rs runs each coroutine inside io-http's real layer and reads the path of the request written, or the error of a coroutine writing nothing, where master resumed it once.
- `refuses_an_entity_tag_holding_a_control_character` reads each refusal with `refused` (nothing asked).
- `surfaces_a_stream_failure` (tests/client.rs): a host failing the read gives `http_send_error() == Some(Net(_))`, where master gave `GcalClientStdError::Io`.
- The trait-pair tests of tests/client.rs run over `Scripted`, an implementor of `GcalClient` answering inside io-http's real layer with canned responses, where master's ran `GcalClientStd` over a scripted stream; `keeps_the_token_out_of_its_debug_output` still builds a `GcalClientStd`, which sends nothing.
- Renamed: `reports_whether_a_refusal_leaves_the_connection_reusable` is `reads_a_refusal_the_same_whatever_the_connection`: `GcalApiError` carries no keep-alive flag, so the test checks the error reads the same whichever `Connection` the server sent.
- Removed: `reports_a_reusable_connection` and `reports_a_closed_connection` (outputs carry no `keep_alive`: connections are the host's, delta "A refusal keeps what the server said"); `swaps_its_stream` (the std client holds no stream: its layer opens and replaces connections itself).
- The live tests of tests/google.rs (ignored, never run here) compile against the trait pair and io-oauth's `coroutine-v2` client; the `// NOTE:` of `mint_token` moved into its doc comment.
- Added: `request_is_asked_as_built`, `empty_success_body_reads_as_an_empty_object`, `redirect_returns_unexpected_redirect`, `redirect_without_location_returns_api_error`, `host_failure_returns_send_error`, `header_value_holding_a_control_character_is_refused`, `head_refused_by_the_host_is_an_invalid_request` (src/v3/send.rs); `a_method_runs_over_the_implementor`, `async_methods_are_send`, `http_send_error_tells_the_network_from_a_refusal`, `raw_sends_the_request_as_it_is`, `std_client_offers_http11_unless_the_options_name_protocols` (src/v3/client.rs); `std_client_runs_raw_over_loopback`, `std_client_connect_failure_is_a_send_error` (tests/client.rs, `std`); the send.rs and client.rs doc examples; `surfaces_an_api_error` also checks `http_send_error` is `None`.

## Left for the controller and the owner

- [x] Fresh review of the port (the controller's, before landing; its findings are not itemised here)
- [ ] The naming of the collection-level methods: a list names the target its items are got as (`gcal_acl_rule_list` for `acl.list`, `gcal_calendar_list_entry_list` for `calendarList.list`, `gcal_event_instance_list` for `events.instances`) and a watch the target of the listing it narrows; `gcal_colors_get` keeps the plural, `colors.get` getting the one `GcalColors` resource, not a list. The alternative reading, the REST resource as target (`gcal_acl_list`, `gcal_calendar_list_list`), is one rename away
- [ ] The content type is checked for control characters where the request is built, beside the token; io-gtasks leaves its content type to the host's serializer (only its builders set one, a constant): align the two crates one way
- [x] `GcalClientStd::run` against a loopback server: `raw` takes any URL, so `std_client_runs_raw_over_loopback` and `std_client_connect_failure_is_a_send_error` (tests/client.rs) reach a plain `http` server on 127.0.0.1 with no base URL option; the fixed `GCAL_API_BASE` binds the methods only
- [x] Owner question: whether io-http's layer should resend writes at all. It resends a PUT or a DELETE once on a new connection when a reused one fails before any byte of the response, so a write whose first attempt landed reads 412 (guarded update or delete), 404 or 410 (an unguarded DELETE), or, for an unguarded `events.update` or an `acl.update` asking `sendUpdates` or `sendNotifications`, notifies twice; the delta, the CHANGELOG and the docs of `is_precondition_failed` and the delete coroutines say so. Answered 2026-12-06 by io-http's safe-resend: no write is sent again, a lost PUT or DELETE failing with its network error, written once (cairn/log/2026-12-06-safe-resend.md)
- [ ] Owner question: whether to drop the start traces of the list, watch, `events.quickAdd`, `events.move` and `calendars.transferOwnership` coroutines, which log the sync and page tokens, `q`, the quick add `text`, the `destination` and the `new_data_owner` as given, as master did, outside the URL redaction
- [ ] The no_std check of `--no-default-features --features client` built for the host target only; no bare-metal target was built
- [ ] Master's `//` comments left in files the port did not rewrite (question 14 of family-migration): src/v3/rest/events/ical.rs (139), tests/events.rs (20), tests/google.rs (24), tests/query.rs (9), tests/send.rs (8), tests/acl.rs (4), tests/channels.rs (4), tests/calendars.rs (2), tests/paths.rs (2)
- [ ] The consumers (neverest, calendula, carillon, the Android app) move in wave 4 (see the report of this change)
- [x] Fold the delta into the spec (requests.md, resources.md, a new client.md, the names in sync.md), log, archive
