---
cairn: spec
capability: testing
status: current
---

# Testing

Where the tests live and the hosts they run the coroutines on.

### Requirement: Public-API tests live in tests/
src/ SHALL keep only the unit tests of private items (the stash prefixes and chunk sizes, the lead time and instant helpers of the iCalendar bridge); every test going through the public API SHALL live in tests/, grouped by topic, each tests/*.rs one binary. A test needing a private item SHALL stay in src/, and the API SHALL NOT widen for a test.

#### Scenario: A test of a public coroutine
- GIVEN a test that runs `gcal_send` against canned replies
- WHEN it is written
- THEN it lives in tests/send.rs, on the scripted host, not in src/v3/send.rs

### Requirement: The scripted hosts
tests/scripted/mod.rs SHALL hold the hosts the offline suites share, with no network: `script` answers each request a coroutine asks over io-http's `Http` with the next canned reply, of the same kind, keeps the requests, and fails when a reply is left unasked; `exchange` and `layered` run a coroutine inside io-http's real layer over canned bytes and give the request as written on the wire; `refused` gives the output of a coroutine failing before it asks anything.

#### Scenario: A reply left unasked
- GIVEN a script of two replies
- WHEN the coroutine asks one request and completes
- THEN `script` panics, naming the reply never asked
