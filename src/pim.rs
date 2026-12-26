//! # PIM
//!
//! Google Calendar as a backend of io-pim's contract: [`GcalPimConfig`]
//! lists, creates, updates and deletes the calendars of an account, and
//! lists, reads, adds, updates and deletes the events they hold, on the
//! [`GcalSession`] its caller lends: the credential and the HTTP
//! connections.
//!
//! A calendar is an entry of the user's calendar list, the primary one the
//! default. Its name and its description are the calendar's own, its colour
//! that of the entry, so an update writes one or the other, or both.
//!
//! An item is an event, or a series with the occurrences that differ from
//! it, as the iCalendar the `ical` feature projects it onto. A series is
//! written as its master, then each of those occurrences through the
//! instance Google lists for it. What Google cannot hold is left out and
//! noted [`PimNote::LeftOut`]. Google holds events alone: a listing of
//! another kind is empty, a write of one refused.
//!
//! The binding opens the session on the token given in clear, no request
//! sent, and closes it by closing its connections (`PimSessionOpen`); the
//! HTTP layer reconnecting itself, the session is never lost. The caller
//! may also run any command of [`GcalRun`](crate::v3::client::GcalRun) on
//! it.
//!
//! It searches no event, and creates no online meeting: the ask for one in
//! the contents is sent without the parameter Google reads it with.

use core::result;

use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::{String, ToString},
    vec::Vec,
};

use io_free::{buffer::Handle, io::Io};
use io_http::coroutine::Http;
use io_net::{NetIo, connect::NetProfile};
use io_pim::{
    calendar::{
        PimCalendarCreate, PimCalendarDelete, PimCalendarList, PimCalendarUpdate, PimComponentKind,
        PimEventAdd, PimEventAddParams, PimEventDelete, PimEventDeleteParams, PimEventGet,
        PimEventList, PimEventListParams, PimEventScope, PimEventSearch, PimEventUpdate,
        PimEventUpdateParams, PimEventWindow, PimSendUpdates,
    },
    capability::{
        PimCapabilities, PimCapability as C,
        PimSupport::{self, Full, None as Not, Partial},
    },
    collection::{
        PimCollection, PimCollectionCreateParams, PimCollectionCreated, PimCollectionDeleteParams,
        PimCollectionDeleted, PimCollectionListParams, PimCollectionUpdateParams,
        PimCollectionUpdated, PimCollections, PimItem, PimItemAddParams, PimItemAdded,
        PimItemDeleteParams, PimItemDeleted, PimItemGetParams, PimItemRead, PimItemUpdateParams,
        PimItemUpdated, PimItems, PimNote,
    },
    error::{PimError, PimErrorCode, Result},
    session::{PimBackend, PimSession, PimSessionOpen},
};
use secrecy::{ExposeSecret, SecretString};

use crate::v3::{
    client::GcalSession,
    rest::{
        calendar_list::{
            GcalCalendarListEntry,
            list::{GcalCalendarListEntryListParams, gcal_calendar_list_entry_list},
            patch::gcal_calendar_list_entry_patch,
        },
        calendars::{
            GcalCalendar, delete::gcal_calendar_delete, insert::gcal_calendar_insert,
            patch::gcal_calendar_patch,
        },
        events::{
            GcalEvent, GcalEventStatus, GcalSendUpdates,
            delete::gcal_event_delete,
            get::gcal_event_get,
            ical::GcalEventSeries,
            import::{GcalEventImportParams, gcal_event_import},
            insert::{GcalEventInsertParams, gcal_event_insert},
            instances::{GcalEventInstanceListParams, gcal_event_instance_list},
            list::{GcalEventListParams, gcal_event_list},
            update::{GcalEventUpdateParams, gcal_event_update},
        },
    },
    send::{GcalApiError, GcalSendError},
};

/// The events asked per page, the default of Google.
const PAGE_SIZE: u32 = 250;

/// The form of an instant Google reads (RFC 3339).
const INSTANT: &str = "%Y-%m-%dT%H:%M:%SZ";

/// The Google Calendar account: the protocols an `https` connection offers
/// through ALPN, the OAuth 2.0 token given in clear when the session opens.
/// It serves the capabilities on the session its caller lends.
#[derive(Clone, Debug)]
pub struct GcalPimConfig {
    /// The protocols an `https` connection offers through ALPN.
    pub alpn: Vec<String>,
    /// The network settings (TLS, proxy) every request connects with, as
    /// the application numbers them in its net module: the session opened
    /// carries it ([`GcalSession::profile`]).
    pub profile: NetProfile,
}

