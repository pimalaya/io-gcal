---
cairn: delta
change: two-level-tests
---

# Delta

## ADDED Requirements

None.

## MODIFIED Requirements

### testing
"Public-API tests live in tests/" becomes "Two levels": unit tests in src/ cover the public pure items too, the live suite is the integration level. "The scripted hosts" becomes "Coroutines driven by hand": tests/scripted/mod.rs keeps the hand driver only, `exchange` drives by hand.

### client
The scenarios drive the coroutines, and `GcalSession::run` over io-net's vocabulary, by hand; "Commands share one connection" points at io-http's layer test.

## REMOVED Requirements

None.
