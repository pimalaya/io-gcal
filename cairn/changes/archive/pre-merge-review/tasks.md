---
cairn: tasks
change: pre-merge-review
---

# Tasks

- [x] Errors written by hand in src/v3/send.rs (`GcalSendError`, `GcalApiError`) and src/v3/client.rs (`GcalClientError`); thiserror removed from Cargo.toml
- [x] Test `no_error_message_repeats_its_source` (src/v3/client.rs), seen failing on the code before ("Calendar HTTP request failed: HTTP send failed: cannot connect" repeats "HTTP send failed: cannot connect")
- [x] `GcalApiError::method` filled by `gcal_send`, `GcalSendError::Api` boxed (clippy's `result_large_err` once the field was added); `is_retryable` true on a 5xx for a safe method only; test `a_5xx_is_worth_sending_again_only_to_a_safe_method` (tests/send.rs), `flags_the_transient_statuses_as_retryable` updated to name its method (GET)
- [x] Resend paragraph in the docs of `GcalClient`, `GcalClientAsync` and `GcalClientStd`
- [x] `GCAL_READ_TIMEOUT` removed, `GcalClientStdOptions::default` on io-http's `HTTP_READ_TIMEOUT`
- [x] `decide` and its `#[allow(dead_code)]` removed from src/script.rs
- [x] CONTRIBUTING.md feature matrix, suites table and coverage note
- [x] io-proxy pinned on `coroutine-v2` (deny.toml allows the pimalaya org already); Cargo.lock re-locked (io-free 45a7cce, io-http 8e83850, io-oauth 12395f0, io-proxy c30ace1, pimalaya-stream f204308)
- [x] `rust-version` raised to 1.92 in Cargo.toml (no other file names the MSRV)
- [x] CHANGELOG `[Unreleased]`: entries for the errors, `is_retryable` and the MSRV; every item opening with a past-tense summary; no "master"
- [x] Spec folded, log written, change archived
