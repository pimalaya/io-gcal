//! # Calendar list
//!
//! Offline coverage of the calendar list (`calendarList`): the seven
//! methods, the colour format switch and the entry representation.

mod scripted;

use io_gcal::v3::{
    rest::{
        acl::GcalAccessRole,
        calendar_list::{
            GcalCalendarListEntry, GcalCalendarNotification, GcalCalendarNotificationSettings,
            GcalCalendarNotificationType,
            delete::gcal_calendar_list_entry_delete,
            get::gcal_calendar_list_entry_get,
            insert::gcal_calendar_list_entry_insert,
            list::{GcalCalendarListEntryListParams, gcal_calendar_list_entry_list},
            patch::gcal_calendar_list_entry_patch,
            update::gcal_calendar_list_entry_update,
            watch::gcal_calendar_list_entry_watch,
        },
        channels::{GcalChannel, GcalChannelType},
        events::GcalEventReminderMethod,
    },
    send::GcalSendError,
};

use crate::scripted::*;

const ENTRY: &str = r##"{"kind":"calendar#calendarListEntry","id":"primary","summary":"Jane","accessRole":"owner","primary":true,"selected":true,"backgroundColor":"#0088aa","foregroundColor":"#ffffff","defaultReminders":[{"method":"popup","minutes":10}],"notificationSettings":{"notifications":[{"type":"eventCreation","method":"email"}]}}"##;

