---
cairn: change
id: two-level-tests
status: active
created: 2026-12-14
---

# Two levels of tests

## Why

GUIDELINES tests-002 and the owner's rulings of 2026-12-14 (io-free cairn/changes/family-two-level-tests, rulings 1 to 9 and its correction): a crate tests on two levels. Unit tests live in src/, touch no network and drive a coroutine by hand. Integration tests live in tests/ and run production code through the public API against real implementations: here the Google test account (pimalaya.org Workspace). A hand-written peer or a module standing in for the network inside an `app!` catalogue is a fake and goes. Production code holds no test code; a failure policy is a pure decision a unit test covers.

This revision replaces the inventory written earlier on 2026-12-14, before rulings 2, 5, 6, 8 and 9 and before the correction. tests/scripted/ holds two different things, read from the code rather than its name:

- a hand driver: tests/scripted/mod.rs `script`, `refused`, `Run` (with `requests`, `decides`, `wire`), the `HttpOutput` and `HttpResponse` builders `send`, `ok`, `send_with`, `fail`, `response`, `wire`, `name`, `kind` and `IO` (lines 34-35, 51-88, 188-198, 241-350; 161 lines). A `Pump` over `Http` resumed by the test, each yield answered in process with a canned reply, no socket and no host module. A test using only it is H.
- a fake: tests/scripted/mod.rs `blocking` (`app!`) and `futures` (`app_async!`) catalogues over `NetCanned` (lines 36-48), the wire byte builders `http_response`, `json_response`, `empty_response`, and `exchange`, `layered`, `split_requests` running io-http's real layer on them (lines 96-186); tests/scripted/net.rs `NetCanned` (98 lines, identical to io-gmail's). A test going through it is F, or U or D when what it pins is pure or covered elsewhere.
- shared by both: `auth` (90-94), the wire string helpers `request_line`, `request_body`, `assert_query`, `assert_no_query` and the serde helper `assert_keeps_unknown` (200-239).

The earlier inventory's C rows split by the helper they actually use: 45 ran through `exchange` or the fake catalogue (now F, rewritten by hand), 16 through `script` or `refused` (now H). Its L rows are I.

This change is the inventory and the plan. No code moved yet.

## Live tests today

tests/google.rs, 9 tests, all `#[ignore]`d, run by CI (`google-tests` job of .github/workflows/tests.yml: `cargo test --features ical --test google -- --ignored --test-threads 1`, key from the `GOOGLE_SERVICE_ACCOUNT_KEY` secret) against the pimalaya.org Workspace, as the service account and as `google@pimalaya.org` through domain-wide delegation. Every call goes through `GcalRun` on an `app!` catalogue over io-net-std, so through `GcalSession::run` and io-http's layer.

| Test | Principal | Covers |
|---|---|---|
| `account` | service account | `gcal_colors_get` (palettes not empty), `gcal_setting_list` and `gcal_setting_get` (get only when a setting is listed), `gcal_calendar_list_entry_list` (default params) |
| `delegated_account` | delegated | the same, short of the settings |
| `calendar` | service account | calendars insert, get, patch (other fields kept), update (other fields dropped), calendar list entry get and patch; events insert, get, patch guarded by an etag, update, import (iCalUID kept), a timed series anchored in a zone (expands to three), instances, quick add, list (`singleEvents`, `maxResults`), delete, incremental list on the sync token (deletion reported cancelled), move; ACL list, insert, get, patch, update, delete (delete only reported); free/busy query (busy periods); calendars delete in cleanup (only reported) |
| `delegated_calendar` | delegated | `calendar` short of the entry patch, the ACL and the free/busy query |
| `insert_keeps_ical_uid` | delegated | event insert with an iCalUID, a guest and `sendUpdates=all`, get, list by `iCalUID`, delete with `sendUpdates=all` |
| `subscription` | both | ACL insert of a user rule, the delegated user reading the shared calendar and its events (default list params); calendar list entry insert, update and delete (refused with `cannotUnsubscribeFromOwnedCalendar`, asserted) |
| `ical` | service account | `GcalEvent::from_ical`, import, get, `to_ical` (stash restored), `merge` onto the server copy, update guarded by an etag |
| `ical_instances` | service account | one occurrence written through its instance: moved, deleted, reverted, edited beside its series, read back through `to_ical_series` |
| `ical_series_with_its_instances` | service account | `GcalEventSeries` with an EXDATE and an override: master imported, override merged onto its instance and updated |

