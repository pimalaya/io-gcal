---
cairn: delta
change: coroutine-v2
---

# Delta

Every requirement of cairn/spec/requests.md naming a coroutine struct or `GcalSend` names its function after this change (`GcalEventsList` gives `gcal_event_list`, `GcalSend` gives `gcal_send` and its builders), "the coroutine is not built" and "before anything is written" read "before any request is asked", their behaviour unchanged unless a block below says otherwise. The preamble of requests.md reads "Every coroutine builds one authorized HTTP request with `gcal_request`, `gcal_request_json` or `gcal_request_with`, and asks it with `gcal_send`". cairn/spec/sync.md names `GcalEventListParams::show_deleted` in place of `GcalEventsListParams::show_deleted`, its text otherwise unchanged. cairn/spec/events-ical.md does not change. The requirements tagged (client) open a new capability file, cairn/spec/client.md.

## ADDED Requirements

### Requirement: Every method is an async fn asking HttpSend (requests)
Every coroutine SHALL be a plain `async fn` on io-free taking `Io<V>`, the `Authorization` header value as a `&SecretString`, then the arguments of master's `new`, and SHALL bound its vocabulary by `Yields<HttpSend>` only, so that a host answers it with io-http's layer or with an HTTP stack of its own. Every call SHALL go through one exchange, `gcal_send`, asking one `HttpSend` with the default `NetProfile` and body bound; a coroutine failing before its request (an id refused, an etag refused, a required field missing, a body that does not serialize, a credential refused) SHALL ask nothing. No output SHALL carry `keep_alive`: connections are the host's.

#### Scenario: A platform HTTP stack
- GIVEN a host answering `HttpSend` with its own stack
- WHEN `gcal_event_list` runs on `primary`
- THEN the host receives one `GET /calendar/v3/calendars/primary/events`, with the default profile, and the coroutine completes with the events it answered, no network request asked

### Requirement: Names take a singular target (requests)
Coroutines SHALL be named `gcal_<target>_<verb>` with a singular target. A collection-level method SHALL name the target its items are got as: `gcal_event_list` (`events.list`), `gcal_event_instance_list` (`events.instances`), `gcal_acl_rule_list` (`acl.list`), `gcal_calendar_list_entry_list` (`calendarList.list`), `gcal_setting_list` (`settings.list`); a `watch` SHALL take the target of the listing it narrows (`gcal_event_watch`, `gcal_acl_rule_watch`, `gcal_calendar_list_entry_watch`, `gcal_setting_watch`). The list parameters SHALL be `GcalEventListParams`, `GcalEventInstanceListParams`, `GcalAclRuleListParams`, `GcalCalendarListEntryListParams` and `GcalSettingListParams`. `gcal_colors_get` keeps the plural of the one resource it gets. The resource types keep the names the reference gives them (`GcalEvents`, `GcalAcl`, `GcalCalendarList`, `GcalColors`).