impl GcalPimConfig {
    /// The error of a command the caller ran itself on the session, coded
    /// and worded as those of the capabilities are.
    pub fn error(&self, err: GcalSendError) -> PimError {
        failed(err)
    }

    /// The code [`error`](Self::error) gives `err`, read without taking
    /// it: `backend` when the request names an event or a calendar that does
    /// not exist, only the caller knowing which it named.
    pub fn error_code(err: &GcalSendError) -> PimErrorCode {
        let code = err.api().and_then(refusal);
        code.unwrap_or(PimErrorCode::Backend)
    }
}

impl PimBackend for GcalPimConfig {
    type Session = GcalSession;
}

impl<V: NetIo> PimSessionOpen<V> for GcalPimConfig {
    /// Builds the session on `secret` as a bearer token, empty when none
    /// is given, no request sent: a token Google refuses fails the first
    /// request, coded `secret`.
    async fn session_open(&self, _io: Io<V>, secret: Option<SecretString>) -> Result<GcalSession> {
        let secret = secret.unwrap_or_else(|| SecretString::from(""));
        let auth = format!("Bearer {}", secret.expose_secret());
        let mut session = GcalSession::new(SecretString::from(auth));
        session.layer.alpn = self.alpn.clone();
        session.profile = self.profile;
        Ok(session)
    }

    /// Nothing: the HTTP layer reconnects itself.
    async fn session_keep(&self, _io: Io<V>, _session: &mut GcalSession) -> Result<()> {
        Ok(())
    }

    /// Closes every connection of the HTTP layer.
    async fn session_close(&self, io: Io<V>, mut session: GcalSession) -> Result<()> {
        let closed = session.layer.close(io).await;
        closed.map_err(|err| PimError::caused(PimErrorCode::Session, &err))
    }
}

/// Google Calendar.
impl PimCapabilities for GcalPimConfig {
    const CAPABILITIES: &'static [(C, PimSupport)] = &[
        (C::CalendarList, Full),
        (C::CalendarCreate, Full),
        (
            C::CalendarCreateId,
            Not("the server mints the id of a calendar"),
        ),
        (C::CalendarUpdate, Full),
        (
            C::CalendarDelete,
            Partial("the primary calendar cannot be deleted"),
        ),
        (C::CalendarUpdateDescription, Full),
        (
            C::CalendarUpdateColor,
            Partial("a calendar always carries a colour, never cleared"),
        ),
        (C::EventList, Full),
        (C::EventRead, Full),
        (
            C::EventAdd,
            Partial("events only; lines past Google's room are left out"),
        ),
        (
            C::EventUpdate,
            Partial("events only; lines past Google's room are left out"),
        ),
        (C::EventDelete, Full),
        (C::EventUpdateIfMatch, Full),
        (C::EventDeleteIfMatch, Full),
        (
            C::EventAddOnlineMeeting,
            Not("the meeting an event asks for is not created"),
        ),
        (
            C::EventUpdateSendUpdates,
            Partial("mailing is refused for another organizer's event"),
        ),
    ];
}

impl<V: NetIo> PimCalendarList<V> for GcalPimConfig {
    /// Every entry of the calendar list, in the order of Google, under the
    /// name the user gave it, else that of the calendar, else its id.
    async fn calendar_list(
        &self,
        io: Io<V>,
        session: &mut GcalSession,
        _params: &PimCollectionListParams,
    ) -> Result<PimCollections> {
        let list = session.run(io, async |http, auth| calendars(http, auth).await);
        let entries = list.await.map_err(failed)?.into_iter();

        Ok(PimCollections {
            collections: entries.map(collection).collect(),
        })
    }
}

impl<V: NetIo> PimCalendarCreate<V> for GcalPimConfig {
    /// Creates a secondary calendar, then sets its colour on its entry of
    /// the calendar list. A colour refused fails naming the calendar, which
    /// stays. An id is refused before any request.
    async fn calendar_create(
        &self,
        io: Io<V>,
        session: &mut GcalSession,
        params: &PimCollectionCreateParams<'_>,
    ) -> Result<PimCollectionCreated> {
        if params.id.is_some() {
            let text = "Google mints the id of a calendar, none can be given";
            return Err(PimError::new(PimErrorCode::Unsupported, text));
        }

        let calendar = GcalCalendar {
            summary: Some(params.name.to_string()),
            description: params.description.map(ToString::to_string),
            ..Default::default()
        };
        let create = session.run(io, async |http, auth| {
            let created = gcal_calendar_insert(http, auth, &calendar).await;
            let id = created.map_err(failed)?.id.unwrap_or_default();

            if let Some(color) = params.color {
                paint(http, auth, &id, color).await.map_err(|err| {
                    let text = format!(
                        "Calendar `{id}` was created without its colour; set it with an \
                         update rather than creating it again"
                    );
                    let err = failed(err);
                    let code = err.code;
                    err.wrap(code, text)
                })?;
            }

            Ok(id)
        });

        Ok(PimCollectionCreated {
            id: create.await?,
            ..Default::default()
        })
    }
}

