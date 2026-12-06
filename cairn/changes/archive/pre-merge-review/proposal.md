---
cairn: change
id: pre-merge-review
status: landed
created: 2026-12-06
---

# Pre-merge review fixes

## Why

The coherence review of 2026-12-06, run before `coroutine-v2` is squashed into master, named io-gcal several times. Its errors derived thiserror (GUIDELINES crate-008), and `GcalSendError::Send`, `SerializeRequest`, `ParseResponse` and `ParseUrl` printed the cause they also returned as `source()` (crate-009), so a walked chain said "Calendar HTTP request failed: HTTP send failed: ..." above "HTTP send failed: ...". `GcalApiError::is_retryable` called any 5xx worth sending again, a write included, when a write answered by a 5xx may have landed (owner ruling of 2026-12-06: a 5xx only for a safe method, a 429 for any). The trait docs did not say which requests the layer sends again, the spec alone did. The crate defined its own 60 s `GCAL_READ_TIMEOUT` beside io-http's `HTTP_READ_TIMEOUT`. The scripted host kept an unused `decide` under `#[allow(dead_code)]`. CONTRIBUTING.md named features that no longer exist and a `connect` that is gone, the CHANGELOG said "master" and opened items with noun phrases. The crate did not pin io-proxy, which pimalaya-stream's `net` needs from its branch.

## What

- Every error written by hand, thiserror removed; no `Display` prints the error it wraps, transparent variants forwarding as thiserror's `transparent` did.
- `GcalApiError::method`, filled by the exchange; `is_retryable` keys a 5xx on it. `GcalSendError::Api` boxes the error, as io-msgraph's does, the field making it too large otherwise.
- The resend paragraph in the docs of `GcalClient`, `GcalClientAsync` and `GcalClientStd`.
- `GCAL_READ_TIMEOUT` removed: the std client defaults to io-http's `HTTP_READ_TIMEOUT`, 60 s as before.
- The unused `decide` helper removed from src/script.rs.
- CONTRIBUTING.md feature matrix, suites and coverage notes rewritten; CHANGELOG items in the past tense, "master" replaced by 0.6.0.
- io-proxy pinned on `coroutine-v2`; the lock re-locked on the family's pushed heads.
- The minimum supported Rust version rises from 1.89 to 1.92, one MSRV for the whole family (owner ruling of 2026-12-06).

Capabilities: requests, client.
