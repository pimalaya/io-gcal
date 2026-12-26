---
cairn: log
change: two-level-tests
landed: 2026-12-14
---

# Two-level tests

io-gcal tests on the two levels of GUIDELINES tests-002 (owner rulings of 2026-12-14, io-free cairn/changes/family-two-level-tests). The canned net module (tests/scripted/net.rs, 98 lines), the `blocking` and `futures` catalogues and io-http's layer over canned bytes (`layered`, `split_requests`, the wire byte builders; 104 lines of tests/scripted/mod.rs) and the `Scripted` catalogue of tests/client.rs are gone. tests/scripted/mod.rs keeps the hand driver; its `exchange` now drives a coroutine by hand and gives the request it asks as io-http's serialiser writes it, so the by-hand rewrites of the F rows kept their assertions. No production code changed beyond the closing test modules and `run_traits!` named through a `use`.

- Unit tests in src/: 97 (16 before): the iCalendar bridge's 37 moved into src/v3/rest/events/ical/tests.rs beside its 16 (5 identical fixtures merged), 37 serde, `Debug` and error tests into the files of their items, the session's `Debug` into src/v3/client.rs.
- tests/ drives the coroutines by hand: acl 8, calendar_list 9, calendars 4, channels 1, client 3, events 22, freebusy 2, paths 2, send 16, settings 3.
- Deleted, with their covers listed in the change's tasks.md: the 47 D rows. tests/ical.rs and tests/colors.rs emptied and gone.
- The live suite (tests/google.rs) gained, not run locally: the ACL delete asserted, a calendar deleted as a step and read as not found, the `timezone` setting got unconditionally, a stale etag refused, an unknown event id not found, a garbage sync token refused.

Counts per binary, all features: before lib 16, acl 15, calendar_list 16, calendars 11, channels 6, client 20, colors 2, events 53, freebusy 4, google 9 ignored, ical 37, paths 2, send 28, settings 4 (223); after lib 97, acl 8, calendar_list 9, calendars 4, channels 1, client 3, events 22, freebusy 2, google 9 ignored, paths 2, send 16, settings 3 (176). Defaults: lib 0 then 44, events 52 then 22, google 6 ignored, no ical binary, the rest as with all features. Doc tests unchanged (1 run, 4 ignored).

Left for the owner: Q2, Q3, Q5 and the wire bytes question (see the change, left active).

Capabilities moved: testing (rewritten), client (scenarios re-pointed).