impl<V: NetIo> PimCalendarUpdate<V> for GcalPimConfig {
    /// Writes the name and the description on the calendar, then the colour
    /// on its entry of the calendar list, nothing being sent for what is
    /// kept. A colour cleared is refused before any request, no calendar
    /// being without.
    async fn calendar_update(
        &self,
        io: Io<V>,
        session: &mut GcalSession,
        params: &PimCollectionUpdateParams<'_>,
    ) -> Result<PimCollectionUpdated> {
        let PimCollectionUpdateParams {
            id,
            name,
            description,
            color,
        } = *params;

        if color == Some(None) {
            return Err(backend(
                "Google calendars always carry a colour; set one instead",
            ));
        }

        let update = session.run(io, async |http, auth| {
            if name.is_some() || description.is_some() {
                let calendar = GcalCalendar {
                    summary: name.map(ToString::to_string),
                    description: description.map(|text| text.unwrap_or_default().to_string()),
                    ..Default::default()
                };
                gcal_calendar_patch(http, auth, id, &calendar).await?;
            }

            if let Some(color) = color.flatten() {
                paint(http, auth, id, color).await?;
            }

            Ok(())
        });

        update.await.map_err(failed)?;
        Ok(PimCollectionUpdated)
    }
}

impl<V: NetIo> PimCalendarDelete<V> for GcalPimConfig {
    /// Deletes a secondary calendar and its events, Google refusing to
    /// delete the primary one.
    async fn calendar_delete(
        &self,
        io: Io<V>,
        session: &mut GcalSession,
        params: &PimCollectionDeleteParams<'_>,
    ) -> Result<PimCollectionDeleted> {
        let delete = session.run(io, async |http, auth| {
            gcal_calendar_delete(http, auth, params.id).await
        });

        delete.await.map_err(failed)?;
        Ok(PimCollectionDeleted)
    }
}

impl<V: NetIo> PimEventList<V> for GcalPimConfig {
    /// Google holds events alone: another kind lists nothing and sends no
    /// request. A window and a `UID` are asked of Google, their items all
    /// listed.
    ///
    /// Google takes no offset, so the items are counted as the events come,
    /// an occurrence folded into its series, until the page and one place
    /// after it are held. An occurrence whose series comes on a page not
    /// read yet, or not at all, is an item of its own. A page Google
    /// refuses fails the listing.
    async fn event_list(
        &self,
        io: Io<V>,
        session: &mut GcalSession,
        params: &PimEventListParams<'_>,
    ) -> Result<PimItems> {
        let calendar = params.calendar;

        if params
            .kind
            .is_some_and(|kind| kind != PimComponentKind::Event)
        {
            return Ok(PimItems::default());
        }

        let whole = PimEventWindow::default();
        let ((skip, take), window, ical_uid) = match params.scope {
            PimEventScope::Page { skip, take } => ((skip, take), whole, None),
            PimEventScope::Window(window) => ((0, None), window, None),
            PimEventScope::Uid(uid) => ((0, None), whole, Some(uid)),
        };
        let time_min = window.start.map(|at| at.format(INSTANT).to_string());
        let time_max = window.end.map(|at| at.format(INSTANT).to_string());
        let query = GcalEventListParams {
            ical_uid,
            time_min: time_min.as_deref(),
            time_max: time_max.as_deref(),
            ..Default::default()
        };

        let end = take.map(|take| skip.saturating_add(take));
        let list = session.run(io, async |http, auth| {
            events(http, auth, calendar, query, end).await
        });

        let events = list.await.map_err(failed)?;
        let masters = masters(&events);
        let places = events.iter().filter(|event| !folds(event, &masters));
        let more = end.is_some_and(|end| places.clone().count() > end);
        let overrides = overrides(&events);
        let page = places.skip(skip).take(take.unwrap_or(usize::MAX));
        let items = page.map(|event| {
            let id = event.id.as_deref();
            let overrides = id.and_then(|id| overrides.get(id));
            item(calendar, event, overrides.map_or(&[], Vec::as_slice))
        });

        Ok(PimItems {
            items: items.collect(),
            more,
            ..Default::default()
        })
    }
}

