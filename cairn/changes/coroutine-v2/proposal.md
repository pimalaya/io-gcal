---
cairn: change
id: coroutine-v2
status: active
created: 2026-12-06
---

# io-gcal on io-free, over io-http's exchange request

## Why

The owner ruled on 2026-12-05 (io-free cairn/changes/family-migration, "Owner rulings, 2026-12-05 evening") that every Pimalaya protocol crate moves to io-free, one coroutine model per crate, applications being io-free hosts. io-http defines `HttpSend` (a request and its `NetProfile` up, an owned response back) and `HttpLayer`, which answers it over io-free's network requests with one connection per origin. io-jmap, io-gmail and io-msgraph moved first, io-gtasks as the Google template; the owner's alignment rulings of 2026-12-06 (io-free cairn/changes/family-alignment, "Owner rulings, 2026-12-06") fix the shape every HTTP crate takes, so io-gcal is born aligned and reads like io-gtasks.

Master io-gcal drives its own state machines (`GcalCoroutine::resume`, `GcalYield::WantsRead/WantsWrite`, `gcal_try!`) over io-http 0.9's `Http11Send`; its 38 method coroutines wrap one `GcalSend`. Its std client wraps one boxed stream to `www.googleapis.com` opened by `connect` behind a TLS feature, and exposes the methods as inherent ones (no trait).

## What

- Every method coroutine becomes a plain `async fn` taking `Io<V>`, the credential and the arguments of master's `new`, bounded by `Yields<HttpSend>` only, named Domain-Target-Verb with a singular target. A collection-level method names the target its items are got as: `gcal_event_list`, `gcal_event_instance_list` (`events.instances`), `gcal_acl_rule_list` (`acl.list`), `gcal_calendar_list_entry_list` (`calendarList.list`), `gcal_setting_list`; a `watch` takes the target of the listing it narrows (`gcal_event_watch`, `gcal_acl_rule_watch`, `gcal_calendar_list_entry_watch`, `gcal_setting_watch`). The others take the snake case of their struct (`gcal_event_get`, `gcal_calendar_transfer_ownership`, `gcal_colors_get`, `gcal_free_busy_query`, `gcal_channel_stop`). The list parameters follow (`GcalEventListParams`, `GcalEventInstanceListParams`, `GcalAclRuleListParams`, `GcalCalendarListEntryListParams`, `GcalSettingListParams`), and `GcalEventsOrderBy` becomes `GcalEventOrderBy`.
- One exchange, `gcal_send`, sends a request built by `gcal_request`, `gcal_request_json` or `gcal_request_with` (the `Authorization` header value, JSON, an optional `If-Match` guard) and parses its 2xx body or the Calendar error envelope. Outputs lose `keep_alive` and `GcalSendOutput`, `GcalApiError` its `keep_alive` field: connections are the host's.
- The credential is the whole `Authorization` header value as a `SecretString` (ruling 5), checked for control characters where the request is built, as is a content type.
- A redirect comes back as a value (`HttpRedirect::from_response`) and fails with `UnexpectedRedirect(url)`, the URL printed through io-http's `HttpUrlLog` (ruling 8), as master never followed one.
- `GcalClient`/`GcalClientAsync`, a trait pair written once by a macro under the `client` feature (no std, no pimalaya-stream), every method a Target_Verb default over `run` and `http_auth`, plus the `raw` passthrough; `GcalClientError` with `http_send_error` (ruling 6). `GcalClientStd` and `GcalClientStdOptions` under `std` wrap io-http's `HttpClientStd`, 60 s reads, `http/1.1` offered by default.
- The TLS features go (`rustls-ring`, `rustls-aws`, `native-tls`, `vendored`) and `anyhow` with them: the application enables a provider on pimalaya-stream. `default` is `client` and `std`.
- Request bodies (an event, a calendar, an ACL rule, a calendar list entry, a channel, a free/busy query) are no longer logged at trace.
- The `ical` projection (src/v3/rest/events/ical.rs) and the resource types do not change, the timezone rule of cairn/spec/events-ical.md included.
- io-free, io-http, io-oauth (a dev dependency, for the live test) and pimalaya-stream come by `[patch.crates-io]` git pins on their `coroutine-v2` branches; deny.toml already allows the pimalaya organisation.

Out of scope: an io-pim backend (calendar is not an io-pim capability yet, family-migration P7); the consumers (neverest, calendula, carillon, the Android app), which move in wave 4.
