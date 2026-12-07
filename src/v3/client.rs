//! # Google Calendar client surfaces
//!
//! Two traits and one implementation of them. [`GcalClient`] and
//! [`GcalClientAsync`] carry the method surface (`client` feature, no
//! std): implement `run`, which pumps a coroutine over io-http's [`Http`]
//! vocabulary against a transport, and the accessor to the credential,
//! and inherit every method. [`GcalClientStd`] (`std` feature) is the
//! opinionated blocking implementation: io-http's [`HttpClientStd`], an
//! [`HttpLayer`] keeping one connection per origin over
//! pimalaya-stream's [`NetHost`]. Its [`GcalClientOptions`] (`connect`
//! feature) need no runtime, so a future async client takes them too.
//!
//! The crate picks no TLS provider: the application enables one on
//! pimalaya-stream (`rustls-ring`, `rustls-aws` or `native-tls`), and
//! feature unification hands it to the host. Without one, an `https`
//! request fails at its connection.
//!
//! ## Example
//!
//! ```rust,no_run
//! # #[cfg(feature = "std")]
//! # fn main() {
//! use io_gcal::v3::{
//!     client::{GcalClient, std::GcalClientStd},
//!     rest::events::list::GcalEventListParams,
//! };
//! use secrecy::SecretString;
//!
//! let http_auth = SecretString::from("Bearer token");
//! let mut client = GcalClientStd::new(http_auth, Default::default());
//! let params = GcalEventListParams {
//!     max_results: Some(10),
//!     single_events: true,
//!     ..Default::default()
//! };
//! let events = client.event_list("primary", &params).unwrap();
//!
//! for event in &events.items {
//!     println!("{:?}: {:?}", event.start, event.summary);
//! }
//! # }
//! # #[cfg(not(feature = "std"))]
//! # fn main() {}
//! ```
//!
//! [`NetHost`]: pimalaya_stream::net::NetHost
//! [`HttpLayer`]: io_http::layer::HttpLayer
//! [`HttpClientStd`]: io_http::client::HttpClientStd
//! [`GcalClientStd`]: crate::v3::client::std::GcalClientStd
//! [`GcalClientOptions`]: crate::v3::client::connect::GcalClientOptions

#[cfg(feature = "connect")]
#[cfg_attr(docsrs, doc(cfg(feature = "connect")))]
pub mod connect;
pub mod error;
#[cfg(feature = "std")]
#[cfg_attr(docsrs, doc(cfg(feature = "std")))]
pub mod std;

use core::future::Future;

use io_free::io::Io;
use io_http::{coroutine::Http, rfc9110::request::HttpRequest};
use secrecy::SecretString;
use serde::de::DeserializeOwned;

use crate::v3::{
    client::error::GcalClientError,
    rest::{
        acl::{
            GcalAcl, GcalAclRule,
            delete::gcal_acl_rule_delete,
            get::gcal_acl_rule_get,
            insert::gcal_acl_rule_insert,
            list::{GcalAclRuleListParams, gcal_acl_rule_list},
            patch::gcal_acl_rule_patch,
            update::gcal_acl_rule_update,
            watch::gcal_acl_rule_watch,
        },
        calendar_list::{
            GcalCalendarList, GcalCalendarListEntry,
            delete::gcal_calendar_list_entry_delete,
            get::gcal_calendar_list_entry_get,
            insert::gcal_calendar_list_entry_insert,
            list::{GcalCalendarListEntryListParams, gcal_calendar_list_entry_list},
            patch::gcal_calendar_list_entry_patch,
            update::gcal_calendar_list_entry_update,
            watch::gcal_calendar_list_entry_watch,
        },
        calendars::{
            GcalCalendar, clear::gcal_calendar_clear, delete::gcal_calendar_delete,
            get::gcal_calendar_get, insert::gcal_calendar_insert, patch::gcal_calendar_patch,
            transfer_ownership::gcal_calendar_transfer_ownership, update::gcal_calendar_update,
        },
        channels::{GcalChannel, stop::gcal_channel_stop},
        colors::{GcalColors, get::gcal_colors_get},
        events::{
            GcalEvent, GcalEvents, GcalSendUpdates,
            delete::gcal_event_delete,
            get::gcal_event_get,
            import::{GcalEventImportParams, gcal_event_import},
            insert::{GcalEventInsertParams, gcal_event_insert},
            instances::{GcalEventInstanceListParams, gcal_event_instance_list},
            list::{GcalEventListParams, gcal_event_list},
            r#move::gcal_event_move,
            patch::{GcalEventPatchParams, gcal_event_patch},
            quick_add::gcal_event_quick_add,
            update::{GcalEventUpdateParams, gcal_event_update},
            watch::gcal_event_watch,
        },
        freebusy::{GcalFreeBusyRequest, GcalFreeBusyResponse, query::gcal_free_busy_query},
        settings::{
            GcalSetting, GcalSettings,
            get::gcal_setting_get,
            list::{GcalSettingListParams, gcal_setting_list},
            watch::gcal_setting_watch,
        },
    },
    send::{GcalNoResponse, gcal_send},
};

