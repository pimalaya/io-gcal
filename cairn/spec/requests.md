---
cairn: spec
capability: requests
status: current
---

# Requests

Every coroutine builds one authorized HTTP request with `gcal_request`, `gcal_request_json` or `gcal_request_with`, and asks it with `gcal_send`. This file holds what the crate guarantees about the path, the entity tag guard and the head of that request, about the error a refusal comes back as, and about the shape, the names, the redirects and the logs of the coroutines; the rest of the transport is not written down yet.

### Requirement: An id is one path segment
Every request path SHALL be built by `gcal_api_url` from its segments, each percent-encoded on its own, so that a calendar id, an event id, a rule id or a setting id holding `/`, `?`, `#`, `%` or a space names the resource it is the id of and no other. An id SHALL be passed as the API returns it, never encoded beforehand. A segment that is empty, `.` or `..`, or that holds a tab or a line break, SHALL be refused with `GcalSendError::InvalidRequest` before any request is asked: the URL would drop or rewrite it.

#### Scenario: An id holding a fragment mark
- GIVEN the calendar id `en.usa#holiday@group.v.calendar.google.com`
- WHEN its events are listed
- THEN the request line is `GET /calendar/v3/calendars/en.usa%23holiday@group.v.calendar.google.com/events`

#### Scenario: An id climbing a level
- GIVEN the event id `..`
- WHEN the event is deleted
- THEN no request is asked, and the error is `InvalidRequest`

### Requirement: An entity tag cannot end its header line
`gcal_request_with` and `gcal_request_json`, and the event coroutines built on them, SHALL refuse with `GcalSendError::InvalidRequest` an entity tag holding a control character, a CR or an LF among them, before any request is asked.

### Requirement: No value of the caller adds a line to the request
An `Authorization` value or a content type holding a control character (CR, LF, NUL, tab and DEL included) SHALL be refused with `GcalSendError::InvalidRequest` where the request is built, before any request is asked; the reason SHALL name the header and never its value. A method or a header name that is not an HTTP token, refused by the host's serializer (io-http's `Http11SendError::InvalidRequest`), SHALL fail with `GcalSendError::InvalidRequest` too, io-http's layer writing no byte of it; that refusal SHALL NOT come back as `GcalSendError::Send`.

#### Scenario: A token holding a line break
- GIVEN the `Authorization` value `Bearer abc`, a CR LF, then `X-Injected: 1`
- WHEN a coroutine is run with it
- THEN it completes with `InvalidRequest` naming `Authorization`, and asks nothing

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

### Requirement: Every method is an async fn asking HttpSend
Every coroutine SHALL be a plain `async fn` on io-free taking `Io<V>`, the `Authorization` header value as a `&SecretString`, then the method's own arguments, and SHALL bound its vocabulary by `Yields<HttpSend>` only, so that a host answers it with io-http's layer or with an HTTP stack of its own. Every call SHALL go through one exchange, `gcal_send`, asking one `HttpSend` with the default `NetProfile` and body bound; a coroutine failing before its request (an id refused, an etag refused, a required field missing, a body that does not serialize, a credential refused) SHALL ask nothing. No output SHALL carry `keep_alive`: connections are the host's.

#### Scenario: A platform HTTP stack
- GIVEN a host answering `HttpSend` with its own stack
- WHEN `gcal_event_list` runs on `primary`
- THEN the host receives one `GET /calendar/v3/calendars/primary/events`, with the default profile, and the coroutine completes with the events it answered, no network request asked

### Requirement: Names take a singular target
Coroutines SHALL be named `gcal_<target>_<verb>` with a singular target. A collection-level method SHALL name the target its items are got as: `gcal_event_list` (`events.list`), `gcal_event_instance_list` (`events.instances`), `gcal_acl_rule_list` (`acl.list`), `gcal_calendar_list_entry_list` (`calendarList.list`), `gcal_setting_list` (`settings.list`); a `watch` SHALL take the target of the listing it narrows (`gcal_event_watch`, `gcal_acl_rule_watch`, `gcal_calendar_list_entry_watch`, `gcal_setting_watch`). The list parameters SHALL be `GcalEventListParams`, `GcalEventInstanceListParams`, `GcalAclRuleListParams`, `GcalCalendarListEntryListParams` and `GcalSettingListParams`. `gcal_colors_get` keeps the plural of the one resource it gets. The resource types keep the names the reference gives them (`GcalEvents`, `GcalAcl`, `GcalCalendarList`, `GcalColors`).