impl<V: NetIo> PimEventGet<V> for GcalPimConfig {
    /// Reads the event, then the occurrences that differ from it when it is
    /// a series.
    async fn event_get(
        &self,
        io: Io<V>,
        session: &mut GcalSession,
        params: &PimItemGetParams<'_>,
    ) -> Result<PimItemRead> {
        let PimItemGetParams { collection, id } = *params;
        let read = session.run(io, async |http, auth| {
            let event = event(http, auth, collection, id).await;
            let event = event.map_err(|err| read_error(collection, id, err))?;
            let overrides = event_overrides(http, auth, collection, &event).await;
            let overrides = overrides.map_err(failed)?;
            let overrides = Vec::from_iter(&overrides);

            Ok(item(collection, &event, &overrides))
        });

        Ok(PimItemRead {
            item: read.await?,
            ..Default::default()
        })
    }
}

impl<V: NetIo> PimEventAdd<V> for GcalPimConfig {
    /// Inserts an event the account invites people to, mailing them unless
    /// `send_updates` says otherwise, and one without a `UID`; imports any
    /// other, which mails nobody, so that the `UID` is kept. A `UID` the
    /// calendar holds is a duplicate, an import overwriting its event.
    ///
    /// The occurrences of a series follow it. One refused deletes the
    /// series again; a series that could not be is noted by the failure
    /// ([`PimNote::SeriesLeft`]).
    async fn event_add(
        &self,
        io: Io<V>,
        session: &mut GcalSession,
        params: &PimEventAddParams<'_>,
    ) -> Result<PimItemAdded> {
        let PimItemAddParams {
            collection,
            contents,
        } = params.item;
        let (series, mut notes) = project(contents)?;
        let add = session.run(io, async |http, auth| {
            let route = add_route(&series.master, collection, params.send_updates)?;
            series_add(http, auth, collection, &series, route, &mut notes).await
        });

        match add.await {
            Ok((id, etag)) => Ok(PimItemAdded { id, etag, notes }),
            Err(err) => Err(err.noted(notes)),
        }
    }
}

impl<V: NetIo> PimEventUpdate<V> for GcalPimConfig {
    /// Replaces the event, under the version given, by the contents merged
    /// onto the event read first, which keeps what an iCalendar cannot
    /// show; then the occurrences of a series, each under the version
    /// Google lists.
    async fn event_update(
        &self,
        io: Io<V>,
        session: &mut GcalSession,
        params: &PimEventUpdateParams<'_>,
    ) -> Result<PimItemUpdated> {
        let PimItemUpdateParams {
            collection,
            id,
            contents,
            if_match,
            ..
        } = params.item;
        let (series, notes) = project(contents)?;
        let GcalEventSeries {
            master, instances, ..
        } = series;
        let mails = params.send_updates.map(send_updates);
        let update = session.run(io, async |http, auth| {
            let current = event(http, auth, collection, id).await?;
            let merged = master.merge(&current);
            let etag = event_put(http, auth, collection, id, &merged, mails, if_match).await?;

            let written = instances_put(http, auth, collection, id, &instances, mails).await;
            written.map_err(|err| {
                let code = err.code;
                let text = "The series is updated, but not all of its occurrences";
                err.wrap(code, text)
            })?;

            Ok(etag.filter(|_| instances.is_empty()))
        });

        let updated: Result<_> = update.await;
        match updated {
            Ok(etag) => Ok(PimItemUpdated { etag, notes }),
            Err(err) => Err(err.noted(notes)),
        }
    }
}

impl<V: NetIo> PimEventDelete<V> for GcalPimConfig {
    async fn event_delete(
        &self,
        io: Io<V>,
        session: &mut GcalSession,
        params: &PimEventDeleteParams<'_>,
    ) -> Result<PimItemDeleted> {
        let PimItemDeleteParams {
            collection,
            id,
            if_match,
        } = params.item;
        let mails = params.send_updates.map(send_updates);
        let delete = session.run(io, async |http, auth| {
            gcal_event_delete(http, auth, collection, id, mails, if_match).await
        });

        delete.await.map_err(event_error)?;
        Ok(PimItemDeleted::default())
    }
}

/// Unsupported: a caller matches the events it lists.
impl<V> PimEventSearch<V> for GcalPimConfig {}