/// The vocabulary token every client method runs with.
pub const IO: Io<Http> = Io::new();

/// Emits the [`GcalClient`] and [`GcalClientAsync`] method surfaces
/// from a single list of delegations.
///
/// Both traits carry the same one-line bodies, differing only in whether
/// they hand back a value or a future. Writing them twice is how two
/// implementations of one thing drift apart, so the list is written once
/// and expanded twice.
///
/// The invocation opens with `|auth|`, the name its coroutine expressions
/// give the credential: each generated body clones it out of the client
/// first, so that the coroutine borrows nothing of the client `run` takes
/// mutably.
macro_rules! gcal_client_methods {
    (
        |$a:ident|
        $(
            $(#[$meta:meta])*
            fn $name:ident($($arg:ident: $ty:ty),* $(,)?) -> $out:ty {
                $coroutine:expr
            }
        )*
    ) => {
        /// Blocking Google Calendar method surface: implement [`run`] and
        /// the credential accessor, and inherit every method.
        ///
        /// [`GcalClientStd`] (`std` feature) implements it over io-http's
        /// `HttpClientStd`; a caller whose transport is its own (an
        /// application host, a platform HTTP stack, a JNI upcall bridge, an
        /// in-memory test double) implements the same two methods,
        /// answering [`HttpSend`], and gets the rest.
        ///
        /// [`run`] takes any future, as io-free pumps them: a coroutine of
        /// another vocabulary, or a future that is no coroutine at all,
        /// compiles and panics at its first resume. The methods below run
        /// over [`Http`].
        ///
        /// The host stamps the network profile: a method asks with the
        /// default [`NetProfile`], and a host serving several backends sets
        /// the profile of the one whose coroutine it runs on each request
        /// before answering it ([`HttpYield::set_profile`]).
        ///
        /// The coroutines read with no deadline of their own: [`run`]
        /// bounds each read, as [`GcalClientStd`] does with the
        /// `read_timeout` of its `HttpClientStd`, or a server gone silent
        /// blocks the run for ever.
        ///
        /// A host hands a 3xx response back unchanged and never follows it
        /// itself: every request carries the `Authorization` of
        /// [`Self::http_auth`], which following would send to an origin
        /// the coroutine never chose. A platform stack following redirects
        /// by default must have that turned off. No Calendar method
        /// follows a redirect: a 3xx fails it with
        /// [`GcalSendError::UnexpectedRedirect`]. A coroutine for which a
        /// redirect belongs to the protocol would ask io-http's
        /// [`HttpRedirectDecide`] first, which the host answers to decide;
        /// none here does.
        ///
        /// A host may resend a safe request: io-http's layer, which
        /// [`GcalClientStd`] runs, sends a GET once more on a new
        /// connection when a reused one fails before any byte of the
        /// response. It never sends a write again: a PUT, a PATCH, a POST
        /// or a DELETE lost that way is written once and fails with the
        /// network error that lost it, which
        /// [`GcalClientError::http_send_error`] finds. Its first attempt
        /// may have landed, so read the resource again before sending it
        /// again: sent again, a landed [`event_delete`] reads as a 404 or
        /// a 410, a landed [`event_update`] guarded by an etag as a 412.
        ///
        /// The trait is not dyn-compatible, because [`run`] is generic.
        ///
        /// [`run`]: Self::run
        /// [`event_delete`]: Self::event_delete
        /// [`event_update`]: Self::event_update
        /// [`HttpSend`]: io_http::coroutine::HttpSend
        /// [`HttpRedirectDecide`]: io_http::coroutine::HttpRedirectDecide
        /// [`HttpYield::set_profile`]: io_http::coroutine::HttpYield::set_profile
        /// [`NetProfile`]: io_free::net::NetProfile
        /// [`GcalClientStd`]: crate::v3::client::std::GcalClientStd
        /// [`GcalSendError::UnexpectedRedirect`]: crate::v3::send::GcalSendError::UnexpectedRedirect
        pub trait GcalClient {
            /// Runs a coroutine over [`Http`] to completion, answering its
            /// requests against the transport.
            fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, GcalClientError>
            where
                F: Future<Output = Result<T, E>>,
                GcalClientError: From<E>;

            /// The `Authorization` header value every request carries
            /// (`Bearer <token>`).
            fn http_auth(&self) -> &SecretString;

            /// Sends `request` as it is ([`gcal_send`]) and parses the 2xx
            /// body into `T`: the passthrough, for a request the methods
            /// below do not cover. Build it with
            /// [`gcal_request`](crate::v3::send::gcal_request) and
            /// [`Self::http_auth`].
            fn raw<T: DeserializeOwned>(
                &mut self,
                request: HttpRequest,
            ) -> Result<T, GcalClientError> {
                self.run(gcal_send(IO, request))
            }

            $(
                $(#[$meta])*
                fn $name(&mut self, $($arg: $ty),*) -> Result<$out, GcalClientError> {
                    let auth = self.http_auth().clone();
                    self.run(async move {
                        let $a = &auth;
                        $coroutine.await
                    })
                }
            )*
        }

        /// Async Google Calendar method surface, the [`GcalClient`] twin
        /// for callers whose transport is a future.
        ///
        /// The coroutines know nothing of the runtime: [`run`] answers their
        /// requests with the transport's own futures between two resumes.
        /// The `Send` bounds keep every method spawnable: a plain `async fn`
        /// in a trait cannot promise that the future it returns is `Send`,
        /// so the return types are spelled out as `impl Future<..> + Send`,
        /// with `Send` as a supertrait so `&mut Self` carries through, as
        /// io-http's `HttpClientAsync`. [`GcalClient`] carries no such
        /// bound: a blocking call returns a value, and requiring `Send`
        /// there would exclude a client built on a thread-affine handle.
        ///
        /// What [`GcalClient`] says of the profile, of the read
        /// deadline, of redirects and of resends holds here: a host stamps
        /// the profile ([`HttpYield::set_profile`]), bounds each read,
        /// hands a 3xx response back unchanged, never following it, and
        /// may resend a GET once on a new connection, never a write, which
        /// fails with its network error, written once.
        ///
        /// [`run`]: Self::run
        /// [`HttpYield::set_profile`]: io_http::coroutine::HttpYield::set_profile
        pub trait GcalClientAsync: Send {
            /// Runs a coroutine over [`Http`] to completion, answering its
            /// requests against the transport.
            fn run<F, T, E>(
                &mut self,
                coroutine: F,
            ) -> impl Future<Output = Result<T, GcalClientError>> + Send
            where
                F: Future<Output = Result<T, E>> + Send,
                T: Send,
                E: Send,
                GcalClientError: From<E>;

            /// The `Authorization` header value every request carries
            /// (`Bearer <token>`).
            fn http_auth(&self) -> &SecretString;

            /// Sends `request` as it is ([`gcal_send`]) and parses the 2xx
            /// body into `T`: the passthrough.
            fn raw<T: DeserializeOwned + Send>(
                &mut self,
                request: HttpRequest,
            ) -> impl Future<Output = Result<T, GcalClientError>> + Send {
                async move { self.run(gcal_send(IO, request)).await }
            }

            $(
                $(#[$meta])*
                fn $name(
                    &mut self,
                    $($arg: $ty),*
                ) -> impl Future<Output = Result<$out, GcalClientError>> + Send {
                    let auth = self.http_auth().clone();

                    async move {
                        let coroutine = async move {
                            let $a = &auth;
                            $coroutine.await
                        };

                        self.run(coroutine).await
                    }
                }
            )*
        }
    };
}

gcal_client_methods! {
    |auth|

    /// Lists the entries of the user's calendar list
    /// (`calendarList.list`, [`gcal_calendar_list_entry_list`]).
    fn calendar_list_entry_list(
        params: &GcalCalendarListEntryListParams<'_>,
    ) -> GcalCalendarList {
        gcal_calendar_list_entry_list(IO, auth, params)
    }

    /// Gets one calendar list entry (`calendarList.get`,
    /// [`gcal_calendar_list_entry_get`]).
    fn calendar_list_entry_get(calendar_id: &str) -> GcalCalendarListEntry {
        gcal_calendar_list_entry_get(IO, auth, calendar_id)
    }

    /// Subscribes the user to an existing calendar
    /// (`calendarList.insert`, [`gcal_calendar_list_entry_insert`]).
    fn calendar_list_entry_insert(
        entry: &GcalCalendarListEntry,
        color_rgb_format: Option<bool>,
    ) -> GcalCalendarListEntry {
        gcal_calendar_list_entry_insert(IO, auth, entry, color_rgb_format)
    }

    /// Replaces one calendar list entry (`calendarList.update`,
    /// [`gcal_calendar_list_entry_update`]).
    fn calendar_list_entry_update(
        calendar_id: &str,
        entry: &GcalCalendarListEntry,
        color_rgb_format: Option<bool>,
    ) -> GcalCalendarListEntry {
        gcal_calendar_list_entry_update(IO, auth, calendar_id, entry, color_rgb_format)
    }

    /// Patches one calendar list entry (`calendarList.patch`,
    /// [`gcal_calendar_list_entry_patch`]).
    fn calendar_list_entry_patch(
        calendar_id: &str,
        entry: &GcalCalendarListEntry,
        color_rgb_format: Option<bool>,
    ) -> GcalCalendarListEntry {
        gcal_calendar_list_entry_patch(IO, auth, calendar_id, entry, color_rgb_format)
    }

    /// Unsubscribes the user from a calendar (`calendarList.delete`,
    /// [`gcal_calendar_list_entry_delete`]).
    fn calendar_list_entry_delete(calendar_id: &str) -> GcalNoResponse {
        gcal_calendar_list_entry_delete(IO, auth, calendar_id)
    }

    /// Watches the user's calendar list (`calendarList.watch`,
    /// [`gcal_calendar_list_entry_watch`]).
    fn calendar_list_entry_watch(
        channel: &GcalChannel,
        params: &GcalCalendarListEntryListParams<'_>,
    ) -> GcalChannel {
        gcal_calendar_list_entry_watch(IO, auth, channel, params)
    }

    /// Gets a calendar by id (`calendars.get`, [`gcal_calendar_get`]).
    fn calendar_get(calendar_id: &str) -> GcalCalendar {
        gcal_calendar_get(IO, auth, calendar_id)
    }

    /// Creates a secondary calendar (`calendars.insert`,
    /// [`gcal_calendar_insert`]).
    fn calendar_insert(calendar: &GcalCalendar) -> GcalCalendar {
        gcal_calendar_insert(IO, auth, calendar)
    }

    /// Replaces a calendar's metadata (`calendars.update`,
    /// [`gcal_calendar_update`]).
    fn calendar_update(calendar_id: &str, calendar: &GcalCalendar) -> GcalCalendar {
        gcal_calendar_update(IO, auth, calendar_id, calendar)
    }

    /// Patches a calendar's metadata (`calendars.patch`,
    /// [`gcal_calendar_patch`]).
    fn calendar_patch(calendar_id: &str, calendar: &GcalCalendar) -> GcalCalendar {
        gcal_calendar_patch(IO, auth, calendar_id, calendar)
    }

    /// Deletes a secondary calendar (`calendars.delete`,
    /// [`gcal_calendar_delete`]).
    fn calendar_delete(calendar_id: &str) -> GcalNoResponse {
        gcal_calendar_delete(IO, auth, calendar_id)
    }

    /// Deletes every event of a primary calendar (`calendars.clear`,
    /// [`gcal_calendar_clear`]).
    fn calendar_clear(calendar_id: &str) -> GcalNoResponse {
        gcal_calendar_clear(IO, auth, calendar_id)
    }

    /// Hands the data ownership of a calendar to another user
    /// (`calendars.transferOwnership`,
    /// [`gcal_calendar_transfer_ownership`]).
    fn calendar_transfer_ownership(
        calendar_id: &str,
        new_data_owner: &str,
        use_admin_access: bool,
    ) -> GcalNoResponse {
        gcal_calendar_transfer_ownership(IO, auth, calendar_id, new_data_owner, use_admin_access)
    }

    /// Lists the events of a calendar (`events.list`,
    /// [`gcal_event_list`]).
    fn event_list(calendar_id: &str, params: &GcalEventListParams<'_>) -> GcalEvents {
        gcal_event_list(IO, auth, calendar_id, params)
    }

    /// Gets an event by id (`events.get`, [`gcal_event_get`]).
    fn event_get(
        calendar_id: &str,
        event_id: &str,
        max_attendees: Option<u32>,
        time_zone: Option<&str>,
    ) -> GcalEvent {
        gcal_event_get(IO, auth, calendar_id, event_id, max_attendees, time_zone)
    }

    /// Creates an event (`events.insert`, [`gcal_event_insert`]).
    fn event_insert(
        calendar_id: &str,
        event: &GcalEvent,
        params: &GcalEventInsertParams,
    ) -> GcalEvent {
        gcal_event_insert(IO, auth, calendar_id, event, params)
    }

    /// Replaces an event (`events.update`, [`gcal_event_update`]),
    /// optionally guarded by the etag a read returned.
    fn event_update(
        calendar_id: &str,
        event_id: &str,
        event: &GcalEvent,
        params: &GcalEventUpdateParams,
        if_match: Option<&str>,
    ) -> GcalEvent {
        gcal_event_update(IO, auth, calendar_id, event_id, event, params, if_match)
    }

    /// Patches an event (`events.patch`, [`gcal_event_patch`]),
    /// optionally guarded by the etag a read returned.
    fn event_patch(
        calendar_id: &str,
        event_id: &str,
        event: &GcalEvent,
        params: &GcalEventPatchParams,
        if_match: Option<&str>,
    ) -> GcalEvent {
        gcal_event_patch(IO, auth, calendar_id, event_id, event, params, if_match)
    }

    /// Deletes an event by id (`events.delete`, [`gcal_event_delete`]),
    /// optionally guarded by the etag a read returned.
    fn event_delete(
        calendar_id: &str,
        event_id: &str,
        send_updates: Option<GcalSendUpdates>,
        if_match: Option<&str>,
    ) -> GcalNoResponse {
        gcal_event_delete(IO, auth, calendar_id, event_id, send_updates, if_match)
    }

    /// Imports an existing event into a calendar (`events.import`,
    /// [`gcal_event_import`]).
    fn event_import(
        calendar_id: &str,
        event: &GcalEvent,
        params: &GcalEventImportParams,
    ) -> GcalEvent {
        gcal_event_import(IO, auth, calendar_id, event, params)
    }

    /// Lists the instances of a recurring event (`events.instances`,
    /// [`gcal_event_instance_list`]).
    fn event_instance_list(
        calendar_id: &str,
        event_id: &str,
        params: &GcalEventInstanceListParams<'_>,
    ) -> GcalEvents {
        gcal_event_instance_list(IO, auth, calendar_id, event_id, params)
    }

    /// Moves an event to another calendar (`events.move`,
    /// [`gcal_event_move`]).
    fn event_move(
        calendar_id: &str,
        event_id: &str,
        destination: &str,
        send_updates: Option<GcalSendUpdates>,
    ) -> GcalEvent {
        gcal_event_move(IO, auth, calendar_id, event_id, destination, send_updates)
    }

    /// Creates an event from a piece of text (`events.quickAdd`,
    /// [`gcal_event_quick_add`]).
    fn event_quick_add(
        calendar_id: &str,
        text: &str,
        send_updates: Option<GcalSendUpdates>,
    ) -> GcalEvent {
        gcal_event_quick_add(IO, auth, calendar_id, text, send_updates)
    }

    /// Watches the events of a calendar (`events.watch`,
    /// [`gcal_event_watch`]).
    fn event_watch(
        calendar_id: &str,
        channel: &GcalChannel,
        params: &GcalEventListParams<'_>,
    ) -> GcalChannel {
        gcal_event_watch(IO, auth, calendar_id, channel, params)
    }

    /// Lists the access control rules of a calendar (`acl.list`,
    /// [`gcal_acl_rule_list`]).
    fn acl_rule_list(calendar_id: &str, params: &GcalAclRuleListParams<'_>) -> GcalAcl {
        gcal_acl_rule_list(IO, auth, calendar_id, params)
    }

    /// Gets an access control rule by id (`acl.get`,
    /// [`gcal_acl_rule_get`]).
    fn acl_rule_get(calendar_id: &str, rule_id: &str) -> GcalAclRule {
        gcal_acl_rule_get(IO, auth, calendar_id, rule_id)
    }

    /// Creates an access control rule (`acl.insert`,
    /// [`gcal_acl_rule_insert`]).
    fn acl_rule_insert(
        calendar_id: &str,
        rule: &GcalAclRule,
        send_notifications: Option<bool>,
    ) -> GcalAclRule {
        gcal_acl_rule_insert(IO, auth, calendar_id, rule, send_notifications)
    }

    /// Replaces an access control rule (`acl.update`,
    /// [`gcal_acl_rule_update`]).
    fn acl_rule_update(
        calendar_id: &str,
        rule_id: &str,
        rule: &GcalAclRule,
        send_notifications: Option<bool>,
    ) -> GcalAclRule {
        gcal_acl_rule_update(IO, auth, calendar_id, rule_id, rule, send_notifications)
    }

    /// Patches an access control rule (`acl.patch`,
    /// [`gcal_acl_rule_patch`]).
    fn acl_rule_patch(
        calendar_id: &str,
        rule_id: &str,
        rule: &GcalAclRule,
        send_notifications: Option<bool>,
    ) -> GcalAclRule {
        gcal_acl_rule_patch(IO, auth, calendar_id, rule_id, rule, send_notifications)
    }

    /// Deletes an access control rule by id (`acl.delete`,
    /// [`gcal_acl_rule_delete`]).
    fn acl_rule_delete(calendar_id: &str, rule_id: &str) -> GcalNoResponse {
        gcal_acl_rule_delete(IO, auth, calendar_id, rule_id)
    }

    /// Watches the access control rules of a calendar (`acl.watch`,
    /// [`gcal_acl_rule_watch`]).
    fn acl_rule_watch(
        calendar_id: &str,
        channel: &GcalChannel,
        params: &GcalAclRuleListParams<'_>,
    ) -> GcalChannel {
        gcal_acl_rule_watch(IO, auth, calendar_id, channel, params)
    }

    /// Lists the settings of the user (`settings.list`,
    /// [`gcal_setting_list`]).
    fn setting_list(params: &GcalSettingListParams<'_>) -> GcalSettings {
        gcal_setting_list(IO, auth, params)
    }

    /// Gets one setting by id (`settings.get`, [`gcal_setting_get`]).
    fn setting_get(setting: &str) -> GcalSetting {
        gcal_setting_get(IO, auth, setting)
    }

    /// Watches the settings of the user (`settings.watch`,
    /// [`gcal_setting_watch`]).
    fn setting_watch(
        channel: &GcalChannel,
        params: &GcalSettingListParams<'_>,
    ) -> GcalChannel {
        gcal_setting_watch(IO, auth, channel, params)
    }

    /// Gets the event and calendar colour palettes (`colors.get`,
    /// [`gcal_colors_get`]).
    fn colors_get() -> GcalColors {
        gcal_colors_get(IO, auth)
    }

    /// Queries the free/busy information of a set of calendars
    /// (`freebusy.query`, [`gcal_free_busy_query`]).
    fn free_busy_query(request: &GcalFreeBusyRequest) -> GcalFreeBusyResponse {
        gcal_free_busy_query(IO, auth, request)
    }

    /// Closes a notification channel (`channels.stop`,
    /// [`gcal_channel_stop`]).
    fn channel_stop(channel: &GcalChannel) -> GcalNoResponse {
        gcal_channel_stop(IO, auth, channel)
    }
}
