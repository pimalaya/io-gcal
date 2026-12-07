//! # Access control rules
//!
//! Offline coverage of the access control rules (`acl`): the seven
//! methods, their query parameters and the rule representation.

mod scripted;

use io_gcal::v3::rest::{
    acl::{
        GcalAccessRole, GcalAclRule, GcalAclScope, GcalAclScopeType,
        delete::gcal_acl_rule_delete,
        get::gcal_acl_rule_get,
        insert::gcal_acl_rule_insert,
        list::{GcalAclRuleListParams, gcal_acl_rule_list},
        patch::gcal_acl_rule_patch,
        update::gcal_acl_rule_update,
        watch::gcal_acl_rule_watch,
    },
    channels::{GcalChannel, GcalChannelType},
};

use crate::scripted::*;

const RULE: &str = r#"{"kind":"calendar#aclRule","etag":"\"tag-1\"","id":"user:jane@example.org","role":"writer","scope":{"type":"user","value":"jane@example.org"}}"#;

fn rule() -> GcalAclRule {
    GcalAclRule {
        role: Some(GcalAccessRole::Reader),
        scope: Some(GcalAclScope {
            scope_type: Some(GcalAclScopeType::User),
            value: Some(String::from("jane@example.org")),
        }),
        ..Default::default()
    }
}

#[test]
fn lists_the_rules_of_a_calendar() {
    let body = format!(
        r#"{{"kind":"calendar#acl","etag":"\"col\"","items":[{RULE}],"nextSyncToken":"sync-1"}}"#
    );
    let params = GcalAclRuleListParams {
        max_results: Some(10),
        show_deleted: true,
        page_token: Some("page-2"),
        sync_token: Some("sync-0"),
    };
    let (request, ret) = exchange(
        gcal_acl_rule_list(IO, &auth(), "primary", &params),
        &json_response("200 OK", &body),
    );
    let out = ret.unwrap();

    assert_eq!(out.items.len(), 1);
    assert_eq!(out.items[0].role, Some(GcalAccessRole::Writer));
    assert_eq!(
        out.items[0]
            .scope
            .as_ref()
            .and_then(|scope| scope.value.as_deref()),
        Some("jane@example.org")
    );
    assert_eq!(out.next_sync_token.as_deref(), Some("sync-1"));

    assert!(
        request_line(&request).starts_with("GET /calendar/v3/calendars/primary/acl?"),
        "got: {request}"
    );
    assert_query(&request, "maxResults=10");
    assert_query(&request, "showDeleted=true");
    assert_query(&request, "pageToken=page-2");
    assert_query(&request, "syncToken=sync-0");
}

#[test]
fn lists_the_rules_without_any_parameter() {
    let (request, ret) = exchange(
        gcal_acl_rule_list(IO, &auth(), "primary", &Default::default()),
        &json_response("200 OK", "{}"),
    );
    let out = ret.unwrap();

    assert!(out.items.is_empty());

    assert_eq!(
        request_line(&request),
        "GET /calendar/v3/calendars/primary/acl"
    );
    // NOTE: a false flag stays off the wire entirely rather than being
    // sent as `showDeleted=false`, which some methods reject.
    assert_no_query(&request, "showDeleted");
}

#[test]
fn escapes_the_calendar_id_of_a_listing() {
    let (request, ret) = exchange(
        gcal_acl_rule_list(
            IO,
            &auth(),
            "team@group.calendar.google.com",
            &Default::default(),
        ),
        &json_response("200 OK", "{}"),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "GET /calendar/v3/calendars/team@group.calendar.google.com/acl"
    );
}

#[test]
fn gets_a_rule() {
    let (request, ret) = exchange(
        gcal_acl_rule_get(IO, &auth(), "primary", "user:jane@example.org"),
        &json_response("200 OK", RULE),
    );
    let out = ret.unwrap();

    assert_eq!(out.id.as_deref(), Some("user:jane@example.org"));
    assert_eq!(out.etag.as_deref(), Some("\"tag-1\""));

    assert_eq!(
        request_line(&request),
        "GET /calendar/v3/calendars/primary/acl/user:jane@example.org"
    );
}

#[test]
fn inserts_a_rule() {
    let (request, ret) = exchange(
        gcal_acl_rule_insert(IO, &auth(), "primary", &rule(), None),
        &json_response("200 OK", RULE),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "POST /calendar/v3/calendars/primary/acl"
    );
    assert!(
        request.contains("Content-Type: application/json"),
        "got: {request}"
    );
    assert_eq!(
        request_body(&request),
        r#"{"scope":{"type":"user","value":"jane@example.org"},"role":"reader"}"#
    );
}

#[test]
fn inserts_a_rule_without_notifying_the_grantee() {
    let (request, ret) = exchange(
        gcal_acl_rule_insert(IO, &auth(), "primary", &rule(), Some(false)),
        &json_response("200 OK", RULE),
    );

    ret.unwrap();

    assert_query(&request, "sendNotifications=false");
}