impl PimSession for GcalSession {
    /// The connections of the HTTP layer.
    fn handles(&self) -> Vec<Handle> {
        self.layer.handles()
    }
}

/// How an event is added.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GcalPimAddRoute {
    /// `events.insert`, mailing these guests.
    Insert(Option<GcalSendUpdates>),
    /// `events.import`, which mails nobody.
    Import,
}

/// Every entry of the calendar list, in the order Google lists them.
async fn calendars(
    http: Io<Http>,
    auth: &SecretString,
) -> result::Result<Vec<GcalCalendarListEntry>, GcalSendError> {
    let mut entries = Vec::new();
    let mut page_token: Option<String> = None;

    loop {
        let params = GcalCalendarListEntryListParams {
            page_token: page_token.as_deref(),
            ..Default::default()
        };
        let page = gcal_calendar_list_entry_list(http, auth, &params).await?;
        entries.extend(page.items);

        match page.next_page_token {
            Some(next) => page_token = Some(next),
            None => break Ok(entries),
        }
    }
}

/// Sets the colour of the calendar `id` on its entry of the calendar list,
/// the one resource carrying it.
async fn paint(
    http: Io<Http>,
    auth: &SecretString,
    id: &str,
    color: &str,
) -> result::Result<(), GcalSendError> {
    let entry = GcalCalendarListEntry {
        background_color: Some(color.to_string()),
        ..Default::default()
    };

    gcal_calendar_list_entry_patch(http, auth, id, &entry, Some(true)).await?;
    Ok(())
}

/// The events of `calendar` that `query` keeps, in the order Google lists
/// them, read page by page until they make more than `end` items, to the
/// last one without it.
async fn events(
    http: Io<Http>,
    auth: &SecretString,
    calendar: &str,
    query: GcalEventListParams<'_>,
    end: Option<usize>,
) -> result::Result<Vec<GcalEvent>, GcalSendError> {
    let mut events = Vec::new();
    let mut page_token: Option<String> = None;

    loop {
        let params = GcalEventListParams {
            max_results: Some(PAGE_SIZE),
            page_token: page_token.as_deref(),
            ..query
        };
        let page = gcal_event_list(http, auth, calendar, &params).await?;
        events.extend(page.items);

        match page.next_page_token {
            Some(next) if end.is_none_or(|end| places(&events) <= end) => page_token = Some(next),
            _ => break Ok(events),
        }
    }
}

/// The event `id` of `calendar`, not found when Google holds none, or a
/// cancelled one: what a deleted event stays as, read and never listed.
async fn event(http: Io<Http>, auth: &SecretString, calendar: &str, id: &str) -> Result<GcalEvent> {
    let event = gcal_event_get(http, auth, calendar, id, None, None).await;
    let event = event.map_err(event_error)?;

    if event.status == Some(GcalEventStatus::Cancelled) {
        let text = format!("Google holds event `{id}` as cancelled, a deleted event");
        return Err(PimError::new(PimErrorCode::EventNotFound, text));
    }

    Ok(event)
}

/// The occurrences that differ from the series `event`, none when it is no
/// series.
///
/// Google lists none by series, and would list every occurrence by expanding
/// it: the events of its `UID` are listed, and those of another series left
/// out.
async fn event_overrides(
    http: Io<Http>,
    auth: &SecretString,
    calendar: &str,
    event: &GcalEvent,
) -> result::Result<Vec<GcalEvent>, GcalSendError> {
    let Some(uid) = event.ical_uid.as_deref() else {
        return Ok(Vec::new());
    };

    if event.recurrence.is_empty() {
        return Ok(Vec::new());
    }

    let query = GcalEventListParams {
        ical_uid: Some(uid),
        ..Default::default()
    };
    let mut listed = events(http, auth, calendar, query, None).await?;
    listed.retain(|listed| listed.recurring_event_id.as_deref() == event.id.as_deref());
    Ok(listed)
}

/// The id of the event of `calendar` carrying `uid`, the series rather than
/// one of its occurrences, none when it holds none. Google may answer an
/// empty page before the one holding it.
async fn event_holding(
    http: Io<Http>,
    auth: &SecretString,
    calendar: &str,
    uid: &str,
) -> result::Result<Option<String>, GcalSendError> {
    let query = GcalEventListParams {
        ical_uid: Some(uid),
        ..Default::default()
    };
    let events = events(http, auth, calendar, query, Some(0)).await?;
    let master = events.iter().find(|e| e.recurring_event_id.is_none());
    let held = master.or(events.first());

    Ok(held.map(|event| event.id.clone().unwrap_or_default()))
}