#[test]
fn lists_the_calendar_list() {
    let body =
        format!(r#"{{"kind":"calendar#calendarList","items":[{ENTRY}],"nextSyncToken":"s1"}}"#);
    let params = GcalCalendarListEntryListParams {
        max_results: Some(20),
        min_access_role: Some(GcalAccessRole::Writer),
        show_deleted: true,
        show_hidden: true,
        show_own_organization_only: true,
        page_token: Some("p1"),
        sync_token: Some("s0"),
    };
    let (request, ret) = exchange(
        gcal_calendar_list_entry_list(IO, &auth(), &params),
        &json_response("200 OK", &body),
    );
    let out = ret.unwrap();

    assert_eq!(out.items.len(), 1);
    assert_eq!(out.items[0].access_role, Some(GcalAccessRole::Owner));
    assert_eq!(
        out.items[0]
            .default_reminders
            .first()
            .and_then(|reminder| reminder.minutes),
        Some(10)
    );
    assert_eq!(
        out.items[0]
            .notification_settings
            .as_ref()
            .and_then(|settings| settings.notifications.first())
            .and_then(|notification| notification.notification_type.as_ref()),
        Some(&GcalCalendarNotificationType::EventCreation)
    );
    assert_eq!(out.next_sync_token.as_deref(), Some("s1"));

    assert!(
        request_line(&request).starts_with("GET /calendar/v3/users/me/calendarList?"),
        "got: {request}"
    );
    assert_query(&request, "maxResults=20");
    assert_query(&request, "minAccessRole=writer");
    assert_query(&request, "showDeleted=true");
    assert_query(&request, "showHidden=true");
    assert_query(&request, "showOwnOrganizationOnly=true");
    assert_query(&request, "pageToken=p1");
    assert_query(&request, "syncToken=s0");
}

#[test]
fn lists_the_calendar_list_without_any_parameter() {
    let (request, ret) = exchange(
        gcal_calendar_list_entry_list(IO, &auth(), &Default::default()),
        &json_response("200 OK", "{}"),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "GET /calendar/v3/users/me/calendarList"
    );
}

#[test]
fn reports_the_entries_an_incremental_listing_deleted() {
    let body = r#"{"items":[{"id":"gone@example.org","deleted":true}]}"#;
    let params = GcalCalendarListEntryListParams {
        sync_token: Some("s0"),
        ..Default::default()
    };
    let (_, ret) = exchange(
        gcal_calendar_list_entry_list(IO, &auth(), &params),
        &json_response("200 OK", body),
    );
    let out = ret.unwrap();

    assert_eq!(out.items[0].deleted, Some(true));
}

#[test]
fn gets_an_entry() {
    let (request, ret) = exchange(
        gcal_calendar_list_entry_get(IO, &auth(), "primary"),
        &json_response("200 OK", ENTRY),
    );
    let out = ret.unwrap();

    assert_eq!(out.primary, Some(true));
    assert_eq!(out.background_color.as_deref(), Some("#0088aa"));

    assert_eq!(
        request_line(&request),
        "GET /calendar/v3/users/me/calendarList/primary"
    );
}

#[test]
fn inserts_an_entry() {
    let entry = GcalCalendarListEntry {
        id: Some(String::from("cal-1@group.calendar.google.com")),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_calendar_list_entry_insert(IO, &auth(), &entry, None),
        &json_response("200 OK", ENTRY),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "POST /calendar/v3/users/me/calendarList"
    );
    assert_eq!(
        request_body(&request),
        r#"{"id":"cal-1@group.calendar.google.com"}"#
    );
}

#[test]
fn inserts_an_entry_with_explicit_colours() {
    let entry = GcalCalendarListEntry {
        id: Some(String::from("cal-1")),
        background_color: Some(String::from("#0088aa")),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_calendar_list_entry_insert(IO, &auth(), &entry, Some(true)),
        &json_response("200 OK", ENTRY),
    );

    ret.unwrap();

    assert_query(&request, "colorRgbFormat=true");
}

#[test]
fn refuses_an_entry_without_a_calendar_id() {
    for entry in [
        GcalCalendarListEntry::default(),
        GcalCalendarListEntry {
            id: Some(String::from("  ")),
            ..Default::default()
        },
    ] {
        let Some(Err(err)) = refused(gcal_calendar_list_entry_insert(IO, &auth(), &entry, None))
        else {
            panic!("expected an invalid request error");
        };

        assert!(
            matches!(err, GcalSendError::InvalidRequest(ref message) if message.contains("id")),
            "got: {err}"
        );
    }
}

#[test]
fn updates_an_entry() {
    let entry = GcalCalendarListEntry {
        summary_override: Some(String::from("My name for it")),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_calendar_list_entry_update(IO, &auth(), "cal-1", &entry, Some(false)),
        &json_response("200 OK", ENTRY),
    );

    ret.unwrap();

    assert!(
        request_line(&request).starts_with("PUT /calendar/v3/users/me/calendarList/cal-1?"),
        "got: {request}"
    );
    assert_query(&request, "colorRgbFormat=false");
    assert_eq!(
        request_body(&request),
        r#"{"summaryOverride":"My name for it"}"#
    );
}

#[test]
fn patches_an_entry() {
    let entry = GcalCalendarListEntry {
        hidden: Some(true),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_calendar_list_entry_patch(IO, &auth(), "cal-1", &entry, None),
        &json_response("200 OK", ENTRY),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "PATCH /calendar/v3/users/me/calendarList/cal-1"
    );
    assert_eq!(request_body(&request), r#"{"hidden":true}"#);
}

#[test]
fn patches_an_entry_with_explicit_colours() {
    let entry = GcalCalendarListEntry {
        foreground_color: Some(String::from("#ffffff")),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_calendar_list_entry_patch(IO, &auth(), "cal-1", &entry, Some(true)),
        &json_response("200 OK", ENTRY),
    );

    ret.unwrap();

    assert_query(&request, "colorRgbFormat=true");
}

#[test]
fn deletes_an_entry() {
    let (request, ret) = exchange(
        gcal_calendar_list_entry_delete(IO, &auth(), "cal-1"),
        &empty_response("204 No Content"),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "DELETE /calendar/v3/users/me/calendarList/cal-1"
    );
}

#[test]
fn watches_the_calendar_list() {
    let channel = GcalChannel {
        id: Some(String::from("chan-1")),
        channel_type: Some(GcalChannelType::WebHook),
        address: Some(String::from("https://hook.example.org/gcal")),
        ..Default::default()
    };
    let params = GcalCalendarListEntryListParams {
        show_hidden: true,
        ..Default::default()
    };
    let response = json_response("200 OK", r#"{"id":"chan-1","resourceId":"res-1"}"#);
    let (request, ret) = exchange(
        gcal_calendar_list_entry_watch(IO, &auth(), &channel, &params),
        &response,
    );

    ret.unwrap();

    assert!(
        request_line(&request).starts_with("POST /calendar/v3/users/me/calendarList/watch?"),
        "got: {request}"
    );
    assert_query(&request, "showHidden=true");
}

#[test]
fn round_trips_the_notification_settings_of_an_entry() {
    let entry = GcalCalendarListEntry {
        id: Some(String::from("cal-1")),
        notification_settings: Some(GcalCalendarNotificationSettings {
            notifications: vec![GcalCalendarNotification {
                notification_type: Some(GcalCalendarNotificationType::Agenda),
                method: Some(GcalEventReminderMethod::Email),
            }],
        }),
        ..Default::default()
    };

    let json = serde_json::to_string(&entry).unwrap();
    assert!(
        json.contains(r#""notifications":[{"type":"agenda","method":"email"}]"#),
        "got: {json}"
    );

    let reparsed: GcalCalendarListEntry = serde_json::from_str(&json).unwrap();
    assert_eq!(entry, reparsed);
}

#[test]
fn spells_out_every_notification_type() {
    let types = [
        ("eventCreation", GcalCalendarNotificationType::EventCreation),
        ("eventChange", GcalCalendarNotificationType::EventChange),
        (
            "eventCancellation",
            GcalCalendarNotificationType::EventCancellation,
        ),
        ("eventResponse", GcalCalendarNotificationType::EventResponse),
        ("agenda", GcalCalendarNotificationType::Agenda),
    ];

    for (wire, notification_type) in types {
        let json = format!(r#""{wire}""#);
        assert_eq!(serde_json::to_string(&notification_type).unwrap(), json);
        assert_eq!(
            serde_json::from_str::<GcalCalendarNotificationType>(&json).unwrap(),
            notification_type,
            "{wire}"
        );
    }
}

#[test]
fn keeps_a_notification_type_it_does_not_know() {
    assert_keeps_unknown::<GcalCalendarNotificationType>();
}

#[test]
fn lists_the_calendars_past_an_access_role_it_does_not_know() {
    let entry = r#"{"id":"new@group.calendar.google.com","accessRole":"somethingNew","notificationSettings":{"notifications":[{"type":"somethingNew","method":"somethingNew"}]}}"#;
    let body = format!(r#"{{"items":[{entry},{ENTRY}]}}"#);
    let (_, ret) = exchange(
        gcal_calendar_list_entry_list(IO, &auth(), &Default::default()),
        &json_response("200 OK", &body),
    );
    let out = ret.unwrap();

    assert_eq!(out.items.len(), 2);
    assert_eq!(out.items[1].access_role, Some(GcalAccessRole::Owner));
    assert_eq!(serde_json::to_string(&out.items[0]).unwrap(), entry);
}