Not live, by design (module doc of tests/google.rs): every `watch` (a public HTTPS webhook is needed), `channels.stop`, `calendars.transferOwnership`, `calendars.clear` (refused on the service account's own calendars), and `GcalRunAsync`.

## Counts

207 tests in 13 binaries of tests/, 16 in src/ (src/v3/rest/events/ical.rs, pure, they conform and stay).

| tests/ file | Tests | D | U | H | F | I |
|---|---|---|---|---|---|---|
| acl.rs | 15 | 3 | 4 | 0 | 8 | 0 |
| calendar_list.rs | 16 | 4 | 5 | 1 | 6 | 0 |
| calendars.rs | 11 | 4 | 3 | 1 | 3 | 0 |
| channels.rs | 6 | 0 | 5 | 0 | 1 | 0 |
| client.rs | 20 | 15 | 2 | 1 | 2 | 0 |
| colors.rs | 2 | 1 | 1 | 0 | 0 | 0 |
| events.rs | 53 | 11 | 22 | 6 | 14 | 0 |
| freebusy.rs | 4 | 1 | 2 | 1 | 0 | 0 |
| google.rs | 9 | 0 | 0 | 0 | 0 | 9 |
| ical.rs | 37 | 0 | 37 | 0 | 0 | 0 |
| paths.rs | 2 | 0 | 0 | 0 | 2 | 0 |
| send.rs | 28 | 7 | 9 | 6 | 6 | 0 |
| settings.rs | 4 | 1 | 0 | 0 | 3 | 0 |
| **Total** | **207** | **47** | **90** | **16** | **45** | **9** |

- D (47): delete, the covering test named on each line. A D row naming an F or H row as its cover (paths.rs `writes_every_id_as_one_encoded_segment`, events.rs listings) stays covered once that row is rewritten.
- U (90): pure tests of a type, a parser or an error: 79 touch no host today (serde of the enums and resources, the iCalendar bridge, `GcalApiError::parse`, `gcal_request_with`, `Debug` redaction), 11 read their value through the fake `exchange` only to get it parsed. They move to the test module of the file holding the item.
- H (16): already driven by hand through `script` or `refused` (161 lines of helper). Their place is the family question Q6 (question 1).
- F (45): through the fake. 41 rewritten by hand on the coroutine named in the row (assert the `HttpRequest` asked, answer an `HttpResponse` or an `HttpSendError`), `GcalSession::run` by hand on the `Net` vocabulary for the profile row; 3 turn into integration asserts if ruled (question 5: `deletes_a_rule`, `deletes_a_calendar`, `gets_a_setting`); `async_commands_are_send` becomes a compile-time check without a catalogue or goes (question 4).
- C, O, P, G, K (0): no test goes through anything but the fake or the hand driver; no orchestration (library); the one failure policy, whether a refusal is worth sending again (`GcalApiError::is_retryable`, `is_rate_limited`), is already pure, its tests U; connection reuse, reopening and the resend of a safe request are io-http's layer; no test installs a global logger or allocator.
- I (9): the live suite stays, extended per the gaps.

## Test-only code

In production files: none. The only `#[cfg(test)]` item is the test module closing src/v3/rest/events/ical.rs (lines 1837 to 2626, 790 lines), a real test module. No test-only constructor, constant or seam: `GcalSession::layer` (and its `probe`, which the tests turn off) and `GcalSession::profile` are public production fields. The doctest of src/lib.rs (lines 195 to 253) already drives `gcal_event_list` by hand with no network; the other doc examples are `rust,ignore`.

In tests/, fakes:

| File | Lines | What |
|---|---|---|
| tests/scripted/net.rs | 1-98 (98) | `NetCanned`, a canned net module served inside an `app!` catalogue (every connect opens, writes kept, reads handed canned responses, optional failing reads) |
| tests/scripted/mod.rs | 36-48 (13) | `blocking` and `futures` catalogues over `NetCanned` |
| tests/scripted/mod.rs | 96-186 (91) | wire byte builders, `exchange`, `layered`, `split_requests`: io-http's layer over the canned bytes |
| tests/client.rs | 38-75 (38) | `Scripted`, `client`, `written`: a blocking catalogue over `NetCanned` with a session |

In tests/, hand driver (not a fake, place per Q6): tests/scripted/mod.rs 34-35, 51-88, 188-198, 241-350 (161 lines), with `auth` and the string and serde helpers (90-94, 200-239, 44 lines) shared today with the fake.

## Tables

Covering tests: "live `calendar`" means tests/google.rs `calendar` (and `delegated_calendar` where the delegation allows it). For F rewritten by hand, the target names the coroutine and the scenario; "asked URL" means the URL of the `HttpSend` request the coroutine yields. The Helper column says what the test runs through today: fake `exchange` (or `layered`), the fake catalogue (tests/client.rs), the hand driver (`script`, `refused`), or none.

### tests/acl.rs

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| acl.rs | `lists_the_rules_of_a_calendar` | F | fake `exchange` | Pins every list query key; live lists with none | by hand: `gcal_acl_rule_list`: all params, asked URL, 200 list parsed |
| acl.rs | `lists_the_rules_without_any_parameter` | F | fake `exchange` | A false flag stays off the URL | by hand: `gcal_acl_rule_list`: default params, bare path |
| acl.rs | `escapes_the_calendar_id_of_a_listing` | D | fake `exchange` | Covered by paths.rs `writes_every_id_as_one_encoded_segment`, which writes an `@` id for every coroutine | delete |
| acl.rs | `gets_a_rule` | D | fake `exchange` | Live `calendar` gets the rule it inserted and asserts its role | delete |
| acl.rs | `inserts_a_rule` | D | fake `exchange` | Live `calendar` inserts a rule; the body shape is pinned by `patches_a_rule` | delete |
| acl.rs | `inserts_a_rule_without_notifying_the_grantee` | F | fake `exchange` | Live passes `Some(false)` but cannot see the query | by hand: `gcal_acl_rule_insert`: `sendNotifications=false` in the asked URL |
| acl.rs | `updates_a_rule` | F | fake `exchange` | `sendNotifications=true` never asked live | by hand: `gcal_acl_rule_update`: asked URL |
| acl.rs | `patches_a_rule` | F | fake `exchange` | A patch body carries only the changed field | by hand: `gcal_acl_rule_patch`: asked body |
| acl.rs | `patches_a_rule_notifying_the_grantee` | F | fake `exchange` | Query flag not visible live | by hand: `gcal_acl_rule_patch`: `sendNotifications=true` |
| acl.rs | `deletes_a_rule` | F | fake `exchange` | Live deletes the rule but only reports a failure | integration: assert the live ACL delete (gap 1), then delete; or by hand: `gcal_acl_rule_delete`, DELETE path, 204 read (question 5) |
| acl.rs | `watches_the_rules_of_a_calendar` | F | fake `exchange` | Watch is not live | by hand: `gcal_acl_rule_watch`: asked URL and channel body, channel parsed |
| acl.rs | `spells_out_every_access_role` | U | none | Serde of an enum | `GcalAccessRole` (src/v3/rest/acl.rs) |
| acl.rs | `spells_out_every_scope_type` | U | none | Serde of an enum | `GcalAclScopeType` (src/v3/rest/acl.rs) |
| acl.rs | `keeps_an_access_role_it_does_not_know` | U | none | Serde of an enum | `GcalAccessRole` |
| acl.rs | `keeps_a_scope_type_it_does_not_know` | U | none | Serde of an enum | `GcalAclScopeType` |

### tests/calendar_list.rs

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| calendar_list.rs | `lists_the_calendar_list` | F | fake `exchange` | Pins every list query key | by hand: `gcal_calendar_list_entry_list`: all params, asked URL, entry parsed |
| calendar_list.rs | `lists_the_calendar_list_without_any_parameter` | D | fake `exchange` | Live `account` lists with default params | delete |
| calendar_list.rs | `reports_the_entries_an_incremental_listing_deleted` | U | fake `exchange` | Only the parse of `deleted` is asserted | `GcalCalendarList` deserialize (src/v3/rest/calendar_list.rs) |
| calendar_list.rs | `gets_an_entry` | D | fake `exchange` | Live `calendar` gets the entry and asserts its access role | delete |
| calendar_list.rs | `inserts_an_entry` | D | fake `exchange` | Live `subscription` inserts an entry by id and asserts it | delete |
| calendar_list.rs | `inserts_an_entry_with_explicit_colours` | F | fake `exchange` | `colorRgbFormat=true` never asked live | by hand: `gcal_calendar_list_entry_insert`: asked URL |
| calendar_list.rs | `refuses_an_entry_without_a_calendar_id` | H | hand driver | Refusal before any request | `gcal_calendar_list_entry_insert`: completes on first resume with `InvalidRequest` |
| calendar_list.rs | `updates_an_entry` | F | fake `exchange` | `colorRgbFormat=false` and the body not checked live | by hand: `gcal_calendar_list_entry_update`: asked URL and body |
| calendar_list.rs | `patches_an_entry` | F | fake `exchange` | Live does not check that a patch carries only what it changes | by hand: `gcal_calendar_list_entry_patch`: asked body |
| calendar_list.rs | `patches_an_entry_with_explicit_colours` | F | fake `exchange` | Query flag not visible live | by hand: `gcal_calendar_list_entry_patch`: `colorRgbFormat=true` |
| calendar_list.rs | `deletes_an_entry` | D | fake `exchange` | Live `subscription` asserts the delete refused with `cannotUnsubscribeFromOwnedCalendar`, which proves the path | delete |
| calendar_list.rs | `watches_the_calendar_list` | F | fake `exchange` | Watch is not live | by hand: `gcal_calendar_list_entry_watch`: asked URL |
| calendar_list.rs | `round_trips_the_notification_settings_of_an_entry` | U | none | Serde of a resource | `GcalCalendarListEntry` |
| calendar_list.rs | `spells_out_every_notification_type` | U | none | Serde of an enum | `GcalCalendarNotificationType` |
| calendar_list.rs | `keeps_a_notification_type_it_does_not_know` | U | none | Serde of an enum | `GcalCalendarNotificationType` |
| calendar_list.rs | `lists_the_calendars_past_an_access_role_it_does_not_know` | U | fake `exchange` | Only the parse and rewrite of unknown values is asserted | `GcalCalendarList` deserialize, `GcalCalendarListEntry` serialize |

### tests/calendars.rs

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| calendars.rs | `gets_a_calendar` | D | fake `exchange` | Live `calendar` gets the calendar and asserts summary and zone | delete |
| calendars.rs | `inserts_a_calendar` | D | fake `exchange` | Live `calendar` inserts summary and zone, then reads them back | delete |
| calendars.rs | `refuses_a_calendar_without_a_summary` | H | hand driver | Refusal before any request | `gcal_calendar_insert`: `InvalidRequest` on first resume |
| calendars.rs | `updates_a_calendar` | D | fake `exchange` | Live `calendar` asserts an update drops the fields it does not carry | delete |
| calendars.rs | `patches_a_calendar` | D | fake `exchange` | Live `calendar` asserts a patch keeps the fields it does not carry | delete |
| calendars.rs | `deletes_a_calendar` | F | fake `exchange` | Live deletes only in cleanup, a failure reported not asserted | integration: assert the live calendar delete (gap 1), then delete; or by hand: `gcal_calendar_delete`, DELETE path, 204 read (question 5) |
| calendars.rs | `clears_a_calendar` | F | fake `exchange` | Not live; the `content-length: 0` line is io-http's serializer | by hand: `gcal_calendar_clear`: POST path, empty body |
| calendars.rs | `transfers_the_ownership_of_a_calendar` | F | fake `exchange` | Not live | by hand: `gcal_calendar_transfer_ownership`: asked URL (`newDataOwner`, `useAdminAccess`) |
| calendars.rs | `round_trips_the_event_labels_of_a_calendar` | U | none | Serde of a resource | `GcalCalendar` (src/v3/rest/calendars.rs) |
| calendars.rs | `spells_out_every_conference_solution_type` | U | none | Serde of an enum | `GcalConferenceSolutionType` |
| calendars.rs | `keeps_a_conference_solution_type_it_does_not_know` | U | none | Serde of an enum | `GcalConferenceSolutionType` |

### tests/channels.rs

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| channels.rs | `stops_a_channel` | F | fake `exchange` | Not live | by hand: `gcal_channel_stop`: POST path, body with both ids |
| channels.rs | `serializes_a_whole_channel` | U | none | Serde of a resource | `GcalChannel` (src/v3/rest/channels.rs) |
| channels.rs | `parses_an_established_channel` | U | none | Serde of a resource | `GcalChannel` |
| channels.rs | `accepts_both_spellings_of_the_webhook_type` | U | none | Serde of an enum | `GcalChannelType` |
| channels.rs | `keeps_a_channel_type_it_does_not_know` | U | none | Serde of an enum | `GcalChannelType` |
| channels.rs | `hides_the_token_of_a_channel_from_its_debug` | U | none | `Debug` redaction | `GcalChannel` `Debug` |

### tests/client.rs

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| client.rs | `walks_the_calendar_list` | D | fake catalogue | Live `account` and `calendar` run both commands | delete |
| client.rs | `walks_a_calendar_lifecycle` | D | fake catalogue | Live `calendar` runs insert, get, update, patch, delete; `gcal_calendar_clear` is covered at the coroutine only (question 3) | delete |
| client.rs | `walks_an_event_lifecycle` | D | fake catalogue | Live `calendar` runs the eight event commands | delete |
| client.rs | `reads_the_account_wide_resources` | D | fake catalogue | Live `account` and `calendar` run colors, settings and free/busy | delete |
| client.rs | `opens_and_closes_a_notification_channel` | D | fake catalogue | Coroutines covered by events.rs `watches_the_events_of_a_calendar` and channels.rs `stops_a_channel`, the `run_traits!` glue by io-free tests/run_traits.rs `a_library_command_runs_on_a_blocking_catalogue` (question 3) | delete |
| client.rs | `manages_the_sharing_of_a_calendar` | D | fake catalogue | Live `calendar` runs ACL list, get and delete | delete |
| client.rs | `writes_the_calendar_list` | D | fake catalogue | Live `calendar` and `subscription` run insert, update, patch, delete; watch as above | delete |
| client.rs | `writes_the_sharing_of_a_calendar` | D | fake catalogue | Live `calendar` runs ACL insert, update, patch; watch as above | delete |
| client.rs | `covers_the_remaining_verbs` | D | fake catalogue | Live runs event update and import; settings watch and transfer ownership as above | delete |
| client.rs | `surfaces_an_api_error` | D | fake catalogue | Live `subscription` asserts an API refusal through a command; send.rs `surfaces_the_error_envelope` | delete |
| client.rs | `surfaces_a_stream_failure` | D | fake catalogue | Mapping covered by `http_send_error_tells_the_network_from_a_refusal` (H); the layer's net failure by io-http tests/layer.rs `a_refusal_is_told_from_a_failure_of_the_exchange` | delete |
| client.rs | `commands_lent_one_session_share_its_connection` | D | fake catalogue | Reuse is io-http's layer (tests/layer.rs `send_reuses_the_connection_of_its_origin`); the credential per request by send.rs `request_is_asked_as_built` | delete |
| client.rs | `a_command_connects_with_the_session_profile` | F | fake catalogue | The profile stamp is io-gcal's own (`request.set_profile` in `GcalSession::run`) | by hand: `GcalSession::run` on the `Net` vocabulary, its first yield a `NetConnect` carrying the session's profile |
| client.rs | `a_refused_argument_opens_nothing` | D | fake catalogue | A coroutine completing on first resume asks nothing: paths.rs `refuses_an_id_that_names_no_segment` | delete |
| client.rs | `a_raw_request_runs_through_the_session` | D | fake catalogue | Every live command runs through `GcalSession::run`; `gcal_request` and `gcal_send` by send.rs `request_is_asked_as_built` | delete |
| client.rs | `a_command_runs_on_an_async_catalogue` | D | fake catalogue | io-free tests/run_traits.rs `a_library_command_runs_on_an_async_catalogue` | delete |
| client.rs | `async_commands_are_send` | F | fake catalogue | A compile-time property, no exchange (question 4) | a compile-time check without the fake catalogue: `GcalSession::run` over each coroutine, generic over `V: NetIo + Send`, in src/v3/client.rs tests; or delete (question 4) |
| client.rs | `session_debug_hides_its_credential` | U | none | `Debug` redaction | `GcalSession` `Debug` (src/v3/client.rs) |
| client.rs | `http_send_error_tells_the_network_from_a_refusal` | H | hand driver | Walks five coroutines through `script` but asserts only the error mapping | `GcalSendError::http_send_error` over each `HttpSendError` and an `Api` error (src/v3/send.rs) |
| client.rs | `no_error_message_repeats_its_source` | U | none | `Display` and `source` of the error | `GcalSendError` (src/v3/send.rs) |

### tests/colors.rs

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| colors.rs | `gets_the_palettes` | D | fake `exchange` | Live `account` gets both palettes, asserted not empty | delete |
| colors.rs | `parses_empty_palettes` | U | none | Serde of a resource | `GcalColors` (src/v3/rest/colors.rs) |

### tests/events.rs

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| events.rs | `lists_the_events_of_a_calendar` | F | fake `exchange` | Pins every list query key | by hand: `gcal_event_list`: all params, asked URL, page parsed |
| events.rs | `lists_the_events_without_any_parameter` | D | fake `exchange` | Live `subscription` lists with default params and asserts the event | delete |
| events.rs | `lists_the_events_incrementally` | D | fake `exchange` | Live `calendar` lists on a sync token and asserts the deletion cancelled | delete |
| events.rs | `reports_an_expired_sync_token` | D | fake `exchange` | send.rs `tells_a_deleted_resource_from_an_expired_sync_token` | delete |
| events.rs | `never_sends_the_deprecated_parameters` | F | fake `exchange` | Absence of two keys in the URL | by hand: `gcal_event_list`: asked URL |
| events.rs | `gets_an_event` | D | fake `exchange` | Live `calendar` gets the event and asserts it | delete |
| events.rs | `gets_an_event_with_scalar_parameters` | F | fake `exchange` | `maxAttendees` and `timeZone` never asked live | by hand: `gcal_event_get`: asked URL |
| events.rs | `inserts_an_event` | F | fake `exchange` | Five query params and the body | by hand: `gcal_event_insert`: asked URL and body |
| events.rs | `inserts_an_event_without_any_parameter` | D | fake `exchange` | Live `calendar` inserts with default params | delete |
| events.rs | `refuses_an_event_without_a_start_or_an_end` | H | hand driver | Refusal before any request | `gcal_event_insert`: `InvalidRequest` on first resume |
| events.rs | `refuses_a_timed_series_without_a_time_zone` | H | hand driver | Refusal before any request | `gcal_event_insert`, `gcal_event_import`: `InvalidRequest` on first resume |
| events.rs | `accepts_a_series_anchored_in_a_time_zone` | D | fake `exchange` | Live `calendar` inserts a series anchored in Europe/Paris | delete |
| events.rs | `accepts_an_all_day_series_without_a_time_zone` | F | fake `exchange` | Not live | by hand: `gcal_event_insert`: an all-day series is asked |
| events.rs | `tells_an_unanchored_boundary_from_an_anchored_one` | U | none | Already pure | `GcalEventDateTime::is_timed_without_time_zone` (src/v3/rest/events.rs) |
| events.rs | `updates_an_event` | F | fake `exchange` | `sendUpdates=externalOnly` never asked live | by hand: `gcal_event_update`: asked URL |
| events.rs | `patches_an_event` | D | fake `exchange` | Live `calendar` asserts a patch keeps the fields it does not carry | delete |
| events.rs | `deletes_an_event` | D | fake `exchange` | Live `calendar` deletes and sees the deletion in the incremental list | delete |
| events.rs | `guards_a_write_on_an_entity_tag` | F | fake `exchange` | Live guards a patch but cannot see the header | by hand: `gcal_event_update`, `gcal_event_patch`, `gcal_event_delete`: `If-Match` asked |
| events.rs | `leaves_an_unguarded_write_unconditional` | F | fake `exchange` | Absence of a header | by hand: `gcal_event_update`: no `If-Match` |
| events.rs | `refuses_an_entity_tag_holding_a_control_character` | H | hand driver | Refusal before any request | update, patch, delete: `InvalidRequest` on first resume |
| events.rs | `reports_a_stale_entity_tag` | U | fake `exchange` | Only the 412 reading is asserted | `GcalApiError::parse`, `GcalSendError::is_precondition_failed` |
| events.rs | `deletes_an_event_notifying_nobody` | F | fake `exchange` | `sendUpdates=none` never asked live | by hand: `gcal_event_delete`: asked URL |
| events.rs | `imports_an_event` | F | fake `exchange` | Query params not checked live | by hand: `gcal_event_import`: asked URL and body |
| events.rs | `refuses_an_import_without_an_ical_uid` | H | hand driver | Refusal before any request | `gcal_event_import`: `InvalidRequest` on first resume |
| events.rs | `refuses_an_import_without_a_start_or_an_end` | H | hand driver | Refusal before any request | `gcal_event_import`: `InvalidRequest` on first resume |
| events.rs | `lists_the_instances_of_a_series` | F | fake `exchange` | Query params not checked live | by hand: `gcal_event_instance_list`: asked URL |
| events.rs | `writes_a_series_with_its_instances` | D | fake `exchange` | Live `ical_series_with_its_instances` runs the same flow; the merge by ical.rs `a_merge_keeps_the_instance_the_server_names` | delete |
| events.rs | `moves_an_event` | F | fake `exchange` | `sendUpdates` and the empty body not checked live | by hand: `gcal_event_move`: asked URL, empty body |
| events.rs | `quick_adds_an_event` | D | fake `exchange` | `writes_the_whole_query_of_a_listing_and_of_a_quick_add`; live `calendar` quick adds | delete |
| events.rs | `refuses_a_blank_quick_add_text` | H | hand driver | Refusal before any request | `gcal_event_quick_add`: `InvalidRequest` on first resume |
| events.rs | `watches_the_events_of_a_calendar` | F | fake `exchange` | Watch is not live | by hand: `gcal_event_watch`: asked URL, channel parsed |
| events.rs | `round_trips_a_whole_event` | U | none | Serde of a resource | `GcalEvent` (src/v3/rest/events.rs) |
| events.rs | `parses_a_home_office_working_location` | U | none | Serde of a resource | `GcalEvent` |
| events.rs | `parses_a_pending_conference_create_request` | U | none | Serde of a resource | `GcalEvent` |
| events.rs | `parses_an_empty_events_collection` | U | none | Serde of a resource | `GcalEvents` |
| events.rs | `spells_out_every_event_enum` | U | none | Serde of the enums | the event enums |
| events.rs | `spells_out_the_send_updates_values` | D | fake `exchange` | `inserts_an_event` (all), `updates_an_event` (externalOnly), `deletes_an_event_notifying_nobody` (none) | delete |
| events.rs | `keeps_an_event_status_it_does_not_know` | U | none | Serde of an enum | `GcalEventStatus` |
| events.rs | `keeps_a_transparency_it_does_not_know` | U | none | Serde of an enum | `GcalEventTransparency` |
| events.rs | `keeps_a_visibility_it_does_not_know` | U | none | Serde of an enum | `GcalEventVisibility` |
| events.rs | `keeps_an_event_type_it_does_not_know` | U | none | Serde of an enum | `GcalEventType` |
| events.rs | `keeps_a_response_status_it_does_not_know` | U | none | Serde of an enum | `GcalEventAttendeeResponseStatus` |
| events.rs | `keeps_an_async_operation_it_does_not_know` | U | none | Serde of an enum | `GcalEventAttendeeAsyncOperation` |
| events.rs | `keeps_a_reminder_method_it_does_not_know` | U | none | Serde of an enum | `GcalEventReminderMethod` |
| events.rs | `keeps_a_birthday_type_it_does_not_know` | U | none | Serde of an enum | `GcalEventBirthdayType` |
| events.rs | `keeps_an_auto_decline_mode_it_does_not_know` | U | none | Serde of an enum | `GcalEventAutoDeclineMode` |
| events.rs | `keeps_a_chat_status_it_does_not_know` | U | none | Serde of an enum | `GcalEventChatStatus` |
| events.rs | `keeps_a_working_location_type_it_does_not_know` | U | none | Serde of an enum | `GcalEventWorkingLocationType` |
| events.rs | `keeps_a_conference_request_status_it_does_not_know` | U | none | Serde of an enum | `GcalConferenceRequestStatusCode` |
| events.rs | `keeps_an_entry_point_type_it_does_not_know` | U | none | Serde of an enum | `GcalEntryPointType` |
| events.rs | `lists_a_page_holding_values_it_does_not_know` | U | fake `exchange` | Only the parse and the body written back are asserted | `GcalEvents` deserialize, `GcalEvent` serialize |
| events.rs | `hides_the_access_codes_of_an_entry_point_from_its_debug` | U | none | `Debug` redaction | `GcalEntryPoint` `Debug` |
| events.rs | `writes_the_whole_query_of_a_listing_and_of_a_quick_add` | F | fake `exchange` | Order, repetition and encoding of the query | by hand: `gcal_event_list`, `gcal_event_quick_add`: whole asked URL |

### tests/freebusy.rs

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| freebusy.rs | `queries_the_busy_periods` | D | fake `exchange` | Live `calendar` queries and asserts busy periods | delete |
| freebusy.rs | `sends_the_expansion_caps` | U | fake `exchange` | Only the body is asserted, the serde of the request | `GcalFreeBusyRequest` serialize (src/v3/rest/freebusy.rs) |
| freebusy.rs | `refuses_a_query_without_any_calendar` | H | hand driver | Refusal before any request | `gcal_free_busy_query`: `InvalidRequest` on first resume |
| freebusy.rs | `parses_the_per_calendar_and_per_group_errors` | U | none | Serde of a resource | `GcalFreeBusyResponse` |

### tests/google.rs

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| google.rs | `account` | I | Google account | Live, existing | keep |
| google.rs | `delegated_account` | I | Google account | Live, existing | keep |
| google.rs | `calendar` | I | Google account | Live, existing | keep |
| google.rs | `delegated_calendar` | I | Google account | Live, existing | keep |
| google.rs | `insert_keeps_ical_uid` | I | Google account | Live, existing | keep |
| google.rs | `subscription` | I | Google account | Live, existing | keep |
| google.rs | `ical` | I | Google account | Live, existing | keep |
| google.rs | `ical_instances` | I | Google account | Live, existing | keep |
| google.rs | `ical_series_with_its_instances` | I | Google account | Live, existing | keep |

### tests/ical.rs

All 37 are pure tests of the iCalendar bridge through its public API (no host, `ical` feature); they move to the test module closing src/v3/rest/events/ical.rs, beside its 16, where they may name private items. Check for overlap with those 16 while merging.

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| ical.rs | `every_managed_field_survives_the_round_trip` | U | none | Pure mapping | `GcalEvent::from_ical`, `to_ical` |
| ical.rs | `both_boundary_shapes_project_and_a_floating_one_is_refused` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `a_duration_gives_the_end_in_the_shape_of_the_start` | U | none | Pure mapping | `from_ical` |
| ical.rs | `a_duration_is_dropped_for_the_dtend_it_became` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `a_duration_that_gives_no_end_is_refused_by_name` | U | none | Pure mapping | `from_ical` |
| ical.rs | `a_timed_event_without_end_ends_at_its_start` | U | none | Pure mapping | `from_ical` |
| ical.rs | `an_all_day_event_without_end_lasts_one_day` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `a_given_end_is_kept_and_an_unreadable_one_refused` | U | none | Pure mapping | `from_ical` |
| ical.rs | `a_zero_length_event_projects_without_dtend` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `a_stashed_end_never_comes_back` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `a_named_zone_arrives_with_the_definition_it_references` | U | none | Pure mapping | `to_ical` |
| ical.rs | `a_zone_named_by_a_stashed_line_is_defined_too` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `a_zone_named_across_a_fold_is_still_seen` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `an_offset_less_boundary_never_takes_the_server_zone` | U | none | Pure mapping | `from_ical`, `merge` |
| ical.rs | `a_zoned_stamp_keeps_its_zone_so_a_series_expands_where_it_should` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `a_stamp_reads_as_wall_time_in_the_zone_google_names` | U | none | Pure mapping | `to_ical` |
| ical.rs | `an_override_names_its_occurrence_in_the_zone_of_its_series` | U | none | Pure mapping | `GcalEventSeries`, `to_ical_series` |
| ical.rs | `a_zone_the_database_does_not_know_keeps_the_instant` | U | none | Pure mapping | `to_ical` |
| ical.rs | `a_second_projection_reproduces_the_first_one_byte_for_byte` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `a_non_vevent_component_is_refused_by_name` | U | none | Pure mapping | `from_ical` |
| ical.rs | `each_entry_point_is_minted_as_a_conference_and_dropped_on_the_way_back` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `a_conference_minted_under_its_former_name_is_dropped_too` | U | none | Pure mapping | `from_ical` |
| ical.rs | `an_online_meeting_asked_for_becomes_a_stable_meet_request` | U | none | Pure mapping | `from_ical` |
| ical.rs | `a_merge_keeps_the_conference_the_server_holds` | U | none | Pure mapping | `merge` |
| ical.rs | `an_alarm_google_cannot_model_stays_in_the_stash` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `an_exception_names_the_instance_it_replaces` | U | none | Pure mapping | `replaces`, `to_ical` |
| ical.rs | `a_series_and_its_exception_fold_into_one_resource` | U | none | Pure mapping | `to_ical_series` |
| ical.rs | `a_folded_exception_gets_the_zone_it_names_defined` | U | none | Pure mapping | `to_ical_series` |
| ical.rs | `a_document_holding_one_occurrence_reads_as_that_instance` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `a_series_reads_as_its_master_whatever_comes_first` | U | none | Pure mapping | `from_ical` |
| ical.rs | `a_merge_keeps_the_instance_the_server_names` | U | none | Pure mapping | `merge` |
| ical.rs | `a_series_carries_its_override_to_its_instance` | U | none | Pure mapping | `GcalEventSeries` |
| ical.rs | `an_instance_finds_the_occurrence_it_replaces` | U | none | Pure mapping | `GcalEventSeries`, `replaces` |
| ical.rs | `what_google_cannot_hold_of_a_series_is_named` | U | none | Pure mapping | `GcalEventSeries::left_out` |
| ical.rs | `a_folded_recurrence_line_is_sent_unfolded` | U | none | Pure mapping | `from_ical`, `to_ical` |
| ical.rs | `a_document_without_alarm_leaves_the_reminders_as_the_server_has_them` | U | none | Pure mapping | `from_ical`, `merge`, `to_ical` |
| ical.rs | `a_value_this_crate_does_not_know_comes_from_the_server_copy` | U | none | Pure mapping | `from_ical`, `merge`, `to_ical` |

### tests/paths.rs

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| paths.rs | `writes_every_id_as_one_encoded_segment` | F | fake `exchange` | 29 coroutines driven to their first request; the encoding itself is `gcal_api_url` (U beside it) | by hand: each coroutine taking an id: asked path for two ids holding separators (question 2) |
| paths.rs | `refuses_an_id_that_names_no_segment` | F | fake `exchange` | The same 29 completing on first resume with `InvalidRequest` | by hand: each coroutine taking an id: `""`, `.`, `..`, tab, line breaks refused before any request |

### tests/send.rs

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| send.rs | `targets_the_versioned_api_base` | D | none | Restates a constant every live call goes through | delete |
| send.rs | `authorizes_every_request` | D | fake `exchange` | `request_is_asked_as_built` asserts the same headers | delete |
| send.rs | `parses_an_empty_body_into_no_response` | D | fake `exchange` | `empty_success_body_reads_as_an_empty_object` | delete |
| send.rs | `surfaces_the_error_envelope` | F | fake `exchange` | A non-2xx becomes `Api` in `gcal_send` | by hand: `gcal_send`: 403 with an envelope, status, message, not retryable |
| send.rs | `prefers_the_envelope_status_over_the_http_one` | U | fake `exchange` | Only the parse is asserted | `GcalApiError::parse`, `is_sync_token_expired` |
| send.rs | `falls_back_to_the_raw_error_body` | F | fake `exchange` | Retryable only because `gcal_send` stamps the method | by hand: `gcal_send`: 502 raw body on a GET |
| send.rs | `refuses_to_follow_a_redirect` | D | fake `exchange` | `redirect_returns_unexpected_redirect` | delete |
| send.rs | `refuses_a_token_a_method_or_a_content_type_holding_a_line_break` | D | fake `exchange` | `header_value_holding_a_control_character_is_refused` and `head_refused_by_the_host_is_an_invalid_request`; that no byte is written is io-http's serializer | delete |
| send.rs | `surfaces_a_broken_http_reply` | D | fake `exchange` | `host_failure_returns_send_error`; parsing the bytes is io-http's | delete |
| send.rs | `reports_an_unparsable_success_body` | F | fake `exchange` | Parse failure inside `gcal_send` | by hand: `gcal_send`: 200 `{not json` gives `ParseResponse` |
| send.rs | `flags_the_transient_statuses_as_retryable` | U | fake `exchange` | Already pure | `parse_api_error`, `GcalSendError::is_retryable` |
| send.rs | `a_5xx_is_worth_sending_again_only_to_a_safe_method` | F | fake `exchange` | The decision is pure, the method stamp is `gcal_send`'s | by hand: `gcal_send`: 503 on GET and DELETE, 429 on DELETE |
| send.rs | `flags_a_rate_limit_reason_as_retryable` | U | fake `exchange` | Only the parse and the decision are asserted | `GcalApiError::parse`, `is_rate_limited`, `Display` |
| send.rs | `tells_a_rate_limit_from_another_refusal` | U | none | Already pure | `GcalApiError::parse`, `is_rate_limited`, `is_not_found` |
| send.rs | `tells_a_deleted_resource_from_an_expired_sync_token` | U | fake `exchange` | Only the parse is asserted | `GcalApiError::parse`, `is_sync_token_expired` |
| send.rs | `carries_the_delay_of_the_retry_after_header` | F | fake `exchange` | The header is read in `gcal_send` | by hand: `gcal_send`: 429 with `Retry-After: 120` |
| send.rs | `carries_the_delay_of_the_envelope` | F | fake `exchange` | Header over envelope is decided in `gcal_send` | by hand: `gcal_send`: 429 with `retryDelay`, then with both |
| send.rs | `reads_no_delay_out_of_a_date_or_a_malformed_value` | U | fake `exchange` | The delay parser | `parse_delay` (private, src/v3/send.rs), `GcalApiError::parse` |
| send.rs | `reads_a_refusal_the_same_whatever_the_connection` | D | fake `exchange` | The coroutine never sees `Connection`: io-http tests/layer.rs `send_reopens_a_connection_the_server_refused_to_keep` | delete |
| send.rs | `parses_error_bodies` | U | fake `exchange` | Already pure | `parse_api_error` |
| send.rs | `refuses_a_parameter_the_query_cannot_carry` | U | none | Already pure | `From<HttpQuerySerializeError> for GcalSendError` |
| send.rs | `request_is_asked_as_built` | H | hand driver | Already driven by hand (`script`) | `gcal_send`: the asked request and its default profile |
| send.rs | `empty_success_body_reads_as_an_empty_object` | H | hand driver | Already driven by hand | `gcal_send`: 204 and empty 200 |
| send.rs | `redirect_returns_unexpected_redirect` | H | hand driver | Already driven by hand | `gcal_send`: 302, no decide asked, redacted URL |
| send.rs | `redirect_without_location_returns_api_error` | H | hand driver | Already driven by hand | `gcal_send`: 302 without `Location` |
| send.rs | `host_failure_returns_send_error` | H | hand driver | Already driven by hand | `gcal_send`: `HttpSendError` answered |
| send.rs | `header_value_holding_a_control_character_is_refused` | U | none | Already pure | `gcal_request`, `gcal_request_with` |
| send.rs | `head_refused_by_the_host_is_an_invalid_request` | H | hand driver | Already driven by hand | `gcal_send`: `InvalidRequest` answered by the host |

### tests/settings.rs

| File | Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|---|
| settings.rs | `lists_the_settings` | F | fake `exchange` | Pins every list query key | by hand: `gcal_setting_list`: all params, asked URL |
| settings.rs | `lists_the_settings_without_any_parameter` | D | fake `exchange` | Live `account` lists with default params | delete |
| settings.rs | `gets_a_setting` | F | fake `exchange` | The live get runs only when the account lists a setting (question 5) | integration: make the live get unconditional (gap 1), then delete; or by hand: `gcal_setting_get`, path, value parsed (question 5) |
| settings.rs | `watches_the_settings` | F | fake `exchange` | Watch is not live | by hand: `gcal_setting_watch`: path and channel body |


## Integration gaps (ruling 8)

All on the Google pimalaya.org Workspace account the live suite already uses (service account and delegated `google@pimalaya.org`).

1. Deletes and the setting get are not asserted: the calendar delete runs only in cleanup, the ACL delete ends with `report_leftover`, the setting get runs only when a setting is listed. Assert them (then `deletes_a_rule`, `deletes_a_calendar`, `gets_a_setting` go as D).
2. Error answers from Google: an event get on an id that does not exist (404, `is_not_found`), an update guarded by a stale etag (412, `is_precondition_failed`), an incremental list on a garbage sync token (410, `is_sync_token_expired`). The live suite only meets success today, short of the `cannotUnsubscribeFromOwnedCalendar` refusal.
3. `GcalRunAsync`: no command runs through the async runner at all; a short live step on an `app_async!` catalogue (colors get, calendar insert and delete) would cover the `run_traits!` glue of this crate (question 3). Blocked today: io-net-std serves no `ServeAsync`.
4. `GcalRun` commands no test runs end to end: `gcal_calendar_clear` (only on a primary calendar; the delegated user's primary is the test account's, clearing it is destructive, so left out unless the owner accepts a dedicated user), `gcal_calendar_transfer_ownership` (needs a second user of the domain), `gcal_channel_stop` and the four watches (need a public HTTPS webhook). Kept out, by hand only, unless ruled otherwise (question 3).
5. The paging of every listing: the live suite asks `maxResults` but never follows a `nextPageToken`; a listing of events with `maxResults=1` over the series it already creates would walk a page token.

## Questions for the owner

1. Q6 (family): the 16 H rows already drive their coroutine by hand through tests/scripted/mod.rs `script` and `refused`. Move them to src/ (the 161-line driver copied per test module, or kept once in the crate), or leave them in tests/ with the hand driver as their only helper? The 41 F rows rewritten by hand need the same driver, so this ruling also says where those land.
2. paths.rs tests 29 coroutines in one table. Keep one table test in one module (src/v3/rest.rs's tests), or one line per coroutine in each coroutine file's tests?
3. Commands no test would run end to end after the change: `gcal_calendar_clear`, `gcal_calendar_transfer_ownership`, `gcal_channel_stop` and the four watches through `GcalRun`, and every command through `GcalRunAsync`. Their coroutines keep by-hand tests and `run_traits!` is tested in io-free, but a swapped `&str` argument in the macro block (`transfer_ownership` takes two) would compile and go unseen. Accept, add the async live step (gap 3), or keep one by-hand test per such command on `GcalSession::run` over the `Net` vocabulary?
4. `async_commands_are_send` as a compile-time check of `GcalSession::run` over the coroutines, generic over `V: NetIo + Send`, with no catalogue: enough, or must it name `GcalRunAsync` itself (which needs a catalogue, hence a net module, a fake)? Or delete it.
5. Make the live suite assert the deletes and the setting get (gap 1, then three F rows become D), or keep them as by-hand tests?
6. The `exchange` tests assert HTTP/1.1 bytes written by io-http's serializer (`content-length: 0` on a bodiless POST, header casing, `host:`). Driven by hand they see the `HttpRequest` asked. Keep a `to_http_11_vec` assertion in io-gcal's unit tests, or leave the wire to io-http?
