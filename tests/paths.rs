//! # Request paths
//!
//! Offline coverage of the request path: every coroutine taking an id
//! writes it as one encoded segment, and refuses an id that names no
//! segment.

mod scripted;

use core::future::Future;

use io_gcal::v3::{
    rest::{
        acl::{
            GcalAclRule, delete::gcal_acl_rule_delete, get::gcal_acl_rule_get,
            insert::gcal_acl_rule_insert, list::gcal_acl_rule_list, patch::gcal_acl_rule_patch,
            update::gcal_acl_rule_update, watch::gcal_acl_rule_watch,
        },
        calendar_list::{
            GcalCalendarListEntry, delete::gcal_calendar_list_entry_delete,
            get::gcal_calendar_list_entry_get, patch::gcal_calendar_list_entry_patch,
            update::gcal_calendar_list_entry_update,
        },
        calendars::{
            GcalCalendar, clear::gcal_calendar_clear, delete::gcal_calendar_delete,
            get::gcal_calendar_get, patch::gcal_calendar_patch,
            transfer_ownership::gcal_calendar_transfer_ownership, update::gcal_calendar_update,
        },
        channels::GcalChannel,
        events::{
            GcalEvent, GcalEventDateTime, delete::gcal_event_delete, get::gcal_event_get,
            import::gcal_event_import, insert::gcal_event_insert,
            instances::gcal_event_instance_list, list::gcal_event_list, r#move::gcal_event_move,
            patch::gcal_event_patch, quick_add::gcal_event_quick_add, update::gcal_event_update,
            watch::gcal_event_watch,
        },
        settings::get::gcal_setting_get,
    },
    send::GcalSendError,
};

use crate::scripted::*;

/// The path of the request a coroutine writes, after its method, or the
/// error it fails with before writing anything.
fn path<F, T>(coroutine: F) -> Result<String, GcalSendError>
where
    F: Future<Output = Result<T, GcalSendError>>,
{
    let (request, out) = exchange(coroutine, &json_response("200 OK", "{}"));

    if request.is_empty() {
        return Err(out.err().expect("a coroutine writing nothing fails"));
    }

    let line = request_line(&request);

    Ok(line.split('?').next().unwrap_or_default().to_string())
}

