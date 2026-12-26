---
cairn: spec
capability: testing
status: current
---

# Testing

Where the tests live and what they run against (GUIDELINES tests-002).

### Requirement: Two levels
Unit tests SHALL live in src/, in the `#[cfg(test)] mod tests` closing the file of the items they test or its sibling tests.rs (the iCalendar bridge: src/v3/rest/events/ical/tests.rs; the io-pim binding: src/pim/tests.rs), and SHALL need no network: the pure items (the serde of the resources and of the unknown enum values, the `Debug` redactions, the error envelope, the retry advice and the request builders, the iCalendar projection, stash and series) are called directly, sharing one `assert_keeps_unknown` in src/v3/rest/mod.rs, and the capabilities of the binding are driven by hand over io-net's vocabulary. Integration tests SHALL run production code only, through the public API, against the Google test account: the live suite (tests/google.rs, ignored by default, run by CI on the pimalaya.org Workspace) runs the commands on an `app!` catalogue over io-net-std's net module, io-env-std's env module and io-time-std's time module, minting its token through io-oauth's `Oauth20Run`; with the `pim` feature it also runs the capabilities of the io-pim binding through an endpoint, io-process-std beside. No test SHALL stand a module in for the network inside a catalogue, nor put a peer on a socket.

### Requirement: Coroutines driven by hand
A test of the public API that drives a coroutine by hand SHALL live in tests/, sharing the one hand driver of tests/scripted/mod.rs: `script` answers each request a coroutine asks over io-http's `Http` with the next canned reply, of the same kind, keeps the requests, and fails when a reply is left unasked; `exchange` answers its one request with a canned response and gives that request as io-http's serialiser writes it; `refused` gives the output of a coroutine failing before it asks anything. `GcalSession::run` is driven by hand over io-net's vocabulary in tests/client.rs, up to its first read.

#### Scenario: A reply left unasked
- GIVEN a script of two replies
- WHEN the coroutine asks one request and completes
- THEN `script` panics, naming the reply never asked
