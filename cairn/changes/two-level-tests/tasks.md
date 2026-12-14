---
cairn: tasks
change: two-level-tests
---

# Tasks

Carried out on 2026-12-14 (log cairn/log/2026-12-14-two-level-tests.md). Ruling 10 settled Q6 (question 1): the H rows and the by-hand F rows stay in tests/ on the one hand driver.

- [ ] Owner rulings still open: Q2 (paths.rs kept as one table test in tests/), Q3 (commands no test runs end to end: the fake-catalogue rows naming it are deleted, nothing added in their place), Q5 (the three F rows kept by hand while the live suite now asserts the deletes and the setting get), Q6 local (wire bytes: `exchange` keeps giving the `to_http_11_vec` bytes). Q4 needed no ruling: the check compiles over any runner implementing `GcalRunAsync`, no module named.
- [x] delta.md written.
- [x] Baseline: 207 tests in 13 binaries of tests/, 16 in src/ under `ical` (0 with the defaults).
- [x] D (47): deleted, each cover checked in the working trees on 2026-12-14 (table below).
- [x] U (90): 79 moved into src/ (the 37 of tests/ical.rs with the 16 already there into src/v3/rest/events/ical/tests.rs, their 5 identical fixtures merged; the serde and `Debug` tests into src/v3/rest/{acl,calendar_list,calendars,channels,colors,events,freebusy}.rs with one `assert_keeps_unknown` in src/v3/rest/mod.rs; 5 error tests and `no_error_message_repeats_its_source` into src/v3/send.rs; `session_debug_hides_its_credential` into src/v3/client.rs). Kept on the hand driver in tests/ since they read a response or a request through a coroutine: calendar_list.rs `reports_the_entries_an_incremental_listing_deleted`, `lists_the_calendars_past_an_access_role_it_does_not_know`; events.rs `reports_a_stale_entity_tag`, `lists_a_page_holding_values_it_does_not_know`; freebusy.rs `sends_the_expansion_caps`; send.rs `prefers_the_envelope_status_over_the_http_one`, `flags_a_rate_limit_reason_as_retryable`, `tells_a_deleted_resource_from_an_expired_sync_token`, `reads_no_delay_out_of_a_date_or_a_malformed_value` (the delay is read in `gcal_send`).
- [x] H (16): kept in tests/ on the hand driver.
- [x] F (41): kept in tests/ on the hand driver's `exchange`, which now drives the coroutine by hand; assertions unchanged. `a_command_connects_with_the_session_profile` drives `GcalSession::run` over io-net's `Net`.
- [ ] F (3, Q5): kept by hand pending the ruling; the live suite asserts the deletes and the setting get meanwhile.
- [x] F `async_commands_are_send`: a generic compile-time check over any `GcalRunAsync` runner.
- [x] Live suite (I): gap 1 (the ACL delete asserted and the rule gone from the listing, the second calendar deleted as a step and read as not found, the `timezone` setting got unconditionally), gap 2 (an update on a stale etag refused as a precondition failed, a get of an unknown event id not found, a garbage sync token refused with 400 or 410 and not retryable). Written, not run locally. Left: gap 3 (no async net host), gap 4 (Q3), gap 5 (paging).
- [x] tests/scripted/net.rs, the fake part of tests/scripted/mod.rs, tests/ical.rs and tests/colors.rs gone with their `[[test]]` entries.
- [x] AGENTS.md section 4, CONTRIBUTING.md, the test headers; `app!` and `run_traits!` named through a `use` (src docs, README, the live suite, the example).
- [x] Gate: fmt, clippy (all features, defaults, none), tests (all features, defaults), deny, cairn/verify.sh.
- [ ] Folded into spec/testing.md and spec/client.md, logged; archive once the open rulings are given.

## D covers