/// Adds `series` to `calendar` by `route`, its occurrences after it, and
/// gives its id with its version when nothing moved it since.
///
/// An occurrence refused deletes the series again, mailing as it was
/// written; what is left of it joins `notes`.
async fn series_add(
    http: Io<Http>,
    auth: &SecretString,
    calendar: &str,
    series: &GcalEventSeries,
    route: GcalPimAddRoute,
    notes: &mut Vec<PimNote>,
) -> Result<(String, Option<String>)> {
    let GcalEventSeries {
        master, instances, ..
    } = series;

    if let Some(uid) = uid(master) {
        let held = event_holding(http, auth, calendar, uid).await;

        if let Some(id) = held.map_err(failed)? {
            let text = format!(
                "Calendar `{calendar}` already holds `{uid}` as event `{id}`; update that \
                 event instead"
            );
            return Err(PimError::new(PimErrorCode::ItemDuplicate, text));
        }
    }

    let (created, mails) = match route {
        GcalPimAddRoute::Insert(send_updates) => {
            let params = GcalEventInsertParams {
                send_updates,
                ..Default::default()
            };
            let created = gcal_event_insert(http, auth, calendar, master, &params).await;
            (created, send_updates)
        }
        GcalPimAddRoute::Import => {
            let params = GcalEventImportParams::default();
            let created = gcal_event_import(http, auth, calendar, master, &params).await;
            (created, Some(GcalSendUpdates::None))
        }
    };

    let created = created.map_err(|err| invalid(err).unwrap_or_else(failed))?;
    let id = created.id.unwrap_or_default();
    let written = instances_put(http, auth, calendar, &id, instances, mails).await;

    if let Err(err) = written {
        let undone = gcal_event_delete(http, auth, calendar, &id, mails, None).await;

        if let Err(undo) = undone {
            let error = undo.to_string();
            notes.push(PimNote::SeriesLeft { id, error });
        }

        let code = err.code;
        return Err(err.wrap(code, "Cannot create the occurrences of the series"));
    }

    Ok((id, created.etag.filter(|_| instances.is_empty())))
}

/// Replaces the event `id` of `calendar` over the version given, or any,
/// and gives its new one.
async fn event_put(
    http: Io<Http>,
    auth: &SecretString,
    calendar: &str,
    id: &str,
    event: &GcalEvent,
    send_updates: Option<GcalSendUpdates>,
    if_match: Option<&str>,
) -> Result<Option<String>> {
    let params = GcalEventUpdateParams {
        send_updates,
        ..Default::default()
    };
    let updated = gcal_event_update(http, auth, calendar, id, event, &params, if_match).await;
    let updated = updated.map_err(|err| invalid(err).unwrap_or_else(event_error))?;
    Ok(updated.etag)
}

/// Writes each occurrence of `instances` over the one Google lists in its
/// place in the series `master`, merged onto it and under its version.
///
/// One Google does not list is skipped when it is cancelled, as it is
/// already; the series has no such occurrence otherwise.
async fn instances_put(
    http: Io<Http>,
    auth: &SecretString,
    calendar: &str,
    master: &str,
    instances: &[GcalEvent],
    send_updates: Option<GcalSendUpdates>,
) -> Result<()> {
    for instance in instances {
        let Some(window) = instance.instance_window() else {
            let text = format!("An override of series `{master}` names no readable occurrence");
            return Err(backend(text));
        };

        let listed = instance_listed(http, auth, calendar, master, &window, instance).await;
        let listed = match listed.map_err(event_error)? {
            Some(listed) => listed,
            None if instance.status == Some(GcalEventStatus::Cancelled) => continue,
            None => {
                let start = original_start(instance);
                let text = format!("Series `{master}` has no occurrence starting at {start}");
                return Err(backend(text));
            }
        };

        let id = listed.id.as_deref().unwrap_or_default();
        let etag = listed.etag.as_deref();
        let merged = instance.clone().merge(&listed);
        event_put(http, auth, calendar, id, &merged, send_updates, etag).await?;
    }

    Ok(())
}