#[test]
fn updates_a_rule() {
    let (request, ret) = exchange(
        gcal_acl_rule_update(
            IO,
            &auth(),
            "primary",
            "user:jane@example.org",
            &rule(),
            Some(true),
        ),
        &json_response("200 OK", RULE),
    );

    ret.unwrap();

    assert!(
        request_line(&request)
            .starts_with("PUT /calendar/v3/calendars/primary/acl/user:jane@example.org?"),
        "got: {request}"
    );
    assert_query(&request, "sendNotifications=true");
}

#[test]
fn patches_a_rule() {
    let patch = GcalAclRule {
        role: Some(GcalAccessRole::FreeBusyReader),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_acl_rule_patch(
            IO,
            &auth(),
            "primary",
            "user:jane@example.org",
            &patch,
            None,
        ),
        &json_response("200 OK", RULE),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "PATCH /calendar/v3/calendars/primary/acl/user:jane@example.org"
    );
    // NOTE: a patch only carries what it changes, so the untouched
    // scope must not appear in the body.
    assert_eq!(request_body(&request), r#"{"role":"freeBusyReader"}"#);
}

#[test]
fn patches_a_rule_notifying_the_grantee() {
    let (request, ret) = exchange(
        gcal_acl_rule_patch(
            IO,
            &auth(),
            "primary",
            "user:jane@example.org",
            &rule(),
            Some(true),
        ),
        &json_response("200 OK", RULE),
    );

    ret.unwrap();

    assert_query(&request, "sendNotifications=true");
}

#[test]
fn deletes_a_rule() {
    let (request, ret) = exchange(
        gcal_acl_rule_delete(IO, &auth(), "primary", "user:jane@example.org"),
        &empty_response("204 No Content"),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "DELETE /calendar/v3/calendars/primary/acl/user:jane@example.org"
    );
}

#[test]
fn watches_the_rules_of_a_calendar() {
    let channel = GcalChannel {
        id: Some(String::from("chan-1")),
        channel_type: Some(GcalChannelType::WebHook),
        address: Some(String::from("https://hook.example.org/gcal")),
        ..Default::default()
    };
    let params = GcalAclRuleListParams {
        max_results: Some(5),
        ..Default::default()
    };
    let response = json_response(
        "200 OK",
        r#"{"kind":"api#channel","id":"chan-1","resourceId":"res-1","expiration":"1780000000000"}"#,
    );
    let (request, ret) = exchange(
        gcal_acl_rule_watch(IO, &auth(), "primary", &channel, &params),
        &response,
    );
    let out = ret.unwrap();

    assert_eq!(out.resource_id.as_deref(), Some("res-1"));
    assert_eq!(out.expiration.as_deref(), Some("1780000000000"));

    assert!(
        request_line(&request).starts_with("POST /calendar/v3/calendars/primary/acl/watch?"),
        "got: {request}"
    );
    assert_query(&request, "maxResults=5");
    assert!(
        request_body(&request).contains(r#""type":"web_hook""#),
        "got: {request}"
    );
}

#[test]
fn spells_out_every_access_role() {
    let roles = [
        ("none", GcalAccessRole::None),
        ("freeBusyReader", GcalAccessRole::FreeBusyReader),
        ("reader", GcalAccessRole::Reader),
        (
            "writerWithoutPrivateAccess",
            GcalAccessRole::WriterWithoutPrivateAccess,
        ),
        ("writer", GcalAccessRole::Writer),
        ("owner", GcalAccessRole::Owner),
    ];

    for (wire, role) in roles {
        let json = format!(r#""{wire}""#);
        assert_eq!(serde_json::to_string(&role).unwrap(), json);
        assert_eq!(
            serde_json::from_str::<GcalAccessRole>(&json).unwrap(),
            role,
            "{wire}"
        );
    }
}

#[test]
fn spells_out_every_scope_type() {
    let types = [
        ("default", GcalAclScopeType::Default),
        ("user", GcalAclScopeType::User),
        ("group", GcalAclScopeType::Group),
        ("domain", GcalAclScopeType::Domain),
    ];

    for (wire, scope_type) in types {
        let json = format!(r#""{wire}""#);
        assert_eq!(serde_json::to_string(&scope_type).unwrap(), json);
        assert_eq!(
            serde_json::from_str::<GcalAclScopeType>(&json).unwrap(),
            scope_type,
            "{wire}"
        );
    }
}

#[test]
fn keeps_an_access_role_it_does_not_know() {
    assert_keeps_unknown::<GcalAccessRole>();
}

#[test]
fn keeps_a_scope_type_it_does_not_know() {
    assert_keeps_unknown::<GcalAclScopeType>();
}
