//! # The exchange
//!
//! The transport every coroutine delegates to: the authorized request
//! builder, the JSON parsing, the error envelope, the redirect refusal and
//! the refusal of a request that would split.

mod scripted;

use core::time::Duration;

use io_gcal::v3::{
    rest::calendars::{delete::gcal_calendar_delete, get::gcal_calendar_get},
    send::{
        GcalApiError, GcalNoResponse, GcalSendError, gcal_api_url, gcal_request, gcal_request_with,
        gcal_send,
    },
};
use io_http::{
    coroutine::{HttpSendError, HttpYield},
    rfc9110::request::{HttpRequest, HttpRequestError},
    rfc9112::send::Http11SendError,
};
use io_net::connect::NetProfile;
use secrecy::SecretString;
use serde_json::Value;

use crate::scripted::*;

#[test]
fn surfaces_the_error_envelope() {
    let response = json_response(
        "403 Forbidden",
        r#"{"error":{"code":403,"message":"Insufficient Permission","errors":[]}}"#,
    );
    let (_, ret) = exchange(gcal_calendar_get(IO, &auth(), "primary"), &response);
    let Err(err) = ret else {
        panic!("expected an API error");
    };

    assert_eq!(err.status(), Some(403));
    assert!(err.to_string().contains("Insufficient Permission"));
    assert!(!err.is_retryable());
}

#[test]
fn prefers_the_envelope_status_over_the_http_one() {
    let response = json_response(
        "400 Bad Request",
        r#"{"error":{"code":410,"message":"Gone"}}"#,
    );
    let (_, ret) = exchange(gcal_calendar_get(IO, &auth(), "primary"), &response);
    let Err(err) = ret else {
        panic!("expected an API error");
    };

    assert_eq!(err.status(), Some(410));
    assert!(err.is_sync_token_expired());
}

#[test]
fn falls_back_to_the_raw_error_body() {
    let response = http_response("502 Bad Gateway", &[], "upstream exploded");
    let (_, ret) = exchange(gcal_calendar_get(IO, &auth(), "primary"), &response);
    let Err(err) = ret else {
        panic!("expected an API error");
    };

    assert_eq!(err.status(), Some(502));
    assert!(err.to_string().contains("upstream exploded"));
    assert!(err.is_retryable());
}

#[test]
fn reports_an_unparsable_success_body() {
    let response = json_response("200 OK", "{not json");
    let (_, ret) = exchange(gcal_calendar_get(IO, &auth(), "primary"), &response);
    let Err(err) = ret else {
        panic!("expected a parse error");
    };

    assert!(matches!(err, GcalSendError::ParseResponse(_)), "got: {err}");
}

/// A 5xx may follow a write that landed: only a safe method is worth
/// sending again on it, while a rate limit is worth it for any method.
#[test]
fn a_5xx_is_worth_sending_again_only_to_a_safe_method() {
    let unavailable = r#"{"error":{"code":503,"message":"backend error"}}"#;
    let unavailable = http_response("503 Service Unavailable", &[], unavailable);

    let (_, ret) = exchange(gcal_calendar_get(IO, &auth(), "primary"), &unavailable);
    let err = ret.unwrap_err();
    assert_eq!(err.api().unwrap().method, "GET");
    assert!(err.is_retryable());

    let (_, ret) = exchange(gcal_calendar_delete(IO, &auth(), "primary"), &unavailable);
    let err = ret.unwrap_err();
    assert_eq!(err.api().unwrap().method, "DELETE");
    assert!(!err.is_retryable());

    let throttled = r#"{"error":{"code":429,"message":"slow down","status":"RESOURCE_EXHAUSTED"}}"#;
    let throttled = http_response("429 Too Many Requests", &[], throttled);
    let (_, ret) = exchange(gcal_calendar_delete(IO, &auth(), "primary"), &throttled);
    assert!(ret.unwrap_err().is_retryable());

    let parsed = GcalApiError::parse(503, b"");
    assert!(parsed.method.is_empty());
    assert!(!parsed.is_retryable());
}

