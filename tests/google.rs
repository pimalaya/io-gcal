//! # Google Calendar live suite
//!
//! Live tests against the Google Calendar API.
//!
//! Google only accepts an OAuth2 Bearer token (no app passwords), and
//! there are two ways to hand one to these tests.
//!
//! A token from the authorization-code flow, minted by hand, acts as
//! you and dies within the hour:
//!
//! ```sh
//! GCAL_ACCESS_TOKEN="ya29...." \
//! cargo test --features pim --test google -- --ignored
//! ```
//!
//! A service account instead signs its own assertion and trades it for
//! a token whenever one is needed, which is what makes an unattended
//! run possible. Point the tests at its JSON key and they mint the
//! token themselves through io-oauth, so no token is ever handled by a
//! shell, written to a file or passed between CI steps:
//!
//! ```sh
//! GCAL_SERVICE_ACCOUNT_KEY_FILE=key.json \
//! cargo test --features pim --test google -- --ignored
//! ```
//!
//! CI passes the key itself rather than a path, as
//! `GCAL_SERVICE_ACCOUNT_KEY`, since it comes straight out of a secret.
//!
//! Each flow runs twice: as the service account itself, on the
//! calendars it owns, and as a Workspace user the service account acts
//! for through domain-wide delegation, `GCAL_SERVICE_ACCOUNT_SUBJECT`
//! (`google@pimalaya.org` by default, the Pimalaya test user). A token
//! minted by hand serves both passes. The assertions below only state
//! what holds for any principal, and no calendar the run did not create
//! is ever read or written, whichever token is used.
//!
//! The service account asks the full `calendar` scope for itself. The
//! delegation is narrower on purpose and grants `calendar.events`,
//! `calendar.calendars` and `calendar.calendarlist.readonly` only, so
//! the delegated pass asks exactly those ([`DELEGATED_SCOPES`]) and
//! leaves to the service account the steps they do not cover: the
//! settings (`calendar.settings.readonly`), the calendar list writes
//! (`calendar.calendarlist`), the access control list (`calendar.acls`)
//! and the free/busy query (`calendar.freebusy`), each answered 403
//! `insufficientPermissions` otherwise.
//!
//! [`account`] only reads, and is satisfied by the
//! `calendar.readonly` scope. [`calendar`] walks the whole CRUD
//! surface on throwaway secondary calendars and needs the full
//! `calendar` scope; everything it creates lives inside those
//! calendars, and [`with_cleanup`] deletes them however the run ends,
//! so a failure leaves the account with stray calendars at worst.
//! [`subscription`] shares such a calendar from the service account
//! with the delegated user, and only runs on a service account key.
//! With the `ical` feature, [`ical`] round-trips an event through the
//! iCalendar projection, [`ical_instances`] writes single occurrences
//! of a series through their instances, and
//! [`ical_series_with_its_instances`] does it from one series document.
//! With the `pim` feature, which implies it, [`pim`] runs the
//! capabilities of the io-pim binding on such a calendar.
//!
//! The push channels are deliberately left out: a `watch` needs a
//! publicly reachable HTTPS webhook Google can POST to, which a test
//! process cannot provide. So are `calendars.transferOwnership`, which
//! hands a calendar to another principal, and `calendars.clear`, which
//! only applies to a primary calendar and refuses the service account's
//! own (403), leaving a human's whole agenda as the only target.

use core::{cell::Cell, fmt::Debug};