/// The occurrence of the series `master` that `instance` replaces, among
/// those of `window`.
async fn instance_listed(
    http: Io<Http>,
    auth: &SecretString,
    calendar: &str,
    master: &str,
    (time_min, time_max): &(String, String),
    instance: &GcalEvent,
) -> result::Result<Option<GcalEvent>, GcalSendError> {
    let mut page_token: Option<String> = None;

    loop {
        let params = GcalEventInstanceListParams {
            time_min: Some(time_min),
            time_max: Some(time_max),
            page_token: page_token.as_deref(),
            ..Default::default()
        };
        let page = gcal_event_instance_list(http, auth, calendar, master, &params).await?;
        let mut items = page.items.into_iter();
        let listed = items.find(|listed| instance.replaces(listed));

        match page.next_page_token {
            Some(next) if listed.is_none() => page_token = Some(next),
            _ => break Ok(listed),
        }
    }
}

/// The calendar an entry of the calendar list is, an empty description
/// being none.
fn collection(entry: GcalCalendarListEntry) -> PimCollection {
    let id = entry.id.unwrap_or_default();
    let name = entry.summary_override.or(entry.summary);

    PimCollection {
        name: name.unwrap_or_else(|| id.clone()),
        id,
        description: entry.description.filter(|text| !text.is_empty()),
        color: entry.background_color,
        default: entry.primary.unwrap_or_default(),
    }
}

/// The event as an item of `calendar`, its contents the iCalendar it and
/// the occurrences `overrides` project onto.
fn item(calendar: &str, event: &GcalEvent, overrides: &[&GcalEvent]) -> PimItem {
    PimItem {
        id: event.id.clone().unwrap_or_default(),
        collection: calendar.to_string(),
        etag: event.etag.clone(),
        contents: Some(event.to_ical_series(overrides).into_bytes()),
        summary: None,
    }
}

/// The ids of the events that are no occurrence of a series.
fn masters(events: &[GcalEvent]) -> BTreeSet<&str> {
    let masters = events.iter().filter(|e| e.recurring_event_id.is_none());
    masters.filter_map(|event| event.id.as_deref()).collect()
}

/// Whether `event` is an occurrence of one of `masters`, a part of its item
/// rather than an item.
fn folds(event: &GcalEvent, masters: &BTreeSet<&str>) -> bool {
    let master = event.recurring_event_id.as_deref();
    master.is_some_and(|master| masters.contains(master))
}

/// The items `events` make.
fn places(events: &[GcalEvent]) -> usize {
    let masters = masters(events);
    events
        .iter()
        .filter(|event| !folds(event, &masters))
        .count()
}

/// The occurrences among `events`, by the id of their series.
fn overrides(events: &[GcalEvent]) -> BTreeMap<&str, Vec<&GcalEvent>> {
    let mut overrides = BTreeMap::<_, Vec<_>>::new();

    for event in events {
        if let Some(master) = event.recurring_event_id.as_deref() {
            overrides.entry(master).or_default().push(event);
        }
    }

    overrides
}

/// The series `contents` hold, with a note for each line, or component,
/// Google has no room for.
fn project(contents: &[u8]) -> Result<(GcalEventSeries, Vec<PimNote>)> {
    let series = GcalEventSeries::from_ical(contents);
    let series = series.map_err(|err| PimError::originated(PimErrorCode::Backend, err))?;
    let left_out = series.left_out.iter();
    let notes = left_out.map(|lines| PimNote::LeftOut(lines.join(" ")));
    let notes = notes.collect();

    Ok((series, notes))
}

/// How `event` is added to `calendar`, mailing whom `asked` names. Mailing
/// the guests of an event someone else organizes is refused, its import
/// mailing nobody.
fn add_route(
    event: &GcalEvent,
    calendar: &str,
    asked: Option<PimSendUpdates>,
) -> Result<GcalPimAddRoute> {
    let mails = asked.map(send_updates);

    if invites(event, calendar) {
        let mails = mails.unwrap_or(GcalSendUpdates::All);
        return Ok(GcalPimAddRoute::Insert(Some(mails)));
    }

    if uid(event).is_none() {
        return Ok(GcalPimAddRoute::Insert(mails));
    }

    let mailing = matches!(
        mails,
        Some(GcalSendUpdates::All | GcalSendUpdates::ExternalOnly)
    );

    if mailing && !event.attendees.is_empty() {
        let organizer = event.organizer.as_ref();
        let organizer = organizer.and_then(|organizer| organizer.email.as_deref());
        let text = format!(
            "Cannot mail the attendees of an event organized by {}: Google imports it and \
             mails nobody; ask to mail nobody or leave the choice out",
            organizer.unwrap_or_default()
        );
        return Err(backend(text));
    }

    Ok(GcalPimAddRoute::Import)
}