### Requirement: A redirect is never followed
`gcal_send` SHALL complete with `GcalSendError::UnexpectedRedirect` carrying the URL a 301, 302, 303, 307 or 308 names, which is never followed and never handed to the host to decide. Any other 3xx, one without a usable location included, SHALL fail as its status, `Api`, none of them redirecting (io-http's `HttpRedirect`). The message and the `Debug` of `UnexpectedRedirect` SHALL print the URL through io-http's `HttpUrlLog`.

#### Scenario: A redirect carrying a token
- GIVEN a server answering 302 to `https://alice:hunter2@other.example.com/calendar/?token=s3cr3t`
- WHEN `gcal_send` reads it
- THEN it fails with `UnexpectedRedirect` holding that URL, asks the host no decision, and its message and its `Debug` show `https://[REDACTED]@other.example.com/calendar/?token=[REDACTED]`

### Requirement: The trace log redacts the URL
The exchange SHALL log the request URL through io-http's `HttpUrlLog`: its userinfo marked `[REDACTED]@`, each query value redacted behind its key, no fragment. The list, watch, `events.quickAdd`, `events.move` and `calendars.transferOwnership` coroutines SHALL trace their inputs at start, the sync and page tokens, `q`, the quick add `text`, the move `destination` and the `new_data_owner` included: the URL redaction does not cover them.

### Requirement: Request bodies are never logged
No coroutine SHALL log the event, the calendar, the ACL rule, the calendar list entry, the channel or the free/busy query it sends, at any level. The event, calendar, rule, entry or channel the server returns SHALL be traced with the parsed response at completion (`trace!("out: ...")`).

### Requirement: An error message says its own level once
Every error SHALL be written by hand, with its own `Display` and `Error`, and no derive crate. A `Display` SHALL never print the error it wraps, which `source()` alone returns, so that a chain walked through `source()` says each level once; a variant holding only a cause opaque to the caller (the reason of `GcalSendError::InvalidRequest`) MAY print it. A transparent variant (`GcalSendError::Api`, both variants of `GcalClientError`) SHALL show its inner error's message and hand on its inner error's source.

#### Scenario: A connection that could not open
- GIVEN `GcalSendError::Send` holding io-http's `HttpSendError::Connect`
- WHEN its chain is walked through `source()`
- THEN it reads "Calendar HTTP request failed", then io-http's "HTTP send failed: cannot connect", then the network error, no message repeating another

### Requirement: Query parameters are serialized by io-http
A parameter struct SHALL reach the URL through io-http's `rfc3986::query` (`http_query_append`), and a single parameter through `http_query_field_serialize`, which the `client` feature turns on with io-http's `serde` feature; the crate SHALL hold no query serializer of its own. Parameters the serializer refuses SHALL fail the call with `GcalSendError::InvalidRequest` before any request is asked, its reason holding the serializer's message, which nothing returns as a source; the request SHALL NOT go out without its query.

#### Scenario: A parameter of a shape the query cannot carry
- GIVEN parameters holding a tuple, which the serializer refuses
- WHEN a URL is built as the coroutines taking parameters build theirs
- THEN the call fails with `InvalidRequest`, "Invalid Calendar request: HTTP serialize query failed: parameters must be a flat struct of scalars and sequences", and has no source

#### Scenario: A listing with every kind of parameter
- GIVEN `gcal_event_list` with a text, two event types, an order and a flag
- WHEN the request is written
- THEN its query holds the parameters in the order of the struct, a repeated key per event type, each value percent-encoded