use std::{
    borrow::Cow,
    env, fs,
    panic::{self, AssertUnwindSafe},
    sync::Arc,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use io_free::app;
#[cfg(feature = "pim")]
use io_gcal::pim::GcalPimConfig;
use io_gcal::v3::{
    client::{GcalRun, GcalSession},
    rest::{
        acl::{GcalAccessRole, GcalAclRule, GcalAclScope, GcalAclScopeType},
        calendar_list::GcalCalendarListEntry,
        calendars::GcalCalendar,
        events::{
            GcalEvent, GcalEventAttendee, GcalEventDateTime, GcalEventStatus, GcalSendUpdates,
            insert::GcalEventInsertParams, instances::GcalEventInstanceListParams,
            list::GcalEventListParams,
        },
        freebusy::{GcalFreeBusyRequest, GcalFreeBusyRequestItem},
    },
    send::GcalSendError,
};
use io_net_std::view::NetView;
use io_oauth::{
    client::{Oauth20Run, Oauth20Session},
    rfc7523::{
        assertion::{Oauth20JwtBearerClaims, Oauth20JwtBearerKey},
        auth_grant::Oauth20JwtBearerGrantRequestParams,
    },
};
#[cfg(feature = "pim")]
use io_pim::{
    backends::PimBackends,
    calendar::{
        PimComponentKind, PimEventAddParams, PimEventDeleteParams, PimEventListParams,
        PimEventScope, PimEventUpdateParams, PimEventWindow,
    },
    collection::{
        PimCollectionCreateParams, PimCollectionDeleteParams, PimCollectionListParams,
        PimCollectionUpdateParams, PimItem, PimItemAddParams, PimItemDeleteParams,
        PimItemGetParams, PimItemUpdateParams,
    },
    endpoint::PimEndpoint,
    error::{PimError, PimErrorCode},
    run::PimRun,
};
#[cfg(feature = "pim")]
use pimalaya_config::secret::Secret;
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use url::Url;

app! {
    net: io_net_std;
    env: io_env_std;
    process: io_process_std;
    time: io_time_std;
}

/// The application's configuration: the net view alone, shared with the
/// net module.
struct Config(Arc<NetView>);

impl AsRef<Arc<NetView>> for Config {
    fn as_ref(&self) -> &Arc<NetView> {
        &self.0
    }
}

/// The scope the service account asks for itself: the whole API.
const CALENDAR_SCOPE: &str = "https://www.googleapis.com/auth/calendar";

/// The scopes the delegation grants: events, the calendars themselves
/// and a read of the calendar list. One scope beyond them fails the
/// whole token request with `unauthorized_client`.
const DELEGATED_SCOPES: &[&str] = &[
    "https://www.googleapis.com/auth/calendar.events",
    "https://www.googleapis.com/auth/calendar.calendarlist.readonly",
    "https://www.googleapis.com/auth/calendar.calendars",
];

/// The Pimalaya Workspace user the service account acts as when
/// `GCAL_SERVICE_ACCOUNT_SUBJECT` names none.
const DEFAULT_SUBJECT: &str = "google@pimalaya.org";

/// How long a socket operation waits for Google: a server gone silent
/// fails the request rather than blocking the run.
const TIMEOUT: Duration = Duration::from_secs(60);

/// A catalogue over the std net module, and the session its commands
/// are lent.
struct Live {
    app: App<'static>,
    session: GcalSession,
}

/// The same catalogue, and the account of the io-pim binding.
#[cfg(feature = "pim")]
struct PimLive {
    app: App<'static>,
    backends: PimBackends<PimEndpoint<GcalPimConfig>>,
}

/// Read-only pass as the service account.
#[test]
#[ignore = "requires GCAL_ACCESS_TOKEN env var and --ignored"]
fn account() {
    let principal = Principal::ServiceAccount;
    account_flow(&mut connect(principal), principal);
}

/// Read-only pass as the delegated user, short of the settings.
#[test]
#[ignore = "requires GCAL_ACCESS_TOKEN env var and --ignored"]
fn delegated_account() {
    let principal = Principal::Delegated;
    account_flow(&mut connect(principal), principal);
}

/// Full CRUD pass as the service account.
#[test]
#[ignore = "requires GCAL_ACCESS_TOKEN env var and --ignored"]
fn calendar() {
    let principal = Principal::ServiceAccount;
    calendar_flow(&mut connect(principal), principal);
}

/// CRUD pass as the delegated user, on calendars and events: the entry
/// patch, the sharing and the free/busy query take scopes it lacks.
#[test]
#[ignore = "requires GCAL_ACCESS_TOKEN env var and --ignored"]
fn delegated_calendar() {
    let principal = Principal::Delegated;
    calendar_flow(&mut connect(principal), principal);
}

/// An event inserted with an `iCalUID` keeps it, and Google invites its
/// one guest: the delegated user, since a service account cannot invite
/// anyone without domain-wide delegation. The guest is the Microsoft test
/// mailbox, which receives the invitation and the cancellation.
#[test]
#[ignore = "requires a service account key and --ignored"]
fn insert_keeps_ical_uid() {
    let mut client = connect(Principal::Delegated);
    let summary = format!("io-gcal-test-{}", unix_millis());
    let uid = format!("{summary}@pimalaya.org");
    let id = calendar_create(&mut client, &summary);
    let notify = GcalEventInsertParams {
        send_updates: Some(GcalSendUpdates::All),
        ..Default::default()
    };

    with_cleanup(
        &mut client,
        |client| {
            let event = GcalEvent {
                ical_uid: Some(uid.clone()),
                summary: Some(String::from("io-gcal insert keeps its iCalUID")),
                start: Some(timed("2026-11-02T09:00:00Z")),
                end: Some(timed("2026-11-02T09:30:00Z")),
                attendees: vec![GcalEventAttendee {
                    email: Some(String::from("microsoft@pimalaya.onmicrosoft.com")),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let inserted = retry("event insert", || {
                client
                    .app
                    .gcal_event_insert(&mut client.session, &id, &event, &notify)
            });
            let event_id = inserted
                .id
                .clone()
                .expect("the inserted event carries an id");
            assert_eq!(inserted.ical_uid.as_deref(), Some(uid.as_str()));

            let fetched = retry("event get", || {
                client
                    .app
                    .gcal_event_get(&mut client.session, &id, &event_id, None, None)
            });
            assert_eq!(fetched.ical_uid.as_deref(), Some(uid.as_str()));
            assert_eq!(fetched.attendees.len(), 1);

            let params = GcalEventListParams {
                ical_uid: Some(&uid),
                ..Default::default()
            };
            let listed = retry("events list", || {
                client
                    .app
                    .gcal_event_list(&mut client.session, &id, &params)
            });
            let ids: Vec<_> = listed
                .items
                .iter()
                .filter_map(|e| e.id.as_deref())
                .collect();
            assert_eq!(ids, [event_id.as_str()], "the listing by iCalUID finds it");

            retry("event delete", || {
                client.app.gcal_event_delete(
                    &mut client.session,
                    &id,
                    &event_id,
                    Some(GcalSendUpdates::All),
                    None,
                )
            });
        },
        |client| {
            if let Err(err) = client.app.gcal_calendar_delete(&mut client.session, &id) {
                report_leftover("calendar", &id, &err);
            }
        },
    );
}

/// Shares a calendar of the service account with the delegated user.
///
/// Subscribing takes a calendar someone else owns and a write on the
/// calendar list, which the delegation does not grant (no
/// `calendar.calendarlist`). So the delegated user only reads the
/// shared calendar and its events, and the service account writes the
/// entry of its own calendar instead, whose removal a data owner is
/// refused. A token minted by hand is a single principal, so the test
/// only runs on a service account key.
#[test]
#[ignore = "requires a service account key and --ignored"]
fn subscription() {
    if service_account_key().is_none() {
        eprintln!("skipped: needs two principals, hence a service account key");
        return;
    }

    let mut owner = connect(Principal::ServiceAccount);
    let mut reader = connect(Principal::Delegated);
    let summary = format!("io-gcal-test-{}", unix_millis());
    let id = calendar_create(&mut owner, &summary);

    with_cleanup(
        &mut owner,
        |owner| {
            let rule = GcalAclRule {
                role: Some(GcalAccessRole::Reader),
                scope: Some(GcalAclScope {
                    scope_type: Some(GcalAclScopeType::User),
                    value: Some(subject()),
                }),
                ..Default::default()
            };
            retry("acl rule insert", || {
                owner
                    .app
                    .gcal_acl_rule_insert(&mut owner.session, &id, &rule, Some(false))
            });

            let event = GcalEvent {
                summary: Some(String::from("io-gcal test shared")),
                start: Some(timed("2030-01-09T10:00:00+01:00")),
                end: Some(timed("2030-01-09T11:00:00+01:00")),
                ..Default::default()
            };
            let event = retry("event insert", || {
                owner
                    .app
                    .gcal_event_insert(&mut owner.session, &id, &event, &Default::default())
            });

            let shared = retry("shared calendar get", || {
                reader.app.gcal_calendar_get(&mut reader.session, &id)
            });
            assert_eq!(shared.summary.as_deref(), Some(summary.as_str()));

            let listed = retry("shared events list", || {
                reader
                    .app
                    .gcal_event_list(&mut reader.session, &id, &Default::default())
            });
            let ids: Vec<_> = listed.items.iter().map(|e| e.id.as_deref()).collect();
            assert_eq!(ids, [event.id.as_deref()], "the share shows the event");

            calendar_list(owner, &id);
        },
        |owner| {
            if let Err(err) = owner.app.gcal_calendar_delete(&mut owner.session, &id) {
                report_leftover("calendar", &id, &err);
            }
        },
    );
}

/// Imports an event from an iCalendar document into a throwaway
/// calendar and reads it back as one, then edits the document and
/// writes the change merged onto the server copy.
///
/// Whatever Google normalizes or drops shows as a difference between
/// the projection of the document written and that of the document
/// read back. Needs the `ical` feature.
#[cfg(feature = "ical")]
#[test]
#[ignore = "requires GCAL_ACCESS_TOKEN env var and --ignored"]
fn ical() {
    let mut client = connect(Principal::ServiceAccount);
    let summary = format!("io-gcal-test-{}", unix_millis());
    let uid = format!("{summary}@pimalaya.org");
    let id = calendar_create(&mut client, &summary);

    with_cleanup(
        &mut client,
        |client| {
            let document = ical_document(&uid, "io-gcal ical", true);
            let written = GcalEvent::from_ical(document.as_bytes()).expect("the document projects");
            let imported = retry("event import", || {
                client.app.gcal_event_import(
                    &mut client.session,
                    &id,
                    &written,
                    &Default::default(),
                )
            });
            let event_id = imported
                .id
                .clone()
                .expect("the imported event carries an id");

            let fetched = retry("event get", || {
                client
                    .app
                    .gcal_event_get(&mut client.session, &id, &event_id, None, None)
            });
            let read = fetched.to_ical();
            assert!(
                read.contains("X-PIMALAYA-TEST:kept verbatim"),
                "the stash restores the unmanaged lines:\n{read}"
            );
            let back = GcalEvent::from_ical(read.as_bytes()).expect("the read document projects");
            assert_same_projection(&written, &back, &document, &read);

            let edited_document = ical_document(&uid, "io-gcal ical renamed", false);
            let edited = GcalEvent::from_ical(edited_document.as_bytes())
                .expect("the edited document projects");
            let updated = retry("event update", || {
                client.app.gcal_event_update(
                    &mut client.session,
                    &id,
                    &event_id,
                    &edited.clone().merge(&fetched),
                    &Default::default(),
                    fetched.etag.as_deref(),
                )
            });
            let reread = updated.to_ical();
            let back =
                GcalEvent::from_ical(reread.as_bytes()).expect("the updated document projects");
            assert_same_projection(&edited, &back, &edited_document, &reread);
        },
        |client| {
            if let Err(err) = client.app.gcal_calendar_delete(&mut client.session, &id) {
                report_leftover("calendar", &id, &err);
            }
        },
    );
}

/// One occurrence written through its instance, as a calendar client
/// pushes an override: moved, deleted, reverted, and edited beside its
/// series, each read back through `to_ical_series`.
#[cfg(feature = "ical")]
#[test]
#[ignore = "requires GCAL_ACCESS_TOKEN env var and --ignored"]
fn ical_instances() {
    let mut client = connect(Principal::ServiceAccount);
    let summary = format!("io-gcal-test-{}", unix_millis());
    let uid = format!("{summary}@pimalaya.org");
    let id = calendar_create(&mut client, &summary);

    // NOTE: a document holding one occurrence of the series alone, the
    // one of 10:00 in Paris on `day`, starting at `hour`.
    let occurrence = |day: &str, hour: &str, summary: &str, extra: &str| {
        format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//pimalaya//io-gcal tests//EN\r\n\
             BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:20300101T000000Z\r\n\
             RECURRENCE-ID;TZID=Europe/Paris:{day}T100000\r\n\
             DTSTART;TZID=Europe/Paris:{day}T{hour}0000\r\n\
             DTEND;TZID=Europe/Paris:{day}T{hour}3000\r\n\
             SUMMARY:{summary}\r\n{extra}END:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    };
    let series = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//pimalaya//io-gcal tests//EN\r\n\
         BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:20300101T000000Z\r\n\
         DTSTART;TZID=Europe/Paris:20300110T100000\r\n\
         DTEND;TZID=Europe/Paris:20300110T103000\r\n\
         RRULE:FREQ=WEEKLY;COUNT=4\r\nSUMMARY:{summary}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    );

    with_cleanup(
        &mut client,
        |client| {
            let written = GcalEvent::from_ical(series.as_bytes()).expect("the series projects");
            let master = retry("series import", || {
                client.app.gcal_event_import(
                    &mut client.session,
                    &id,
                    &written,
                    &Default::default(),
                )
            });
            let master_id = master.id.clone().expect("the series carries an id");

            let instance_of = |client: &mut Live, day: &str| {
                let params = GcalEventInstanceListParams {
                    time_min: Some("2030-01-01T00:00:00Z"),
                    time_max: Some("2030-02-01T00:00:00Z"),
                    ..Default::default()
                };
                let identity = format!("RECURRENCE-ID;TZID=Europe/Paris:{day}T100000\r\n");
                retry("series instances", || {
                    client.app.gcal_event_instance_list(
                        &mut client.session,
                        &id,
                        &master_id,
                        &params,
                    )
                })
                .items
                .into_iter()
                .find(|instance| instance.to_ical().contains(&identity))
                .unwrap_or_else(|| panic!("no instance on {day}"))
            };
            let read = |client: &mut Live| {
                let params = GcalEventListParams {
                    ical_uid: Some(&uid),
                    show_deleted: true,
                    ..Default::default()
                };
                let events = retry("series listing", || {
                    client
                        .app
                        .gcal_event_list(&mut client.session, &id, &params)
                })
                .items;
                let (masters, instances): (Vec<GcalEvent>, Vec<GcalEvent>) = events
                    .into_iter()
                    .partition(|event| event.recurring_event_id.is_none());
                let instances: Vec<&GcalEvent> = instances.iter().collect();
                masters[0].to_ical_series(&instances)
            };
            let replace = |client: &mut Live, document: &str, current: &GcalEvent| {
                let event = GcalEvent::from_ical(document.as_bytes())
                    .expect("the document projects")
                    .merge(current);
                let event_id = current.id.clone().expect("the event carries an id");
                retry("event update", || {
                    client.app.gcal_event_update(
                        &mut client.session,
                        &id,
                        &event_id,
                        &event,
                        &Default::default(),
                        current.etag.as_deref(),
                    )
                })
            };

            // Moved: the instance takes the override's times, and stays
            // the instance of its series.
            let target = instance_of(client, "20300117");
            let moved = replace(client, &occurrence("20300117", "12", &summary, ""), &target);
            assert_eq!(
                moved.recurring_event_id.as_deref(),
                Some(master_id.as_str())
            );

            // Deleted: the instance goes, cancelled.
            let target = instance_of(client, "20300124");
            let target_id = target.id.clone().expect("the instance carries an id");
            retry("instance delete", || {
                client.app.gcal_event_delete(
                    &mut client.session,
                    &id,
                    &target_id,
                    None,
                    target.etag.as_deref(),
                )
            });

            let document = read(client);
            for expected in [
                "RECURRENCE-ID;TZID=Europe/Paris:20300117T100000\r\n",
                "DTSTART;TZID=Europe/Paris:20300117T120000\r\n",
                "RECURRENCE-ID;TZID=Europe/Paris:20300124T100000\r\n",
                "STATUS:CANCELLED\r\n",
            ] {
                assert!(
                    document.contains(expected),
                    "missing `{expected}`:\n{document}"
                );
            }

            // Reverted: the series' own times, back on the exception.
            let exception = instance_of(client, "20300117");
            replace(
                client,
                &occurrence("20300117", "10", &summary, ""),
                &exception,
            );

            // The series and one occurrence, in one push: the master
            // replaced, then the instance.
            let renamed = format!("{summary} renamed");
            let master = retry("series get", || {
                client
                    .app
                    .gcal_event_get(&mut client.session, &id, &master_id, None, None)
            });
            replace(
                client,
                &series.replace(&format!("SUMMARY:{summary}"), &format!("SUMMARY:{renamed}")),
                &master,
            );
            let target = instance_of(client, "20300131");
            replace(
                client,
                &occurrence("20300131", "10", &renamed, "LOCATION:Room 3\r\n"),
                &target,
            );

            let document = read(client);
            assert!(
                !document.contains("DTSTART;TZID=Europe/Paris:20300117T120000\r\n"),
                "the revert reaches Google:\n{document}"
            );
            assert!(
                document.contains(&format!("SUMMARY:{renamed}\r\n")),
                "the series edit reaches Google:\n{document}"
            );
            assert!(
                document.contains("LOCATION:Room 3\r\n"),
                "the occurrence edit reaches Google:\n{document}"
            );
            assert!(
                document.contains("STATUS:CANCELLED\r\n"),
                "the deletion stands:\n{document}"
            );
        },
        |client| {
            if let Err(err) = client.app.gcal_calendar_delete(&mut client.session, &id) {
                report_leftover("calendar", &id, &err);
            }
        },
    );
}

/// A series written with an EXDATE and an override through
/// `GcalEventSeries`: the master imported, then the override merged onto
/// the instance it replaces, the series reading back with both.
#[cfg(feature = "ical")]
#[test]
#[ignore = "requires GCAL_ACCESS_TOKEN env var and --ignored"]
fn ical_series_with_its_instances() {
    use io_gcal::v3::rest::events::ical::GcalEventSeries;

    let mut client = connect(Principal::ServiceAccount);
    let summary = format!("io-gcal-test-{}", unix_millis());
    let uid = format!("{summary}@pimalaya.org");
    let id = calendar_create(&mut client, &summary);

    let document = series_document(&uid, &summary);

    with_cleanup(
        &mut client,
        |client| {
            let series =
                GcalEventSeries::from_ical(document.as_bytes()).expect("the series projects");
            assert!(series.left_out.is_empty(), "{:?}", series.left_out);
            assert_eq!(series.instances.len(), 1, "{:?}", series.instances);

            let master = retry("series import", || {
                client.app.gcal_event_import(
                    &mut client.session,
                    &id,
                    &series.master,
                    &Default::default(),
                )
            });
            let master_id = master.id.clone().expect("the series carries an id");

            for instance in &series.instances {
                let (time_min, time_max) = instance.instance_window().expect("a window");
                let params = GcalEventInstanceListParams {
                    time_min: Some(&time_min),
                    time_max: Some(&time_max),
                    ..Default::default()
                };
                let current = retry("instances in the window of an override", || {
                    client.app.gcal_event_instance_list(
                        &mut client.session,
                        &id,
                        &master_id,
                        &params,
                    )
                })
                .items
                .into_iter()
                .find(|listed| instance.replaces(listed))
                .unwrap_or_else(|| panic!("no instance for {instance:?}"));

                let event = instance.clone().merge(&current);
                let event_id = current.id.clone().expect("the instance carries an id");
                retry("instance update", || {
                    client.app.gcal_event_update(
                        &mut client.session,
                        &id,
                        &event_id,
                        &event,
                        &Default::default(),
                        current.etag.as_deref(),
                    )
                });
            }

            let params = GcalEventListParams {
                ical_uid: Some(&uid),
                show_deleted: true,
                ..Default::default()
            };
            let events = retry("series listing", || {
                client
                    .app
                    .gcal_event_list(&mut client.session, &id, &params)
            })
            .items;
            let (masters, instances): (Vec<GcalEvent>, Vec<GcalEvent>) = events
                .into_iter()
                .partition(|event| event.recurring_event_id.is_none());
            let instances: Vec<&GcalEvent> = instances.iter().collect();
            let read = masters[0].to_ical_series(&instances);

            for expected in [
                "RECURRENCE-ID;TZID=Europe/Paris:20300117T100000\r\n",
                "DTSTART;TZID=Europe/Paris:20300117T120000\r\n",
            ] {
                assert!(read.contains(expected), "missing `{expected}`:\n{read}");
            }
            assert!(
                read.contains("20300124T100000"),
                "the EXDATE stands:\n{read}"
            );
        },
        |client| {
            if let Err(err) = client.app.gcal_calendar_delete(&mut client.session, &id) {
                report_leftover("calendar", &id, &err);
            }
        },
    );
}

/// Every capability of the io-pim binding, run through an endpoint as an
/// application runs them, in a calendar the run creates and deletes.
///
/// Needs the `pim` feature.
#[cfg(feature = "pim")]
#[test]
#[ignore = "requires GCAL_ACCESS_TOKEN env var and --ignored"]
fn pim() {
    let mut client = connect_pim(Principal::ServiceAccount);
    let summary = format!("io-gcal-test-{}", unix_millis());
    let params = PimCollectionCreateParams {
        id: None,
        name: &summary,
        description: Some("Created by a test"),
        color: None,
    };
    let id = pim_retry("calendar create", || {
        client.app.calendar_create(&mut client.backends, &params)
    })
    .id;
    let deleted = Cell::new(false);

    with_cleanup(
        &mut client,
        |client| {
            pim_calendar(client, &id, &summary);
            pim_events(client, &id, &summary);

            let params = PimCollectionDeleteParams { id: &id };
            pim_retry("calendar delete", || {
                client.app.calendar_delete(&mut client.backends, &params)
            });
            deleted.set(true);
        },
        |client| {
            if !deleted.get() {
                let params = PimCollectionDeleteParams { id: &id };
                let deleted = client.app.calendar_delete(&mut client.backends, &params);
                if let Err(err) = deleted {
                    report_leftover("calendar", &id, &err);
                }
            }

            client.app.close(&mut client.backends).expect("close");
        },
    );
}

/// Reads the account-wide resources: the colour palettes, the user
/// settings and the calendar list.
fn account_flow(client: &mut Live, principal: Principal) {
    let colors = retry("colors get", || {
        client.app.gcal_colors_get(&mut client.session)
    });
    assert!(!colors.event.is_empty(), "the event palette is never empty");
    assert!(
        !colors.calendar.is_empty(),
        "the calendar palette is never empty"
    );

    // NOTE: a human account always has settings and a primary
    // calendar; a service account starts with neither, so what is
    // asserted here is the shape of whatever comes back rather than its
    // presence. That a listing can be walked and an entry fetched by id
    // is covered against a calendar the run owns, in [`calendar`].
    match principal {
        Principal::ServiceAccount => settings(client),
        // NOTE: the delegation grants no `calendar.settings.readonly`.
        Principal::Delegated => (),
    }

    let calendars = retry("calendar list list", || {
        client
            .app
            .gcal_calendar_list_entry_list(&mut client.session, &Default::default())
    });
    assert!(
        calendars
            .items
            .iter()
            .all(|entry| entry.id.is_some() && entry.access_role.is_some()),
        "every calendar list entry carries an id and an access role"
    );
}

/// Lists the user settings and fetches the first one by id.
fn settings(client: &mut Live) {
    let settings = retry("settings list", || {
        client
            .app
            .gcal_setting_list(&mut client.session, &Default::default())
    });
    assert!(
        settings
            .items
            .iter()
            .all(|setting| setting.id.is_some() && setting.value.is_some()),
        "every setting carries an id and a value"
    );

    if let Some(listed) = settings.items.first() {
        let id = listed.id.as_deref().expect("the setting carries an id");
        let fetched = client
            .app
            .gcal_setting_get(&mut client.session, id)
            .expect("setting get");
        assert_eq!(fetched.value, listed.value, "setting get value mismatch");
    }

    let zone = retry("timezone setting get", || {
        client.app.gcal_setting_get(&mut client.session, "timezone")
    });
    assert_eq!(zone.id.as_deref(), Some("timezone"));
    assert!(zone.value.is_some(), "every account has a time zone");
}

/// Walks the CRUD surface on two throwaway secondary calendars: the
/// main one, and the destination of an event move.
fn calendar_flow(client: &mut Live, principal: Principal) {
    let summary = format!("io-gcal-test-{}", unix_millis());
    let id = calendar_create(client, &summary);

    with_cleanup(
        client,
        |client| {
            calendar_metadata(client, &id, &summary, principal);
            events(client, &id, &summary);

            let other = calendar_create(client, &format!("{summary}-other"));
            let deleted = Cell::new(false);

            with_cleanup(
                client,
                |client| {
                    event_move(client, &id, &other);
                    calendar_delete(client, &other);
                    deleted.set(true);
                },
                |client| {
                    if deleted.get() {
                        return;
                    }

                    if let Err(err) = client.app.gcal_calendar_delete(&mut client.session, &other) {
                        report_leftover("calendar", &other, &err);
                    }
                },
            );

            match principal {
                Principal::ServiceAccount => {
                    sharing(client, &id);
                    free_busy(client, &id);
                }
                // NOTE: the delegation grants neither `calendar.acls`
                // nor `calendar.freebusy`.
                Principal::Delegated => (),
            }
        },
        |client| {
            if let Err(err) = client.app.gcal_calendar_delete(&mut client.session, &id) {
                report_leftover("calendar", &id, &err);
            }
        },
    );
}

/// Deletes a calendar the run created as a step, then deletes it again,
/// which Google refuses with a 400 `badRequest`, or a 404 `notFound` (CI run
/// 51932773262 of 2026-12-26).
///
/// Not a get read as not found: right after the deletion Google still
/// answers a get with the whole calendar (CI run 49383717843 of
/// 2026-12-14, both principals).
fn calendar_delete(client: &mut Live, id: &str) {
    retry("calendar delete", || {
        client.app.gcal_calendar_delete(&mut client.session, id)
    });

    let err = client
        .app
        .gcal_calendar_delete(&mut client.session, id)
        .expect_err("a deleted calendar should not be deleted again");
    assert!(matches!(err.status(), Some(400 | 404)), "{err:?}");
    assert!(!err.is_retryable(), "{err:?}");
}

/// Creates a secondary calendar and returns its id.
fn calendar_create(client: &mut Live, summary: &str) -> String {
    let created = retry("calendar insert", || {
        client.app.gcal_calendar_insert(
            &mut client.session,
            &GcalCalendar {
                summary: Some(summary.to_owned()),
                time_zone: Some(String::from("Europe/Paris")),
                ..Default::default()
            },
        )
    });

    created.id.expect("the new calendar carries an id")
}

/// Reads back the calendar, patches then replaces it, and checks the
/// entry the creation added to the calendar list.
fn calendar_metadata(client: &mut Live, id: &str, summary: &str, principal: Principal) {
    let fetched = retry("calendar get", || {
        client.app.gcal_calendar_get(&mut client.session, id)
    });
    assert_eq!(fetched.summary.as_deref(), Some(summary));
    assert_eq!(fetched.time_zone.as_deref(), Some("Europe/Paris"));

    let patched = retry("calendar patch", || {
        client.app.gcal_calendar_patch(
            &mut client.session,
            id,
            &GcalCalendar {
                description: Some(String::from("patched by the io-gcal suite")),
                ..Default::default()
            },
        )
    });
    assert_eq!(
        patched.description.as_deref(),
        Some("patched by the io-gcal suite")
    );
    assert_eq!(
        patched.summary.as_deref(),
        Some(summary),
        "a patch leaves the fields it does not carry alone"
    );

    let updated = retry("calendar update", || {
        client.app.gcal_calendar_update(
            &mut client.session,
            id,
            &GcalCalendar {
                summary: Some(summary.to_owned()),
                time_zone: Some(String::from("Europe/Paris")),
                ..Default::default()
            },
        )
    });
    assert_eq!(updated.summary.as_deref(), Some(summary));
    assert_eq!(
        updated.description, None,
        "an update drops the fields it does not carry"
    );

    let entry = retry("calendar list entry get", || {
        client
            .app
            .gcal_calendar_list_entry_get(&mut client.session, id)
    });
    assert_eq!(entry.access_role, Some(GcalAccessRole::Owner));

    // NOTE: the delegation grants no `calendar.calendarlist`.
    if let Principal::Delegated = principal {
        return;
    }

    let renamed = retry("calendar list entry patch", || {
        client.app.gcal_calendar_list_entry_patch(
            &mut client.session,
            id,
            &GcalCalendarListEntry {
                summary_override: Some(String::from("io-gcal override")),
                ..Default::default()
            },
            None,
        )
    });
    assert_eq!(
        renamed.summary_override.as_deref(),
        Some("io-gcal override")
    );
}

/// Creates, imports, reads, writes, expands and deletes events, then
/// replays the listing incrementally to see the deletion reported.
fn events(client: &mut Live, calendar_id: &str, summary: &str) {
    let event = retry("event insert", || {
        client.app.gcal_event_insert(
            &mut client.session,
            calendar_id,
            &GcalEvent {
                summary: Some(String::from("io-gcal test event")),
                start: Some(timed("2030-01-06T10:00:00+01:00")),
                end: Some(timed("2030-01-06T11:00:00+01:00")),
                ..Default::default()
            },
            &Default::default(),
        )
    });
    let event_id = event.id.clone().expect("the new event carries an id");

    let fetched = retry("event get", || {
        client
            .app
            .gcal_event_get(&mut client.session, calendar_id, &event_id, None, None)
    });
    assert_eq!(fetched.summary.as_deref(), Some("io-gcal test event"));
    assert!(fetched.ical_uid.is_some(), "the API assigns an iCalUID");

    let patched = retry("event patch", || {
        client.app.gcal_event_patch(
            &mut client.session,
            calendar_id,
            &event_id,
            &GcalEvent {
                location: Some(String::from("Somewhere")),
                ..Default::default()
            },
            &Default::default(),
            // NOTE: guarded on the etag the read just returned, which
            // exercises the If-Match path against the live API.
            fetched.etag.as_deref(),
        )
    });
    assert_eq!(patched.location.as_deref(), Some("Somewhere"));
    assert_eq!(
        patched.summary.as_deref(),
        Some("io-gcal test event"),
        "a patch leaves the fields it does not carry alone"
    );

    let mut replacement = patched.clone();
    replacement.summary = Some(String::from("io-gcal test event renamed"));
    let updated = retry("event update", || {
        client.app.gcal_event_update(
            &mut client.session,
            calendar_id,
            &event_id,
            &replacement,
            &Default::default(),
            None,
        )
    });
    assert_eq!(
        updated.summary.as_deref(),
        Some("io-gcal test event renamed")
    );

    let err = client
        .app
        .gcal_event_update(
            &mut client.session,
            calendar_id,
            &event_id,
            &replacement,
            &Default::default(),
            patched.etag.as_deref(),
        )
        .expect_err("an update guarded by a stale etag should be refused");
    assert!(err.is_precondition_failed(), "{err:?}");
    assert!(!err.is_retryable(), "{err:?}");

    let err = client
        .app
        .gcal_event_get(
            &mut client.session,
            calendar_id,
            "iogcalmissing0",
            None,
            None,
        )
        .expect_err("an event id the calendar never held should not be found");
    assert!(err.is_not_found(), "{err:?}");
    assert!(!err.is_retryable(), "{err:?}");

    let ical_uid = format!("{summary}@pimalaya.org");
    let imported = retry("event import", || {
        client.app.gcal_event_import(
            &mut client.session,
            calendar_id,
            &GcalEvent {
                ical_uid: Some(ical_uid.clone()),
                summary: Some(String::from("io-gcal test import")),
                start: Some(timed("2030-01-07T10:00:00+01:00")),
                end: Some(timed("2030-01-07T11:00:00+01:00")),
                ..Default::default()
            },
            &Default::default(),
        )
    });
    assert_eq!(
        imported.ical_uid.as_deref(),
        Some(ical_uid.as_str()),
        "an import keeps the iCalUID it is given"
    );

    let series = retry("recurring event insert", || {
        client.app.gcal_event_insert(
            &mut client.session,
            calendar_id,
            &GcalEvent {
                summary: Some(String::from("io-gcal test series")),
                // NOTE: a timed recurring event needs its start and end
                // anchored in a named time zone, since that is what the
                // recurrence is expanded in; a UTC offset alone is
                // rejected.
                start: Some(timed_in("2030-02-04T10:00:00+01:00", "Europe/Paris")),
                end: Some(timed_in("2030-02-04T10:30:00+01:00", "Europe/Paris")),
                recurrence: vec![String::from("RRULE:FREQ=WEEKLY;COUNT=3")],
                ..Default::default()
            },
            &Default::default(),
        )
    });
    let series_id = series.id.clone().expect("the new series carries an id");

    let instances = retry("event instances", || {
        client.app.gcal_event_instance_list(
            &mut client.session,
            calendar_id,
            &series_id,
            &GcalEventInstanceListParams::default(),
        )
    });
    assert_eq!(instances.items.len(), 3, "COUNT=3 expands to three");

    let quick = retry("event quick add", || {
        client.app.gcal_event_quick_add(
            &mut client.session,
            calendar_id,
            "io-gcal quick event on 2030-03-05 10am",
            None,
        )
    });
    assert!(quick.id.is_some());

    let baseline = retry("events list", || {
        client.app.gcal_event_list(
            &mut client.session,
            calendar_id,
            &GcalEventListParams {
                single_events: true,
                max_results: Some(50),
                ..Default::default()
            },
        )
    });
    assert!(
        baseline.items.len() >= 5,
        "got {} events",
        baseline.items.len()
    );
    let sync_token = baseline
        .next_sync_token
        .clone()
        .expect("the last page carries a sync token");

    retry("event delete", || {
        client
            .app
            .gcal_event_delete(&mut client.session, calendar_id, &event_id, None, None)
    });

    let changed = retry("incremental events list", || {
        client.app.gcal_event_list(
            &mut client.session,
            calendar_id,
            &GcalEventListParams {
                single_events: true,
                sync_token: Some(&sync_token),
                ..Default::default()
            },
        )
    });
    let deleted = changed
        .items
        .iter()
        .find(|event| event.id.as_deref() == Some(event_id.as_str()))
        .expect("the incremental listing reports the deleted event");
    assert_eq!(deleted.status, Some(GcalEventStatus::Cancelled));

    let err = client
        .app
        .gcal_event_list(
            &mut client.session,
            calendar_id,
            &GcalEventListParams {
                sync_token: Some("io-gcal-garbage"),
                ..Default::default()
            },
        )
        .expect_err("a garbage sync token should be refused");
    let status = err.status().expect("a refusal carries its status");
    assert!(matches!(status, 400 | 410), "{err:?}");
    assert_eq!(err.is_sync_token_expired(), status == 410, "{err:?}");
    assert!(!err.is_retryable(), "{err:?}");
}

/// Moves an event from one calendar the run owns to the other.
fn event_move(client: &mut Live, from: &str, to: &str) {
    let event = retry("event insert", || {
        client.app.gcal_event_insert(
            &mut client.session,
            from,
            &GcalEvent {
                summary: Some(String::from("io-gcal test move")),
                start: Some(timed("2030-01-08T10:00:00+01:00")),
                end: Some(timed("2030-01-08T11:00:00+01:00")),
                ..Default::default()
            },
            &Default::default(),
        )
    });
    let event_id = event.id.clone().expect("the new event carries an id");

    let moved = retry("event move", || {
        client
            .app
            .gcal_event_move(&mut client.session, from, &event_id, to, None)
    });
    assert_eq!(moved.id.as_deref(), Some(event_id.as_str()));

    let fetched = retry("event get in the destination", || {
        client
            .app
            .gcal_event_get(&mut client.session, to, &event_id, None, None)
    });
    assert_eq!(fetched.summary.as_deref(), Some("io-gcal test move"));
}

/// Adds a calendar the principal owns to its calendar list, where it
/// already sits, replaces the entry, then fails to remove it.
fn calendar_list(client: &mut Live, calendar_id: &str) {
    let inserted = retry("calendar list entry insert", || {
        client.app.gcal_calendar_list_entry_insert(
            &mut client.session,
            &GcalCalendarListEntry {
                id: Some(calendar_id.to_owned()),
                ..Default::default()
            },
            None,
        )
    });
    assert_eq!(inserted.id.as_deref(), Some(calendar_id));
    assert_eq!(inserted.access_role, Some(GcalAccessRole::Owner));

    let updated = retry("calendar list entry update", || {
        client.app.gcal_calendar_list_entry_update(
            &mut client.session,
            calendar_id,
            &GcalCalendarListEntry {
                summary_override: Some(String::from("io-gcal replaced")),
                ..Default::default()
            },
            None,
        )
    });
    assert_eq!(
        updated.summary_override.as_deref(),
        Some("io-gcal replaced")
    );

    let refused = retry("calendar list entry delete", || {
        match client
            .app
            .gcal_calendar_list_entry_delete(&mut client.session, calendar_id)
        {
            Ok(_) => panic!("a data owner removed its own calendar from its list"),
            Err(err) if rate_limited(&err) => Err(err),
            Err(err) => Ok(err),
        }
    });
    assert!(
        refused
            .api()
            .is_some_and(|api| api.has_reason("cannotUnsubscribeFromOwnedCalendar")),
        "got: {refused:?}"
    );
}

/// Reads the access control list, adds a rule, rewrites it, then
/// removes it.
fn sharing(client: &mut Live, calendar_id: &str) {
    let acl = retry("acl list", || {
        client
            .app
            .gcal_acl_rule_list(&mut client.session, calendar_id, &Default::default())
    });
    assert!(
        acl.items
            .iter()
            .any(|rule| rule.role == Some(GcalAccessRole::Owner)),
        "the owner rule always exists"
    );

    let rule = GcalAclRule {
        role: Some(GcalAccessRole::Reader),
        scope: Some(GcalAclScope {
            scope_type: Some(GcalAclScopeType::Default),
            value: None,
        }),
        ..Default::default()
    };
    let created = retry("acl rule insert", || {
        client
            .app
            .gcal_acl_rule_insert(&mut client.session, calendar_id, &rule, Some(false))
    });
    let rule_id = created.id.clone().expect("the new rule carries an id");

    let fetched = retry("acl rule get", || {
        client
            .app
            .gcal_acl_rule_get(&mut client.session, calendar_id, &rule_id)
    });
    assert_eq!(fetched.role, Some(GcalAccessRole::Reader));

    let patched = retry("acl rule patch", || {
        client.app.gcal_acl_rule_patch(
            &mut client.session,
            calendar_id,
            &rule_id,
            &GcalAclRule {
                role: Some(GcalAccessRole::FreeBusyReader),
                ..Default::default()
            },
            Some(false),
        )
    });
    assert_eq!(patched.role, Some(GcalAccessRole::FreeBusyReader));

    let updated = retry("acl rule update", || {
        client.app.gcal_acl_rule_update(
            &mut client.session,
            calendar_id,
            &rule_id,
            &rule,
            Some(false),
        )
    });
    assert_eq!(updated.role, Some(GcalAccessRole::Reader));

    retry("acl rule delete", || {
        client
            .app
            .gcal_acl_rule_delete(&mut client.session, calendar_id, &rule_id)
    });
    let rules = retry("acl rules list", || {
        client
            .app
            .gcal_acl_rule_list(&mut client.session, calendar_id, &Default::default())
    });
    assert!(
        rules
            .items
            .iter()
            .all(|rule| rule.id.as_deref() != Some(rule_id.as_str())),
        "a deleted rule should leave the listing"
    );
}

/// Asks for the busy periods of the calendar the run created.
fn free_busy(client: &mut Live, calendar_id: &str) {
    let request = GcalFreeBusyRequest {
        time_min: Some(String::from("2030-02-01T00:00:00Z")),
        time_max: Some(String::from("2030-03-01T00:00:00Z")),
        items: vec![GcalFreeBusyRequestItem {
            id: Some(String::from(calendar_id)),
        }],
        ..Default::default()
    };

    let response = retry("free/busy query", || {
        client
            .app
            .gcal_free_busy_query(&mut client.session, &request)
    });
    let calendar = response
        .calendars
        .get(calendar_id)
        .expect("the answer covers the queried calendar");
    assert!(calendar.errors.is_empty(), "got: {:?}", calendar.errors);
    assert!(
        !calendar.busy.is_empty(),
        "the recurring series busies three slots in February"
    );
}

// --- utils ---------------------------------------------------------------

/// A VCALENDAR whose VEVENT touches every property the projection
/// manages, plus one it stashes.
#[cfg(feature = "ical")]
fn ical_document(uid: &str, summary: &str, location: bool) -> String {
    let mut lines = vec![
        String::from("BEGIN:VCALENDAR"),
        String::from("VERSION:2.0"),
        String::from("PRODID:-//pimalaya//io-gcal tests//EN"),
        String::from("BEGIN:VEVENT"),
        format!("UID:{uid}"),
        String::from("DTSTAMP:20300101T000000Z"),
        String::from("DTSTART;TZID=Europe/Paris:20300110T100000"),
        String::from("DTEND;TZID=Europe/Paris:20300110T110000"),
        String::from("RRULE:FREQ=WEEKLY;COUNT=2"),
        format!("SUMMARY:{summary}"),
        String::from("DESCRIPTION:written by the io-gcal suite"),
        String::from("TRANSP:TRANSPARENT"),
        String::from("CLASS:PRIVATE"),
        String::from("X-PIMALAYA-TEST:kept verbatim"),
    ];

    if location {
        lines.push(String::from("LOCATION:Paris"));
    }

    lines.extend([
        String::from("BEGIN:VALARM"),
        String::from("ACTION:DISPLAY"),
        String::from("DESCRIPTION:reminder"),
        String::from("TRIGGER:-PT15M"),
        String::from("END:VALARM"),
        String::from("END:VEVENT"),
        String::from("END:VCALENDAR"),
        String::new(),
    ]);

    lines.join("\r\n")
}

/// Asserts that the event read back projects like the one written, on
/// every field the projection manages.
#[cfg(feature = "ical")]
fn assert_same_projection(
    written: &GcalEvent,
    read: &GcalEvent,
    written_doc: &str,
    read_doc: &str,
) {
    let context = format!("written:\n{written_doc}\nread:\n{read_doc}");

    assert_eq!(read.ical_uid, written.ical_uid, "UID altered\n{context}");
    assert_eq!(read.summary, written.summary, "SUMMARY altered\n{context}");
    assert_eq!(
        read.description, written.description,
        "DESCRIPTION altered\n{context}"
    );
    assert_eq!(
        read.location, written.location,
        "LOCATION altered\n{context}"
    );
    assert_eq!(read.start, written.start, "DTSTART altered\n{context}");
    assert_eq!(read.end, written.end, "DTEND altered\n{context}");
    assert_eq!(
        read.recurrence, written.recurrence,
        "RRULE altered\n{context}"
    );
    assert_eq!(
        read.transparency, written.transparency,
        "TRANSP altered\n{context}"
    );
    assert_eq!(
        read.visibility, written.visibility,
        "CLASS altered\n{context}"
    );
    assert_eq!(
        read.reminders, written.reminders,
        "VALARM altered\n{context}"
    );
    assert_eq!(
        read.extended_properties, written.extended_properties,
        "stash altered\n{context}"
    );
}

/// Whom the run acts as.
#[derive(Clone, Copy)]
enum Principal {
    /// The service account itself, on the calendars it owns.
    ServiceAccount,
    /// The Workspace user the service account acts for.
    Delegated,
}

/// Builds the catalogue and the session out of the environment token.
fn connect(principal: Principal) -> Live {
    let mut app = catalogue();
    let token = token(&mut app, principal);
    let session = GcalSession::new(SecretString::from(format!("Bearer {token}")));

    Live { app, session }
}

/// Builds the catalogue and the endpoint of the account, its secret the
/// environment token.
#[cfg(feature = "pim")]
fn connect_pim(principal: Principal) -> PimLive {
    let mut app = catalogue();
    let secret = Secret::Raw(SecretString::from(token(&mut app, principal)));
    let account = GcalPimConfig {
        alpn: vec![String::from("http/1.1")],
        profile: Default::default(),
    };
    let mut backends = PimBackends::new();
    backends.push("gcal", PimEndpoint::new(account, Some(secret)));

    PimLive { app, backends }
}

/// The catalogue, each socket operation bounded by [`TIMEOUT`].
fn catalogue() -> App<'static> {
    env_logger::try_init().ok();

    let view = NetView {
        connect_timeout: Some(TIMEOUT),
        read_timeout: Some(TIMEOUT),
        write_timeout: Some(TIMEOUT),
        ..NetView::default()
    };

    App::new(&Config(Arc::new(view)))
}

/// The bearer token the run authenticates with.
///
/// `GCAL_ACCESS_TOKEN` short-circuits everything when it is set, for
/// the token you minted by hand. Otherwise a service account key, held
/// inline in `GCAL_SERVICE_ACCOUNT_KEY` or at the path
/// `GCAL_SERVICE_ACCOUNT_KEY_FILE`, is traded for a fresh token, acting
/// as `GCAL_SERVICE_ACCOUNT_SUBJECT` for a delegated principal.
fn token(app: &mut App, principal: Principal) -> String {
    if let Ok(token) = env::var("GCAL_ACCESS_TOKEN") {
        return token;
    }

    let Some(key) = service_account_key() else {
        panic!(
            "set GCAL_ACCESS_TOKEN, or GCAL_SERVICE_ACCOUNT_KEY / \
             GCAL_SERVICE_ACCOUNT_KEY_FILE to mint one"
        );
    };

    match principal {
        Principal::ServiceAccount => mint_token(app, &key, None, &[CALENDAR_SCOPE]),
        Principal::Delegated => mint_token(app, &key, Some(subject()), DELEGATED_SCOPES),
    }
}

/// The Workspace user a delegated principal acts as.
fn subject() -> String {
    env::var("GCAL_SERVICE_ACCOUNT_SUBJECT").unwrap_or_else(|_| String::from(DEFAULT_SUBJECT))
}

/// The service account key, inline or read from its path, unless
/// `GCAL_ACCESS_TOKEN` takes precedence.
fn service_account_key() -> Option<String> {
    if env::var("GCAL_ACCESS_TOKEN").is_ok() {
        return None;
    }

    if let Some(key) = env::var("GCAL_SERVICE_ACCOUNT_KEY")
        .ok()
        .filter(|key| !key.is_empty())
    {
        return Some(key);
    }

    let path = env::var("GCAL_SERVICE_ACCOUNT_KEY_FILE").ok()?;
    let key = fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("cannot read the service account key at {path}: {err}"));

    Some(key)
}

/// The subset of a service account key file the JWT bearer grant needs.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
struct ServiceAccountKey {
    client_email: String,
    private_key: String,
    #[serde(default = "default_token_uri")]
    token_uri: String,
}

fn default_token_uri() -> String {
    String::from("https://oauth2.googleapis.com/token")
}

/// Signs a JWT bearer assertion with the service account key and trades
/// it for an access token (RFC 7523 section 2.1), acting as `subject`
/// when one is given and as the service account itself otherwise.
///
/// This is the grant that needs no human: the assertion *is* the
/// authorization, so there is no consent screen and no refresh token to
/// keep alive. The scopes ride in the claims, which is Google's
/// deviation from the RFC, and io-oauth models it: the token endpoint
/// reads them from there rather than from the request body.
///
/// `iat` and `exp` come from the clock here, through the session; the
/// coroutines underneath stay clock-free.
fn mint_token(
    app: &mut App,
    key: &str,
    subject: Option<String>,
    scopes: &[&'static str],
) -> String {
    let key: ServiceAccountKey =
        serde_json::from_str(key).expect("the service account key is valid JSON");

    let signer = Oauth20JwtBearerKey::from_pkcs8_pem(&key.private_key)
        .expect("the service account key holds a PKCS#8 private key");

    let token_uri: Url = key.token_uri.parse().expect("the token URI is a valid URL");

    let mut session = Oauth20Session::new(token_uri, key.client_email.as_str());

    let claims = Oauth20JwtBearerClaims {
        iss: key.client_email.as_str().into(),
        sub: subject.map(Cow::from),
        scope: scopes.iter().copied().map(Cow::from).collect(),
        ..Default::default()
    };

    let assertion = session
        .jwt_bearer_assertion_sign(&signer, claims, None, Duration::from_secs(600))
        .expect("sign the assertion");

    let params = Oauth20JwtBearerGrantRequestParams {
        assertion,
        scope: Default::default(),
    };

    let response = app
        .oauth20_jwt_bearer_grant_request(&mut session, params)
        .expect("trade the assertion for an access token");

    match response {
        Ok(granted) => granted.access_token.expose_secret().to_owned(),
        Err(err) => panic!("the token endpoint refused the assertion: {err:?}"),
    }
}

/// Renames the calendar `id`, clears its description and sets its colour,
/// each read back from the calendar list; its colour is never cleared.
#[cfg(feature = "pim")]
fn pim_calendar(client: &mut PimLive, id: &str, summary: &str) {
    let PimLive { app, backends } = client;
    let name = format!("{summary}-renamed");
    let mut params = PimCollectionUpdateParams {
        id,
        name: Some(&name),
        description: Some(None),
        color: Some(Some("#0088aa")),
    };
    pim_fresh("calendar update", || app.calendar_update(backends, &params));

    let listed = pim_retry("calendar list", || {
        app.calendar_list(backends, &PimCollectionListParams)
    });
    let calendars = listed.collections;
    let calendar = calendars.iter().find(|calendar| calendar.id == id);
    let calendar = calendar.expect("the calendar created is listed");
    assert_eq!(calendar.name, name);
    assert_eq!(calendar.description, None);
    assert_eq!(calendar.color.as_deref(), Some("#0088aa"));
    assert!(!calendar.default);

    params.color = Some(None);
    let cleared = app.calendar_update(backends, &params);
    let cleared = cleared.expect_err("a colour cleared");
    assert!(
        cleared.text.contains("always carry a colour"),
        "{cleared:?}"
    );
}

/// Adds a series with its occurrences and an event to the calendar `id`,
/// lists them by kind, page, window and `UID`, then updates and deletes
/// the event, a stale version refused.
#[cfg(feature = "pim")]
fn pim_events(client: &mut PimLive, id: &str, summary: &str) {
    let series_uid = format!("{summary}-series@pimalaya.org");
    let series = series_document(&series_uid, summary);
    let series_id = pim_add(client, id, &series).expect("add the series");
    let uid = format!("{summary}@pimalaya.org");
    let document = ical_document(&uid, summary, true);
    let event_id = pim_add(client, id, &document).expect("add the event");

    let again = pim_add(client, id, &document).expect_err("a UID added twice");
    assert_eq!(again.code.name(), "item-duplicate", "{again:?}");

    let page = |skip, take| PimEventScope::Page { skip, take };
    let (whole, more) = pim_list(client, id, None, page(0, None));
    assert!(!more);
    assert_eq!(whole.len(), 2, "a series is one item: {whole:?}");
    let (first, more) = pim_list(client, id, None, page(0, Some(1)));
    assert!(more);
    let (last, more) = pim_list(client, id, None, page(1, Some(1)));
    assert!(!more);
    assert_eq!(whole, [first, last].concat());
    let todo = Some(PimComponentKind::Todo);
    assert!(pim_list(client, id, todo, page(0, None)).0.is_empty());

    let window = |start: &str, end: &str| {
        PimEventScope::Window(PimEventWindow {
            start: Some(start.parse().unwrap()),
            end: Some(end.parse().unwrap()),
            zone: None,
        })
    };
    let event = Some(PimComponentKind::Event);
    let first_week = window("2030-01-10T00:00:00Z", "2030-01-11T00:00:00Z");
    let (items, _) = pim_list(client, id, event, first_week);
    assert!(items.iter().any(|item| item.id == series_id), "{items:?}");
    let before = window("2029-01-10T00:00:00Z", "2029-01-11T00:00:00Z");
    assert!(pim_list(client, id, event, before).0.is_empty());

    let (items, _) = pim_list(client, id, event, PimEventScope::Uid(&series_uid));
    assert_eq!(items.len(), 1, "{items:?}");
    let read = pim_get(client, id, &series_id).expect("get the series");
    for item in [&items[0], &read] {
        assert_eq!(item.id, series_id);
        let ical = str::from_utf8(item.contents.as_deref().unwrap()).unwrap();
        for expected in [
            "RECURRENCE-ID;TZID=Europe/Paris:20300117T100000\r\n",
            "DTSTART;TZID=Europe/Paris:20300117T120000\r\n",
            "20300124T100000",
        ] {
            assert!(ical.contains(expected), "missing `{expected}`:\n{ical}");
        }
    }

    let read = pim_get(client, id, &event_id).expect("get the event");
    let stale = read.etag.expect("the event carries an etag");
    let renamed = ical_document(&uid, &format!("{summary}-renamed"), false);
    let params = PimEventUpdateParams {
        item: PimItemUpdateParams {
            collection: id,
            id: &event_id,
            contents: renamed.as_bytes(),
            if_match: Some(&stale),
            read: None,
        },
        send_updates: None,
    };
    let PimLive { app, backends } = client;
    pim_retry("event update", || app.event_update(backends, &params));
    let refused = app.event_update(backends, &params);
    let refused = refused.expect_err("an update naming a stale version");
    assert_eq!(refused.code.name(), "precondition-failed", "{refused:?}");

    let mut params = PimEventDeleteParams {
        item: PimItemDeleteParams {
            collection: id,
            id: &event_id,
            if_match: Some(&stale),
        },
        send_updates: None,
    };
    let refused = app.event_delete(backends, &params);
    let refused = refused.expect_err("a deletion naming a stale version");
    assert_eq!(refused.code.name(), "precondition-failed", "{refused:?}");
    params.item.if_match = None;
    pim_retry("event delete", || app.event_delete(backends, &params));

    let gone = pim_get(client, id, &event_id).expect_err("a deleted event");
    assert_eq!(gone.code.name(), "event-not-found", "{gone:?}");
}

/// Adds `ical` to `calendar` and gives its id, everything in it held.
#[cfg(feature = "pim")]
fn pim_add(client: &mut PimLive, calendar: &str, ical: &str) -> Result<String, PimError> {
    let params = PimEventAddParams {
        item: PimItemAddParams {
            collection: calendar,
            contents: ical.as_bytes(),
        },
        name: None,
        send_updates: None,
    };
    let added = pim_try("event add", || {
        client.app.event_add(&mut client.backends, &params)
    })?;
    assert!(added.notes.is_empty(), "{:?}", added.notes);
    Ok(added.id)
}

/// The items of `calendar` of `kind` in `scope`, and whether others follow.
#[cfg(feature = "pim")]
fn pim_list(
    client: &mut PimLive,
    calendar: &str,
    kind: Option<PimComponentKind>,
    scope: PimEventScope<'_>,
) -> (Vec<PimItem>, bool) {
    let params = PimEventListParams {
        calendar,
        kind,
        scope,
    };
    let listed = pim_retry("event list", || {
        client.app.event_list(&mut client.backends, &params)
    });
    assert!(listed.errors.is_empty(), "{:?}", listed.errors);
    (listed.items, listed.more)
}

#[cfg(feature = "pim")]
fn pim_get(client: &mut PimLive, calendar: &str, id: &str) -> Result<PimItem, PimError> {
    let params = PimItemGetParams {
        collection: calendar,
        id,
    };
    let read = pim_try("event get", || {
        client.app.event_get(&mut client.backends, &params)
    })?;
    Ok(read.item)
}

/// [`pim_try`], panicking with `what` on a failure.
#[cfg(feature = "pim")]
fn pim_retry<T>(what: &str, call: impl FnMut() -> Result<T, PimError>) -> T {
    pim_try(what, call).unwrap_or_else(|err| panic!("{what}: {err:?}"))
}

/// [`pim_retry`] for the first call on a calendar just created, whose id
/// Google may answer with a 404 for some seconds after it gave it.
#[cfg(feature = "pim")]
fn pim_fresh<T>(what: &str, mut call: impl FnMut() -> Result<T, PimError>) -> T {
    let unknown = |err: &PimError| {
        let origin = err.origin.as_ref()?.downcast_ref::<GcalSendError>()?;
        (origin.status() == Some(404)).then_some(())
    };

    for _ in 0..15 {
        match pim_try(what, &mut call) {
            Err(err) if unknown(&err).is_some() => {
                eprintln!("{what}: calendar not known yet");
                thread::sleep(Duration::from_secs(2));
            }
            result => return result.unwrap_or_else(|err| panic!("{what}: {err:?}")),
        }
    }

    pim_retry(what, call)
}

/// Runs `call`, retrying with exponential backoff while the binding codes
/// its failure a rate limit, as [`retry`] does.
#[cfg(feature = "pim")]
fn pim_try<T>(what: &str, mut call: impl FnMut() -> Result<T, PimError>) -> Result<T, PimError> {
    let mut delay = Duration::from_secs(2);

    for _ in 1..6 {
        match call() {
            Err(err) if matches!(err.code, PimErrorCode::RateLimited) => {
                eprintln!("{what}: rate limited, retrying in {delay:?}");
                thread::sleep(delay);
                delay *= 2;
            }
            result => return result,
        }
    }

    call()
}

/// A weekly series cancelling its third occurrence and moving its second.
#[cfg(feature = "ical")]
fn series_document(uid: &str, summary: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//pimalaya//io-gcal tests//EN\r\n\
         BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:20300101T000000Z\r\n\
         DTSTART;TZID=Europe/Paris:20300110T100000\r\n\
         DTEND;TZID=Europe/Paris:20300110T103000\r\n\
         RRULE:FREQ=WEEKLY;COUNT=4\r\nEXDATE;TZID=Europe/Paris:20300124T100000\r\n\
         SUMMARY:{summary}\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:20300101T000000Z\r\n\
         RECURRENCE-ID;TZID=Europe/Paris:20300117T100000\r\n\
         DTSTART;TZID=Europe/Paris:20300117T120000\r\n\
         DTEND;TZID=Europe/Paris:20300117T123000\r\n\
         SUMMARY:{summary}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    )
}

/// A timed event boundary at the given RFC 3339 timestamp.
fn timed(date_time: &str) -> GcalEventDateTime {
    GcalEventDateTime {
        date_time: Some(String::from(date_time)),
        ..Default::default()
    }
}

/// A timed event boundary anchored in a named time zone, as a
/// recurring event requires.
fn timed_in(date_time: &str, time_zone: &str) -> GcalEventDateTime {
    GcalEventDateTime {
        time_zone: Some(String::from(time_zone)),
        ..timed(date_time)
    }
}

/// Milliseconds since the Unix epoch, to mint a unique calendar name
/// per run.
fn unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

/// Runs `body`, then `cleanup` whichever way `body` went, and only then
/// re-raises a panic `body` may have raised.
///
/// These flows run against a real account. Every step panics on
/// failure, so a teardown written as the last statements of the flow is
/// skipped the moment anything goes wrong, and each failed run leaves a
/// calendar behind for good. Whatever a run created has to be torn down
/// on the failing path too, which is the one where it matters.
fn with_cleanup<L, B, C>(client: &mut L, body: B, cleanup: C)
where
    B: FnOnce(&mut L),
    C: FnOnce(&mut L),
{
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| body(client)));

    if panic::catch_unwind(AssertUnwindSafe(|| cleanup(client))).is_err() {
        eprintln!("WARNING: cleanup itself failed, the account may hold leftovers");
    }

    if let Err(payload) = outcome {
        panic::resume_unwind(payload);
    }
}