/// Whether adding `event` to `calendar` invites its attendees: some are
/// named, and no organizer, which Google then makes the account, or the
/// calendar itself, a primary one being named by the address of its user.
///
/// An event someone else organizes is a copy of their invitation: inserted,
/// it would mail their guests on their behalf.
fn invites(event: &GcalEvent, calendar: &str) -> bool {
    let organized = event.organizer.as_ref().is_none_or(|organizer| {
        let email = organizer.email.as_deref();
        email.is_some_and(|email| email.eq_ignore_ascii_case(calendar))
    });

    organized && !event.attendees.is_empty()
}

/// The `UID` of the event, none when it is empty.
fn uid(event: &GcalEvent) -> Option<&str> {
    event.ical_uid.as_deref().filter(|uid| !uid.is_empty())
}

/// The start an occurrence had in its series.
fn original_start(instance: &GcalEvent) -> &str {
    let start = instance.original_start_time.as_ref();
    let start = start.and_then(|start| start.date_time.as_deref().or(start.date.as_deref()));
    start.unwrap_or_default()
}

/// The guests mailed, as Google names them.
fn send_updates(asked: PimSendUpdates) -> GcalSendUpdates {
    match asked {
        PimSendUpdates::All => GcalSendUpdates::All,
        PimSendUpdates::ExternalOnly => GcalSendUpdates::ExternalOnly,
        PimSendUpdates::None => GcalSendUpdates::None,
    }
}

/// A request that failed, coded by the refusal of Google, else `backend`,
/// its causes kept.
fn failed(err: GcalSendError) -> PimError {
    PimError::originated(GcalPimConfig::error_code(&err), err)
}

/// A failure the contract has no code for.
fn backend(text: impl ToString) -> PimError {
    PimError::new(PimErrorCode::Backend, text)
}

/// The failure of a request on an event, not found when Google holds none
/// of its id: 404, or 410 for one gone.
fn event_error(err: GcalSendError) -> PimError {
    match err.status() {
        Some(404 | 410) => PimError::originated(PimErrorCode::EventNotFound, err),
        _ => failed(err),
    }
}

/// The failure of the read of the event `id`, in the words of Google when
/// it is not found.
fn read_error(calendar: &str, id: &str, err: PimError) -> PimError {
    match err.code {
        PimErrorCode::EventNotFound => err,
        code => {
            let text = format!("Read item `{id}` from calendar `{calendar}`");
            err.wrap(code, text)
        }
    }
}

/// The failure of a write Google answered 400, which refuses the event
/// sent, every parameter being the binding's; any other is handed back.
fn invalid(err: GcalSendError) -> result::Result<PimError, GcalSendError> {
    match err.status() {
        Some(400) => Ok(PimError::originated(PimErrorCode::EventInvalid, err)),
        _ => Err(err),
    }
}

/// The code of what Google refused: the token (401); a rate limit, a 429 or
/// a 403 naming one or a quota; another 403, a matter of rights; a stale
/// version (412).
fn refusal(err: &GcalApiError) -> Option<PimErrorCode> {
    match err.status {
        401 => Some(PimErrorCode::Secret),
        429 => Some(PimErrorCode::RateLimited),
        403 if names_rate_limit(err) => Some(PimErrorCode::RateLimited),
        403 => Some(PimErrorCode::PermissionDenied),
        412 => Some(PimErrorCode::PreconditionFailed),
        _ => None,
    }
}

/// Whether a refusal names a rate limit or a quota, by reason or by
/// message: a daily one, a per-minute one or a burst. The daily limit of
/// an unauthenticated request, which a missing token meets, is none.
fn names_rate_limit(err: &GcalApiError) -> bool {
    let mut text = err.message.clone();
    for reason in err.reasons.iter().chain(&err.detail_reasons) {
        text.push(' ');
        text.push_str(reason);
    }
    let text = squeeze(&text);

    let daily = err.has_reason("dailyLimitExceeded")
        || ((text.contains("dailylimit") || text.contains("perday"))
            && !text.contains("unauthenticated"));
    let minute = text.contains("perminute") || text.contains("per100seconds");
    let burst = err.google_status.as_deref() == Some("RESOURCE_EXHAUSTED")
        || text.contains("ratelimitexceeded")
        || text.contains("quotaexceeded");

    daily || minute || burst
}

/// The ASCII letters and digits of a text, lowercased.
fn squeeze(text: &str) -> String {
    let letters = text.chars().filter(char::is_ascii_alphanumeric);
    letters.map(|c| c.to_ascii_lowercase()).collect()
}

#[cfg(test)]
mod tests;