### Requirement: A redirect is never followed (requests)
`gcal_send` SHALL complete with `GcalSendError::UnexpectedRedirect` carrying the URL a 301, 302, 303, 307 or 308 names, which is never followed and never handed to the host to decide. Any other 3xx, one without a usable location included, SHALL fail as its status, `Api`, none of them redirecting (io-http's `HttpRedirect`); master failed any 3xx carrying a location with `UnexpectedRedirect`, which carried no URL. The message and the `Debug` of the error SHALL print the URL through io-http's `HttpUrlLog`.

#### Scenario: A redirect carrying a token
- GIVEN a server answering 302 to `https://alice:hunter2@other.example.com/calendar/?token=s3cr3t`
- WHEN `gcal_send` reads it
- THEN it fails with `UnexpectedRedirect` holding that URL, asks the host no decision, and its message and its `Debug` show `https://[REDACTED]@other.example.com/calendar/?token=[REDACTED]`

### Requirement: The trace log redacts the URL (requests)
The exchange SHALL log the request URL through io-http's `HttpUrlLog`: its userinfo marked `[REDACTED]@`, each query value redacted behind its key, no fragment. Master logged the whole URL, its query values included. The list, watch, `events.quickAdd`, `events.move` and `calendars.transferOwnership` coroutines SHALL still trace their inputs at start, as master did: the sync and page tokens, `q`, the quick add `text`, the move `destination` and the `new_data_owner`. The URL redaction does not cover them.

### Requirement: Request bodies are never logged (requests)
No coroutine SHALL log the event, the calendar, the ACL rule, the calendar list entry, the channel or the free/busy query it sends, at any level. Master traced each of them. The parsed response, the event, calendar, rule, entry or channel the server returns, SHALL still be traced at completion (`trace!("out: ...")`), as master did.

### Requirement: The client trait pair runs coroutines over Http (client)
`GcalClient` and `GcalClientAsync`, `GcalClientError` and `IO` SHALL build under the `client` feature with no std, pulling neither pimalaya-stream nor `rand`. Each trait SHALL require `run`, running a coroutine over io-http's `Http` vocabulary, and `http_auth` (the whole `Authorization` header value, a `SecretString`), and SHALL give every method as a default over them, from one list expanded twice, named Target_Verb with a singular target (`event_list`, `event_instance_list`, `acl_rule_list`, `calendar_list_entry_list`, `setting_list`, their watches alike), plus `raw`, which sends a request the caller built through `gcal_send`; the async twin's futures SHALL be `Send`. `GcalClientError::http_send_error` SHALL give the `HttpSendError` an exchange failed with, walking the source chain with io-http's `http_send_error`, `None` for a failure of the Calendar API's own and for a request refused before any byte of it was sent.

#### Scenario: A connection lost under a method
- GIVEN a client whose host fails the request with `Net(Eof)`
- WHEN `event_delete` runs
- THEN it fails with `Send(Send(Net(Eof)))` and `http_send_error` gives `Net(Eof)`

### Requirement: A host never follows a redirect (client)
A host answering the requests of `Http` SHALL hand a 3xx response back unchanged and SHALL NOT follow it itself: every request carries the `Authorization` of `http_auth`, which following would send to an origin the coroutine never chose. A coroutine for which a redirect belongs to the protocol asks io-http's `HttpRedirectDecide` first; no Calendar coroutine does. The docs of `GcalClient` and `GcalClientAsync` SHALL say so, with the profile the host stamps (`HttpYield::set_profile`) and the read deadline `run` owes the coroutines, which read with none of their own.

### Requirement: The std client keeps one connection per origin (client)
`GcalClientStd` (`std` feature) SHALL answer the requests of `Http` with io-http's `HttpClientStd`, its `HttpLayer` keeping one connection per origin over pimalaya-stream's `NetHost`, a read waiting `read_timeout`, 60 s by default (`GCAL_READ_TIMEOUT`; master's `connect` set 30 s), which bounds the connect, the TLS handshake and each write too. It SHALL offer `http/1.1` through ALPN unless `tls.rustls.alpn` names protocols, which then replace it. `GcalClientStd::new` SHALL take the header value as a `SecretString` and `GcalClientStdOptions`, and SHALL send nothing. Its `Debug` SHALL NOT show the credential. The crate SHALL pick no TLS provider. The layer resends an idempotent request (GET, PUT, DELETE) once on a new connection when a reused one fails before any byte of the response, io-http's family policy; master never resent. A write whose first attempt landed then answers its resend misleadingly: a guarded `events.update` or `events.delete` fails with 412, the caller's own write having moved the etag; an unguarded DELETE (`calendars.delete`, `acl.delete`, `calendarList.delete`, `events.delete` without an etag) fails with 404 or 410, the resource already gone; an unguarded update asking `sendUpdates` (`events.update`) or `sendNotifications` (`acl.update`) is applied twice and may notify twice. A caller seeing a 412, a 404 or a 410 after a lost connection reads the resource again before deciding it lost a race.

## MODIFIED Requirements

### Requirement: An entity tag cannot end its header line
`gcal_request_with` and `gcal_request_json`, and the event coroutines built on them, SHALL refuse with `GcalSendError::InvalidRequest` an entity tag holding a control character, a CR or an LF among them, before any request is asked.

### Requirement: No value of the caller adds a line to the request
An `Authorization` value or a content type holding a control character (CR, LF, NUL, tab and DEL included) SHALL be refused with `GcalSendError::InvalidRequest` where the request is built, before any request is asked; the reason SHALL name the header and never its value. A method or a header name that is not an HTTP token, refused by the host's serializer (io-http's `Http11SendError::InvalidRequest`), SHALL fail with `GcalSendError::InvalidRequest` too, io-http's layer writing no byte of it; that refusal SHALL NOT come back as `GcalSendError::Send`. Master refused CR, LF and NUL only, all three at the first resume through `Http11Send`.

#### Scenario: A token holding a line break
- GIVEN the `Authorization` value `Bearer abc`, a CR LF, then `X-Injected: 1`
- WHEN a coroutine is run with it
- THEN it completes with `InvalidRequest` naming `Authorization`, and asks nothing

### Requirement: A refusal keeps what the server said
A non-2xx answer SHALL come back as `GcalSendError::Api` carrying a `GcalApiError`: the status (`error.code`, else the HTTP status), the message (else the raw body), the reasons of `error.errors[]` in order, the canonical `error.status`, the reasons of `error.details[]` and the delay the server asks for (the `Retry-After` header in seconds, else the `retryDelay` of `error.details[]`, a date or a malformed value reading as none). It SHALL NOT carry whether the connection can be reused: connections are the host's (master's `keep_alive` field goes). A part of the envelope in an unexpected shape SHALL NOT cost the rest.

### Requirement: A value outside an enum is kept
Every enum read from the server SHALL carry an `Unknown(String)` variant, which a value the reference does not list reads as, spelled as the API sent it, and which is written back as that same string. One such value SHALL NOT fail the response that holds it. The enums are the status, transparency, visibility and type of an event, the response status and asynchronous operation of an attendee, the method of a reminder, the birthday type, the auto decline mode, the chat status, the working location type, the status code of a conference request, the entry point type, the conference solution type, the scope type and the access role of an ACL rule, the calendar notification type and the channel type. The enums only ever sent, `GcalSendUpdates` and `GcalEventOrderBy` (master's `GcalEventsOrderBy`), stay closed.

#### Scenario: A page holding a new event type
- GIVEN a page of events, one of which says `"eventType": "somethingNew"`
- WHEN the page is listed, then that event written back by a full update
- THEN every event of the page is returned, and the body of the update says `"eventType": "somethingNew"`

## REMOVED Requirements

None.