| Row | Cover |
|---|---|
| acl.rs `escapes_the_calendar_id_of_a_listing` | io-gcal tests/paths.rs `writes_every_id_as_one_encoded_segment` |
| acl.rs `gets_a_rule`, `inserts_a_rule` | io-gcal tests/google.rs `calendar` (sharing step); tests/acl.rs `patches_a_rule` for the body |
| calendar_list.rs `lists_the_calendar_list_without_any_parameter` | io-gcal tests/google.rs `account` |
| calendar_list.rs `gets_an_entry` | io-gcal tests/google.rs `calendar` |
| calendar_list.rs `inserts_an_entry`, `deletes_an_entry` | io-gcal tests/google.rs `subscription` |
| calendars.rs `gets_a_calendar`, `inserts_a_calendar`, `updates_a_calendar`, `patches_a_calendar` | io-gcal tests/google.rs `calendar` |
| colors.rs `gets_the_palettes` | io-gcal tests/google.rs `account` |
| events.rs `lists_the_events_without_any_parameter` | io-gcal tests/google.rs `subscription` |
| events.rs `lists_the_events_incrementally`, `gets_an_event`, `inserts_an_event_without_any_parameter`, `accepts_a_series_anchored_in_a_time_zone`, `patches_an_event`, `deletes_an_event` | io-gcal tests/google.rs `calendar` |
| events.rs `reports_an_expired_sync_token` | io-gcal tests/send.rs `tells_a_deleted_resource_from_an_expired_sync_token` |
| events.rs `writes_a_series_with_its_instances` | io-gcal tests/google.rs `ical_series_with_its_instances`; src/v3/rest/events/ical/tests.rs `a_merge_keeps_the_instance_the_server_names` |
| events.rs `quick_adds_an_event` | io-gcal tests/events.rs `writes_the_whole_query_of_a_listing_and_of_a_quick_add`; tests/google.rs `calendar` |
| events.rs `spells_out_the_send_updates_values` | io-gcal tests/events.rs `inserts_an_event`, `updates_an_event`, `deletes_an_event_notifying_nobody` |
| freebusy.rs `queries_the_busy_periods` | io-gcal tests/google.rs `calendar` |
| send.rs `targets_the_versioned_api_base` | every live call (tests/google.rs `account`) |
| send.rs `authorizes_every_request` | io-gcal tests/send.rs `request_is_asked_as_built` |
| send.rs `parses_an_empty_body_into_no_response` | io-gcal tests/send.rs `empty_success_body_reads_as_an_empty_object` |
| send.rs `refuses_to_follow_a_redirect` | io-gcal tests/send.rs `redirect_returns_unexpected_redirect`; io-http tests/layer.rs `redirect_comes_back_as_its_response` |
| send.rs `refuses_a_token_a_method_or_a_content_type_holding_a_line_break` | io-gcal src/v3/send.rs `header_value_holding_a_control_character_is_refused`, tests/send.rs `head_refused_by_the_host_is_an_invalid_request`; io-http src/rfc9110/request.rs `validate_refuses_a_method_not_token` |
| send.rs `surfaces_a_broken_http_reply` | io-gcal tests/send.rs `host_failure_returns_send_error`; io-http tests/coroutine.rs `parse_error_propagates_as_send_failure` |
| send.rs `reads_a_refusal_the_same_whatever_the_connection` | io-http src/layer.rs `keep_keeps_one_connection_per_origin_while_the_server_allows_it` |
| settings.rs `lists_the_settings_without_any_parameter` | io-gcal tests/google.rs `account` |
| client.rs `walks_the_calendar_list`, `walks_a_calendar_lifecycle`, `walks_an_event_lifecycle`, `reads_the_account_wide_resources`, `manages_the_sharing_of_a_calendar`, `writes_the_calendar_list`, `writes_the_sharing_of_a_calendar`, `covers_the_remaining_verbs` | io-gcal tests/google.rs `account`, `calendar`, `subscription`; the coroutines' own rows in tests/ (clear, transfer ownership, the watches and the channel stop by hand only, Q3) |
| client.rs `opens_and_closes_a_notification_channel` | io-gcal tests/events.rs `watches_the_events_of_a_calendar`, tests/channels.rs `stops_a_channel`; io-random-std tests/random.rs `a_library_command_runs_on_a_blocking_catalogue` for the `run_traits!` glue |
| client.rs `surfaces_an_api_error` | io-gcal tests/send.rs `surfaces_the_error_envelope`, tests/google.rs `subscription` |
| client.rs `surfaces_a_stream_failure` | io-gcal tests/client.rs `http_send_error_tells_the_network_from_a_refusal`; io-http src/coroutine.rs `is_refused_tells_a_refusal_from_a_failure` |
| client.rs `commands_lent_one_session_share_its_connection` | io-http src/layer.rs `keep_keeps_one_connection_per_origin_while_the_server_allows_it`, tests/layer.rs `reuse_probe_asks_a_zero_timeout`; io-gcal tests/send.rs `request_is_asked_as_built` |
| client.rs `a_refused_argument_opens_nothing` | io-gcal tests/paths.rs `refuses_an_id_that_names_no_segment`; io-http tests/layer.rs `invalid_request_opens_no_connection` |
| client.rs `a_raw_request_runs_through_the_session` | io-gcal tests/send.rs `request_is_asked_as_built`, tests/google.rs `account` |
| client.rs `a_command_runs_on_an_async_catalogue` | io-random-std tests/random.rs `a_library_command_runs_on_an_async_catalogue`; io-free tests/app_async.rs `an_async_catalogue_runs_a_fronted_connect` |
- [x] CI run 49383717843, job google-tests: `calendar` and `delegated_calendar` panicked at tests/google.rs:844 ("a deleted calendar should not be found"): about 165 ms after a successful `calendars.delete` Google still answers a get with the whole calendar, and a second delete with 400 `badRequest` (the cleanup's warning). `calendar_delete` now asserts the second delete refused with 400 and not retryable, and the step's cleanup skips a calendar the step deleted. The rest of `calendar_flow` after that step (ACL delete and listing, free/busy) did not run in that CI run, so its new assertions are still unproven live.
