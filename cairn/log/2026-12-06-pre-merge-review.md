---
cairn: log
change: pre-merge-review
landed: 2026-12-06
---

# Pre-merge review fixes

The coherence review of 2026-12-06 found io-gcal deriving its errors with thiserror and four `GcalSendError` variants printing the cause they also returned as `source()`. Every error is now written by hand (GUIDELINES crate-008) and says its own level only (crate-009); `GcalSendError::Api` and both `GcalClientError` variants stay transparent, as `GcalClientError::http_send_error` relies on.

`GcalApiError` now carries the method of the refused request, which `gcal_send` fills in (`GcalSendError::Api` boxing it from now on, to keep the error small), and `is_retryable` calls a 5xx worth sending again only for a safe method (owner ruling of 2026-12-06: a write answered by a 5xx may have landed); a rate limit stays worth it for any method. The docs of `GcalClient`, `GcalClientAsync` and `GcalClientStd` now say which requests the layer sends again, as the spec did. The crate's own `GCAL_READ_TIMEOUT` is gone for io-http's `HTTP_READ_TIMEOUT`, 60 s as before. The scripted host lost its unused `decide`. CONTRIBUTING.md names the features and the suites that exist, the CHANGELOG items open in the past tense and name 0.6.0 where they said "master". io-proxy is pinned on `coroutine-v2`, the lock re-locked on the family's pushed heads, and the MSRV rose to 1.92, the family's single one.

Capabilities moved: requests ("An error message says its own level once" added; a refusal carries its method; `is_retryable` keys a 5xx on it), client (the std client's read timeout is io-http's constant; the trait docs say what is resent).

Verified by tests: `no_error_message_repeats_its_source`, seen failing on the code before; `a_5xx_is_worth_sending_again_only_to_a_safe_method`, new (its DELETE case reads true under the old `is_retryable`, which knew no method); `flags_the_transient_statuses_as_retryable` names its method (GET), the rule now asking one; every other test passes unchanged, none renamed or removed.
