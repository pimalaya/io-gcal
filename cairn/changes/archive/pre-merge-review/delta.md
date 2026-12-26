---
cairn: delta
change: pre-merge-review
---

## ADDED Requirements

### Requirement: An error message says its own level once
Every error SHALL be written by hand, with its own `Display` and `Error`, and no derive crate. A `Display` SHALL never print the error it wraps, which `source()` alone returns, so that a chain walked through `source()` says each level once; a variant holding only a cause opaque to the caller (the reason of `GcalSendError::InvalidRequest`) MAY print it. A transparent variant (`GcalSendError::Api`, both variants of `GcalClientError`) SHALL show its inner error's message and hand on its inner error's source.

#### Scenario: A connection that could not open
- GIVEN `GcalSendError::Send` holding io-http's `HttpSendError::Connect`
- WHEN its chain is walked through `source()`
- THEN it reads "Calendar HTTP request failed", then io-http's "HTTP send failed: cannot connect", then the network error, no message repeating another

## MODIFIED Requirements

### Requirement: The std client keeps one connection per origin
`GcalClientStd` (`std` feature) SHALL answer the requests of `Http` with io-http's `HttpClientStd`, its `HttpLayer` keeping one connection per origin over pimalaya-stream's `NetHost`, a read waiting `read_timeout`, 60 s by default (io-http's `HTTP_READ_TIMEOUT`), which bounds the connect, the TLS handshake and each write too. It SHALL offer `http/1.1` through ALPN unless `tls.rustls.alpn` names protocols, which then replace it. `GcalClientStd::new` SHALL take the header value as a `SecretString` and `GcalClientStdOptions`, and SHALL send nothing. Its `Debug` SHALL NOT show the credential. The crate SHALL pick no TLS provider. The layer resends a request of a safe method (GET) once on a new connection when a reused one fails before any byte of the response, io-http's family policy. A write lost that way (PUT, DELETE, POST, PATCH) SHALL fail with the network error that lost it, written once, which `GcalClientError::http_send_error` finds: its first attempt may have landed, so the caller reads the resource again before sending it again. Sent again after a landed first attempt, a guarded `events.update` or `events.delete` would fail with 412, the caller's own write having moved the etag; an unguarded DELETE (`calendars.delete`, `acl.delete`, `calendarList.delete`, `events.delete` without an etag) with 404 or 410, the resource already gone; and an unguarded update asking `sendUpdates` (`events.update`) or `sendNotifications` (`acl.update`) would be applied twice and might notify twice. The docs of `GcalClientStd`, `GcalClient` and `GcalClientAsync` SHALL say so.
### Requirement: A refusal keeps what the server said
A non-2xx answer SHALL come back as `GcalSendError::Api` carrying a boxed `GcalApiError`: the status (`error.code`, else the HTTP status), the message (else the raw body), the reasons of `error.errors[]` in order, the canonical `error.status`, the reasons of `error.details[]` the delay the server asks for (the `Retry-After` header in seconds, else the `retryDelay` of `error.details[]`, a date or a malformed value reading as none), and the method of the request, as sent; `GcalApiError::parse`, which reads a body alone, SHALL leave the method empty. It SHALL NOT carry whether the connection can be reused: connections are the host's. A part of the envelope in an unexpected shape SHALL NOT cost the rest.

### Requirement: A caller tells the refusals apart without reading the message
`is_rate_limited` SHALL be true for a 429, a `RESOURCE_EXHAUSTED` status, and a 403 whose reason is `rateLimitExceeded`, `userRateLimitExceeded`, `quotaExceeded` or `RATE_LIMIT_EXCEEDED`, and false for `dailyLimitExceeded`, which waiting does not lift. `is_retryable` SHALL be true for a rate limit whatever the method, Google having taken none of it, and for a 500, 502, 503 or 504 only when the method is safe (GET, HEAD, OPTIONS, TRACE): a write answered by a 5xx may have landed, and sent again could apply twice or read as a 404 or a 412; an empty method SHALL read as a write. `is_sync_token_expired` SHALL be true for every 410 but the one whose reason is `deleted`, which speaks of a resource that is gone and not of the token: `fullSyncRequired`, `updatedMinTooLongAgo`, a reason this crate does not know and no reason at all SHALL all read as an expired token, since a new baseline loses nothing and a missed expiry stalls the sync for good. `is_not_found` SHALL be true for a 404 and `is_precondition_failed` for a 412.

#### Scenario: A burst over the quota
- GIVEN a 403 whose `errors[0].reason` is `rateLimitExceeded`, with a `Retry-After: 120` header
- WHEN the exchange completes
- THEN the error is retryable and rate limited, and its delay is 120 seconds

#### Scenario: An event already deleted
- GIVEN a 410 whose reason is `deleted`
- WHEN the exchange completes
- THEN the error is not an expired sync token

#### Scenario: A 410 for a reason nobody listed
- GIVEN a 410 whose reason is `somethingNew`, or that gives none
- WHEN the exchange completes
- THEN the error is an expired sync token

#### Scenario: A deletion answered 503
- GIVEN `gcal_calendar_delete` answered 503
- WHEN the caller asks `is_retryable`
- THEN it is false, while a `calendars.get` answered 503 and a deletion answered 429 are worth sending again

## REMOVED Requirements