#[test]
fn flags_a_rate_limit_reason_as_retryable() {
    let err = api_error(
        "403 Forbidden",
        &[],
        r#"{"error":{"code":403,"message":"Rate Limit Exceeded","errors":[{"domain":"usageLimits","reason":"rateLimitExceeded","message":"Rate Limit Exceeded"}],"status":"PERMISSION_DENIED","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"RATE_LIMIT_EXCEEDED"}]}}"#,
    );
    let api = err.api().unwrap();

    assert_eq!(api.reasons, ["rateLimitExceeded"]);
    assert_eq!(api.google_status.as_deref(), Some("PERMISSION_DENIED"));
    assert_eq!(api.detail_reasons, ["RATE_LIMIT_EXCEEDED"]);
    assert!(api.has_reason("rateLimitExceeded"));
    assert!(err.is_rate_limited());
    assert!(err.is_retryable());
    assert!(err.to_string().contains("HTTP 403: Rate Limit Exceeded"));
}

#[test]
fn tells_a_deleted_resource_from_an_expired_sync_token() {
    let gone = |reason: &str| {
        let body = format!(
            r#"{{"error":{{"code":410,"message":"Gone","errors":[{{"domain":"global","reason":"{reason}","message":"Gone"}}]}}}}"#
        );
        api_error("410 Gone", &[], &body)
    };

    assert!(!gone("deleted").is_sync_token_expired());

    // NOTE: every other 410 reads as an expired token, a reason this
    // crate does not know and no reason at all included: a new baseline
    // loses nothing, a missed expiry stalls the sync for good.
    for reason in ["fullSyncRequired", "updatedMinTooLongAgo", "somethingNew"] {
        assert!(gone(reason).is_sync_token_expired(), "{reason}");
    }

    assert!(api_error("410 Gone", &[], "").is_sync_token_expired());
    assert!(!api_error("404 Not Found", &[], "").is_sync_token_expired());
}

#[test]
fn carries_the_delay_of_the_retry_after_header() {
    let err = api_error("429 Too Many Requests", &[("Retry-After", "120")], "busy");

    assert_eq!(err.retry_after(), Some(Duration::from_secs(120)));
}

#[test]
fn carries_the_delay_of_the_envelope() {
    let body = r#"{"error":{"code":429,"message":"busy","status":"RESOURCE_EXHAUSTED","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"RATE_LIMIT_EXCEEDED"},{"@type":"type.googleapis.com/google.rpc.RetryInfo","retryDelay":"1.5s"}]}}"#;
    let err = api_error("429 Too Many Requests", &[], body);

    assert_eq!(err.retry_after(), Some(Duration::from_millis(1500)));
    assert_eq!(err.api().unwrap().detail_reasons, ["RATE_LIMIT_EXCEEDED"]);

    // NOTE: the header wins over the envelope.
    let err = api_error("429 Too Many Requests", &[("Retry-After", "7")], body);
    assert_eq!(err.retry_after(), Some(Duration::from_secs(7)));
}

#[test]
fn reads_no_delay_out_of_a_date_or_a_malformed_value() {
    for value in ["Fri, 13 Nov 2026 12:00:00 GMT", "-5", "+5", "soon", ""] {
        let err = api_error("503 Service Unavailable", &[("Retry-After", value)], "");
        assert_eq!(err.retry_after(), None, "got a delay out of {value:?}");
    }

    let err = api_error("503 Service Unavailable", &[], "");
    assert_eq!(err.retry_after(), None);

    // NOTE: a delay of another shape must not cost the envelope.
    let body =
        r#"{"error":{"code":429,"message":"busy","details":[{"retryDelay":{"seconds":30}}]}}"#;
    let err = api_error("400 Bad Request", &[], body);
    assert_eq!(err.status(), Some(429));
    assert_eq!(err.retry_after(), None);
}

/// Runs an exchange answered by a non-2xx response and returns its
/// error.
fn api_error(status: &str, headers: &[(&str, &str)], body: &str) -> GcalSendError {
    let response = http_response(status, headers, body);
    let (_, ret) = exchange(gcal_calendar_get(IO, &auth(), "primary"), &response);

    match ret {
        Err(err) => err,
        Ok(_) => panic!("expected an API error"),
    }
}

fn get(path: &[&str]) -> HttpRequest {
    let auth = SecretString::from("Bearer fake-token");
    let url = gcal_api_url(path).unwrap();
    gcal_request(&auth, "GET", url).unwrap()
}