/// Every request whose path takes an id, as the template of its path
/// (`{c}` the calendar, `{i}` the other id) and the path it writes.
fn paths(calendar: &str, id: &str) -> Vec<(&'static str, Result<String, GcalSendError>)> {
    let auth = auth();
    let boundary = |stamp: &str| {
        Some(GcalEventDateTime {
            date_time: Some(String::from(stamp)),
            ..Default::default()
        })
    };
    let event = GcalEvent {
        ical_uid: Some(String::from("ev1@example.org")),
        start: boundary("2026-08-11T10:00:00Z"),
        end: boundary("2026-08-11T11:00:00Z"),
        ..Default::default()
    };
    let rule = GcalAclRule::default();
    let entry = GcalCalendarListEntry::default();
    let channel = GcalChannel::default();
    let resource = GcalCalendar::default();

    vec![
        (
            "GET /calendar/v3/calendars/{c}/acl",
            path(gcal_acl_rule_list(IO, &auth, calendar, &Default::default())),
        ),
        (
            "POST /calendar/v3/calendars/{c}/acl",
            path(gcal_acl_rule_insert(IO, &auth, calendar, &rule, None)),
        ),
        (
            "POST /calendar/v3/calendars/{c}/acl/watch",
            path(gcal_acl_rule_watch(
                IO,
                &auth,
                calendar,
                &channel,
                &Default::default(),
            )),
        ),
        (
            "GET /calendar/v3/calendars/{c}/acl/{i}",
            path(gcal_acl_rule_get(IO, &auth, calendar, id)),
        ),
        (
            "PUT /calendar/v3/calendars/{c}/acl/{i}",
            path(gcal_acl_rule_update(IO, &auth, calendar, id, &rule, None)),
        ),
        (
            "PATCH /calendar/v3/calendars/{c}/acl/{i}",
            path(gcal_acl_rule_patch(IO, &auth, calendar, id, &rule, None)),
        ),
        (
            "DELETE /calendar/v3/calendars/{c}/acl/{i}",
            path(gcal_acl_rule_delete(IO, &auth, calendar, id)),
        ),
        (
            "GET /calendar/v3/users/me/calendarList/{c}",
            path(gcal_calendar_list_entry_get(IO, &auth, calendar)),
        ),
        (
            "PUT /calendar/v3/users/me/calendarList/{c}",
            path(gcal_calendar_list_entry_update(
                IO, &auth, calendar, &entry, None,
            )),
        ),
        (
            "PATCH /calendar/v3/users/me/calendarList/{c}",
            path(gcal_calendar_list_entry_patch(
                IO, &auth, calendar, &entry, None,
            )),
        ),
        (
            "DELETE /calendar/v3/users/me/calendarList/{c}",
            path(gcal_calendar_list_entry_delete(IO, &auth, calendar)),
        ),
        (
            "GET /calendar/v3/calendars/{c}",
            path(gcal_calendar_get(IO, &auth, calendar)),
        ),
        (
            "PUT /calendar/v3/calendars/{c}",
            path(gcal_calendar_update(IO, &auth, calendar, &resource)),
        ),
        (
            "PATCH /calendar/v3/calendars/{c}",
            path(gcal_calendar_patch(IO, &auth, calendar, &resource)),
        ),
        (
            "DELETE /calendar/v3/calendars/{c}",
            path(gcal_calendar_delete(IO, &auth, calendar)),
        ),
        (
            "POST /calendar/v3/calendars/{c}/clear",
            path(gcal_calendar_clear(IO, &auth, calendar)),
        ),
        (
            "POST /calendar/v3/calendars/{c}/transferOwnership",
            path(gcal_calendar_transfer_ownership(
                IO,
                &auth,
                calendar,
                "new@example.org",
                false,
            )),
        ),
        (
            "GET /calendar/v3/calendars/{c}/events",
            path(gcal_event_list(IO, &auth, calendar, &Default::default())),
        ),
        (
            "POST /calendar/v3/calendars/{c}/events",
            path(gcal_event_insert(
                IO,
                &auth,
                calendar,
                &event,
                &Default::default(),
            )),
        ),
        (
            "POST /calendar/v3/calendars/{c}/events/import",
            path(gcal_event_import(
                IO,
                &auth,
                calendar,
                &event,
                &Default::default(),
            )),
        ),
        (
            "POST /calendar/v3/calendars/{c}/events/quickAdd",
            path(gcal_event_quick_add(IO, &auth, calendar, "Lunch", None)),
        ),
        (
            "POST /calendar/v3/calendars/{c}/events/watch",
            path(gcal_event_watch(
                IO,
                &auth,
                calendar,
                &channel,
                &Default::default(),
            )),
        ),
        (
            "GET /calendar/v3/calendars/{c}/events/{i}",
            path(gcal_event_get(IO, &auth, calendar, id, None, None)),
        ),
        (
            "PUT /calendar/v3/calendars/{c}/events/{i}",
            path(gcal_event_update(
                IO,
                &auth,
                calendar,
                id,
                &event,
                &Default::default(),
                None,
            )),
        ),
        (
            "PATCH /calendar/v3/calendars/{c}/events/{i}",
            path(gcal_event_patch(
                IO,
                &auth,
                calendar,
                id,
                &event,
                &Default::default(),
                None,
            )),
        ),
        (
            "DELETE /calendar/v3/calendars/{c}/events/{i}",
            path(gcal_event_delete(IO, &auth, calendar, id, None, None)),
        ),
        (
            "GET /calendar/v3/calendars/{c}/events/{i}/instances",
            path(gcal_event_instance_list(
                IO,
                &auth,
                calendar,
                id,
                &Default::default(),
            )),
        ),
        (
            "POST /calendar/v3/calendars/{c}/events/{i}/move",
            path(gcal_event_move(
                IO,
                &auth,
                calendar,
                id,
                "other@example.org",
                None,
            )),
        ),
        (
            "GET /calendar/v3/users/me/settings/{i}",
            path(gcal_setting_get(IO, &auth, id)),
        ),
    ]
}

#[test]
fn writes_every_id_as_one_encoded_segment() {
    // NOTE: the first is an id the provider mints for a subscribed
    // calendar, the second holds every separator of a URL.
    for (id, segment) in [
        (
            "en.usa#holiday@group.v.calendar.google.com",
            "en.usa%23holiday@group.v.calendar.google.com",
        ),
        ("../a/b?c#d %", "..%2Fa%2Fb%3Fc%23d%20%25"),
    ] {
        let paths = paths(id, id);
        assert_eq!(paths.len(), 29);

        for (template, path) in paths {
            let expected = template.replace("{c}", segment).replace("{i}", segment);
            assert_eq!(path.unwrap(), expected);
        }
    }
}

#[test]
fn refuses_an_id_that_names_no_segment() {
    for id in ["", ".", "..", "a\tb", "a\nb", "a\rb"] {
        for (calendar, other) in [(id, "ok"), ("ok", id)] {
            for (template, path) in paths(calendar, other) {
                let refused = template.contains("{c}") && calendar == id
                    || template.contains("{i}") && other == id;

                match path {
                    Err(GcalSendError::InvalidRequest(_)) if refused => {}
                    Ok(path) if !refused => {
                        assert_eq!(path, template.replace("{c}", "ok").replace("{i}", "ok"));
                    }
                    path => panic!("{id:?} in {template}: {path:?}"),
                }
            }
        }
    }
}
