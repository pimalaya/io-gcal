#![no_std]
#![deny(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

//! # io-gcal
//!
//! I/O-free coroutines for the [Google Calendar REST API] on
//! [io-free](io_free): every method is a plain `async fn` asking
//! [io-http]'s `HttpSend` of its host instead of performing I/O itself
//! (the request and the network profile it connects with go up, an owned
//! response comes back). Who answers it is the application's choice:
//! io-http's layer over io-free's network requests, one connection per
//! origin, or an HTTP stack of its own. The `std` feature ships a
//! ready-made blocking client for callers who just want a working one.
//!
//! [Google Calendar REST API]: https://developers.google.com/workspace/calendar/api/v3/reference
//! [io-http]: https://docs.rs/io-http
//!
//! io-gcal is the calendar sibling of [io-gmail] (mail), [io-gpeople]
//! (contacts) and [io-gtasks] (tasks): same shape, same vendor, another
//! Google API. The crate name carries the vendor because "calendar"
//! alone says nothing about who serves it, the way "msgraph" carries it
//! for Microsoft.
//!
//! [io-gmail]: https://docs.rs/io-gmail
//! [io-gpeople]: https://docs.rs/io-gpeople
//! [io-gtasks]: https://docs.rs/io-gtasks
//!
//! ## Layers and features
//!
//! 1. **I/O-free coroutines** (`client` feature, on by default,
//!    `no_std`): the whole Calendar REST logic, bound by
//!    `Yields<HttpSend>` only. Without it the crate keeps the `no_std`
//!    resource types and the `ical` bridge.
//! 2. **Client surfaces** ([`v3::client`], `client` feature): the
//!    [`GcalClient`](v3::client::GcalClient) and
//!    [`GcalClientAsync`](v3::client::GcalClientAsync) trait pair,
//!    every method a default over `run`, with no std; and, under the
//!    `std` feature (implying `connect`, which implies `client`),
//!    [`GcalClientStd`](v3::client::std::GcalClientStd), io-http's blocking
//!    client over pimalaya-stream's `NetHost`. The crate picks no TLS
//!    provider: the application enables one on pimalaya-stream. Its
//!    options, [`GcalClientOptions`](v3::client::connect::GcalClientOptions),
//!    need no runtime: the `connect` feature gives them alone.
//!
//! The `ical` feature adds the iCalendar projection of an event onto a
//! VEVENT and back, in [`v3::rest::events::ical`].
//!
//! ## Everything lives under v3
//!
//! The Calendar REST API is versioned (`/calendar/v3/`), so the crate
//! is too: everything lives under [`v3`]. The day Calendar ships a v4,
//! a sibling module slots in without breaking `v3` consumers.
//!
//! ## The exchange
//!
//! A Calendar call is a single HTTP request/response, so every REST
//! coroutine is a thin wrapper around one shared exchange,
//! [`v3::send::gcal_send`]: it sends the authorized request built by
//! [`v3::send::gcal_request`], [`v3::send::gcal_request_json`] or
//! [`v3::send::gcal_request_with`] (the `Authorization` header value,
//! JSON in and out, an optional entity tag guard) and parses either the
//! 2xx body or Calendar's error envelope into
//! [`v3::send::GcalSendError`], whose [`v3::send::GcalApiError`] keeps
//! the reasons and the delay the server asked for, since the core cannot
//! wait by itself. Redirects are never followed: a 3xx fails with
//! [`v3::send::GcalSendError::UnexpectedRedirect`]. Connections are the
//! host's: no output carries a keep-alive flag, and a host reuses its
//! connection across the many small requests a sync makes. Empty 2xx
//! bodies (delete, clear, transfer ownership, channel stop) deserialize
//! into the [`v3::send::GcalNoResponse`] unit marker.
//!
//! Every request carries the default `NetProfile` and body bound: a host
//! serving several backends sets the profile of the backend whose
//! coroutine it runs.
//!
//! ## Naming
//!
//! Public items follow `<Domain><Target><Verb><Ext>`: the domain is
//! `Gcal`, the target-verb pair mirrors the REST method
//! ([`v3::rest::events::get::gcal_event_get`] for `events.get`,
//! [`v3::rest::calendars::transfer_ownership::gcal_calendar_transfer_ownership`]
//! for `calendars.transferOwnership`) and the extension distinguishes
//! companions (`Params`, `Error`).
//!
//! The target is singular, a collection-level method included, and it
//! names what one item of the collection is got as:
//! [`v3::rest::events::list::gcal_event_list`] lists the events of a
//! calendar, [`v3::rest::acl::list::gcal_acl_rule_list`] the rules of
//! its access control list,
//! [`v3::rest::calendar_list::list::gcal_calendar_list_entry_list`] the
//! entries of a user's calendar list, and
//! [`v3::rest::events::instances::gcal_event_instance_list`] the
//! instances of a recurring event (`events.instances`). A `watch`
//! method takes the target of the listing it narrows
//! ([`v3::rest::events::watch::gcal_event_watch`]). Pure data resources
//! omit the verb and keep the name the reference gives them,
//! collections included: [`v3::rest::events::GcalEvent`] and
//! [`v3::rest::events::GcalEvents`], [`v3::rest::acl::GcalAclRule`] and
//! [`v3::rest::acl::GcalAcl`], [`v3::rest::colors::GcalColors`], whose
//! single getter is [`v3::rest::colors::get::gcal_colors_get`].
//!
//! ## Module layout
//!
//! [`v3::rest`] mirrors the Calendar REST reference one-to-one: each
//! resource is a directory and each method a file named after the API
//! method in snake_case (`quickAdd` becomes quick_add.rs). A reader who
//! knows the reference knows where to look.
//!
//! Request bodies take the whole resource by reference (`&GcalEvent`,
//! `&GcalCalendar`), so a `Default` resource with a few fields set
//! serializes cleanly. Enum-valued wire strings are typed enums, each
//! with an `Unknown` variant keeping a value the reference does not
//! list yet, so that it reads and is written back as it came; the
//! labels the reference leaves open, such as the features of a
//! conference entry point, stay strings. List methods take borrowed
//! `*Params` structs flattened into query pairs by io-http's
//! `http_query_append`, which emits the repeated-key sequences Calendar
//! expects, a refused one failing the call; the methods carrying one or
//! two scalar parameters take them positionally instead.
//!
//! ## Watching and incremental sync
//!
//! Calendar has both a push channel and sync tokens, and the two work
//! together. A `watch` method ([`v3::rest::events::watch`],
//! [`v3::rest::acl::watch`], [`v3::rest::calendar_list::watch`],
//! [`v3::rest::settings::watch`]) opens a
//! [`v3::rest::channels::GcalChannel`] delivering a content-free
//! notification to a webhook whenever the watched collection changes,
//! and [`v3::rest::channels::stop`] closes it. The notification says
//! only that something moved: the receiver answers it by replaying the
//! listing with the sync token of its last page, which returns just
//! what changed (deletions come back with a cancelled status or a
//! deleted flag). An expired token surfaces as HTTP 410, which
//! [`v3::send::GcalSendError::is_sync_token_expired`] recognises and
//! callers recover from by re-baselining a full listing.
//!
//! Unlike io-gmail, io-gcal ships no composite watcher coroutine: with
//! a real push channel there is no timer to own, so the loop belongs to
//! the caller that receives the webhook.
//!
//! ## Authentication
//!
//! io-gcal does no OAuth itself: the API only accepts OAuth 2.0 bearer
//! tokens, so the credential is the `Authorization` header value
//! `Bearer <token>`, held as a `SecretString`, and minting or refreshing
//! the token is the caller's responsibility.
//!
//! ## Intentional omissions
//!
//! The deprecated query parameters are left out: `alwaysIncludeEmail`,
//! which the reference documents as ignored, and the `sendNotifications`
//! of the events methods, superseded by `sendUpdates`. The
//! `sendNotifications` of the ACL methods is not deprecated and is
//! covered. Deprecated *fields* are kept, since the API still returns
//! them.
//!
//! ## Logging
//!
//! Coroutines pair a `debug!` lifecycle line with one `trace!` per input
//! variable when they start, request bodies apart (the event, calendar,
//! rule, entry, channel or free/busy query a request sends is never
//! logged), and a `debug!` plus `trace!("out: ...")` when they complete,
//! the parsed response included (the event, calendar, rule, entry or
//! channel the server returns); the crate never logs above `debug!`. A
//! URL is logged through io-http's `HttpUrlLog`: its userinfo marked
//! `[REDACTED]@`, its query values redacted behind their keys. That
//! redaction does not cover the inputs traced at start: the list, watch,
//! quick add, move and transfer ownership coroutines trace their sync and
//! page tokens, `q`, the quick add text, the destination calendar and the
//! new data owner as they are given.
//!
//! ## Example
//!
//! A host answering `HttpSend` itself, with an HTTP stack of its own,
//! matches it in its own loop:
//!
//! ```rust
//! # #[cfg(feature = "client")]
//! # fn main() {
//! use std::pin::pin;
//!
//! use io_free::{
//!     buffer::ReadBufferNone,
//!     io::Io,
//!     pump::{Pump, PumpState},
//! };
//! use io_gcal::v3::rest::events::list::{GcalEventListParams, gcal_event_list};
//! use io_http::{
//!     coroutine::{Http, HttpOutput, HttpSendError, HttpSendParams, HttpYield},
//!     rfc9110::{response::HttpResponse, status::HttpStatusCode},
//! };
//! use secrecy::SecretString;
//!
//! /// The platform's own HTTP stack.
//! fn platform_send(
//!     params: HttpSendParams,
//! ) -> Result<HttpResponse, HttpSendError> {
//!     let path = params.request.url.path();
//!     assert_eq!(path, "/calendar/v3/calendars/primary/events");
//!
//!     Ok(HttpResponse {
//!         status: HttpStatusCode(200),
//!         version: "HTTP/1.1".into(),
//!         headers: Vec::new(),
//!         body: br#"{"items":[{"id":"ev1","summary":"Review"}]}"#.to_vec(),
//!     })
//! }
//!
//! let auth = SecretString::from("Bearer token");
//! let params = GcalEventListParams {
//!     max_results: Some(10),
//!     single_events: true,
//!     ..Default::default()
//! };
//! let io = Io::<Http>::new();
//! let coroutine = pin!(gcal_event_list(io, &auth, "primary", &params));
//! let buffers = ReadBufferNone::default();
//! let mut pump = Pump::<Http, _, _>::new(coroutine, buffers);
//!
//! let events = loop {
//!     match pump.resume() {
//!         PumpState::Yielded {
//!             request: HttpYield::Send(params),
//!             answer,
//!         } => answer.reply(HttpOutput::Send(platform_send(params))),
//!         PumpState::Yielded { .. } => unreachable!("no stream asked"),
//!         PumpState::Complete(events) => break events.unwrap(),
//!     }
//! };
//!
//! assert_eq!(events.items[0].summary.as_deref(), Some("Review"));
//! # }
//! # #[cfg(not(feature = "client"))]
//! # fn main() {}
//! ```

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod v3;