/// The request asked is the one built, with the default profile, the
/// host of its URL written by the host's serializer.
#[test]
fn request_is_asked_as_built() {
    let request = get(&["calendars", "primary"]);
    let run = script(gcal_send::<_, Value>(IO, request), vec![ok(b"{}")]);
    let wire = run.wire();

    assert!(
        wire.starts_with("GET /calendar/v3/calendars/primary HTTP/1.1\r\n"),
        "{wire}"
    );
    assert!(wire.contains("host: www.googleapis.com\r\n"), "{wire}");
    assert!(
        wire.contains("Authorization: Bearer fake-token\r\n"),
        "{wire}"
    );
    assert!(wire.contains("Accept: application/json\r\n"), "{wire}");

    let HttpYield::Send(params) = &run.asked[0] else {
        panic!("expected one HttpSend");
    };
    assert_eq!(params.profile, NetProfile::default());
}

#[test]
fn empty_success_body_reads_as_an_empty_object() {
    let request = get(&["calendars", "cal-1"]);
    let run = script(
        gcal_send::<_, GcalNoResponse>(IO, request),
        vec![send(204, b"")],
    );
    assert_eq!(run.output.unwrap(), GcalNoResponse);

    let request = get(&["calendars", "cal-1"]);
    let run = script(gcal_send::<_, Value>(IO, request), vec![send(200, b"")]);
    assert_eq!(run.output.unwrap(), serde_json::json!({}));
}

/// A redirect is a value, never followed nor handed to the host to
/// decide; neither its message nor its `Debug` holds the userinfo or
/// the query values of the URL it names.
#[test]
fn redirect_returns_unexpected_redirect() {
    let location = "https://alice:hunter2@other.example.com/calendar/?token=s3cr3t";
    let request = get(&["users", "me", "calendarList"]);
    let reply = send_with(302, &[("Location", location)]);
    let run = script(gcal_send::<_, Value>(IO, request), vec![reply]);

    assert!(run.decides().is_empty());

    let err = run.output.unwrap_err();
    let message = err.to_string();

    assert!(
        matches!(&err, GcalSendError::UnexpectedRedirect(url) if url.as_str() == location),
        "{err:?}"
    );
    assert!(!message.contains("hunter2"), "{message}");
    assert!(!message.contains("s3cr3t"), "{message}");
    let shown = "https://[REDACTED]@other.example.com/calendar/?token=[REDACTED]";
    assert!(message.ends_with(shown), "{message}");

    let debug = format!("{err:?}");
    assert!(!debug.contains("hunter2"), "{debug}");
    assert!(!debug.contains("s3cr3t"), "{debug}");
    assert!(debug.contains(shown), "{debug}");
}

/// A 3xx carrying no location reads as its status.
#[test]
fn redirect_without_location_returns_api_error() {
    let request = get(&["users", "me", "calendarList"]);
    let run = script(gcal_send::<_, Value>(IO, request), vec![send(302, b"")]);

    assert_eq!(run.output.unwrap_err().status(), Some(302));
}

#[test]
fn host_failure_returns_send_error() {
    let request = get(&["colors"]);
    let reply = fail(HttpSendError::Send(Http11SendError::Eof));
    let run = script(gcal_send::<_, Value>(IO, request), vec![reply]);

    assert!(matches!(
        run.output.unwrap_err(),
        GcalSendError::Send(HttpSendError::Send(Http11SendError::Eof))
    ));
}

/// A method that is not a token is refused by the host's serializer
/// and read as an invalid request, as one refused before it is asked.
#[test]
fn head_refused_by_the_host_is_an_invalid_request() {
    let auth = SecretString::from("Bearer fake-token");
    let url = gcal_api_url(&["colors"]).unwrap();
    let request = gcal_request_with(&auth, "GE T", url, None, Vec::new(), None).unwrap();
    let refusal = HttpRequestError::InvalidMethod("GE T".into());
    let reply = fail(HttpSendError::Send(Http11SendError::InvalidRequest(
        refusal,
    )));
    let run = script(gcal_send::<_, Value>(IO, request), vec![reply]);

    assert!(
        matches!(run.output, Err(GcalSendError::InvalidRequest(_))),
        "{:?}",
        run.output
    );
}