/// Reports a failed teardown without panicking, naming what was left
/// behind so it can be removed by hand.
fn report_leftover(what: &str, id: &str, err: &dyn Debug) {
    eprintln!("WARNING: could not clean up {what} `{id}`, remove it by hand: {err:?}");
}

/// Runs `call`, retrying with exponential backoff while Google answers
/// that a rate limit is exceeded, and panics with `what` otherwise.
///
/// Calendar signals a quota burst with a 403 rather than a 429, which
/// [`GcalSendError::is_retryable`] does not count, and asks for an
/// exponential backoff. A run issues dozens of writes on one principal
/// within seconds, enough to trip the per-user limit.
///
/// [`GcalSendError::is_retryable`]: io_gcal::v3::send::GcalSendError::is_retryable
fn retry<T>(what: &str, mut call: impl FnMut() -> Result<T, GcalSendError>) -> T {
    let mut delay = Duration::from_secs(2);

    for attempt in 1..=6 {
        match call() {
            Ok(out) => return out,
            Err(err) if attempt < 6 && rate_limited(&err) => {
                eprintln!("{what}: rate limited, retrying in {delay:?}");
                thread::sleep(delay);
                delay *= 2;
            }
            Err(err) => panic!("{what}: {err:?}"),
        }
    }

    unreachable!("the last attempt either returns or panics")
}

/// Whether Google refused the call for a rate limit: a transient status,
/// or the 403 Calendar answers a quota burst with.
fn rate_limited(err: &GcalSendError) -> bool {
    err.is_retryable()
        || (err.status() == Some(403) && {
            let message = err.to_string().to_lowercase();
            message.contains("rate limit") || message.contains("usage limits")
        })
}
