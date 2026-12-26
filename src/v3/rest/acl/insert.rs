//! # Create an access control rule (`acl.insert`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/acl/insert>

use alloc::string::ToString;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::acl::GcalAclRule,
    send::{GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// I/O-free coroutine creating an access control rule (`acl.insert`).
///
/// Sends the `acl.insert` request from the given rule.
///
/// `send_notifications` controls whether the grantee is notified by
/// email; leaving it unset lets the API apply its default, which is to
/// notify.
pub async fn gcal_acl_rule_insert<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    rule: &GcalAclRule,
    send_notifications: Option<bool>,
) -> Result<GcalAclRule, GcalSendError> {
    debug!("prepare calendar acl rule for creation");
    trace!("calendar_id: {calendar_id:?}");

    let mut url = gcal_api_url(&["calendars", calendar_id, "acl"])?;

    if let Some(send_notifications) = send_notifications {
        url.query_pairs_mut()
            .append_pair("sendNotifications", &send_notifications.to_string());
    }

    let request = gcal_request_json(http_auth, "POST", url, rule, None)?;

    let out = gcal_send(io, request).await?;

    debug!("acl rule created");
    trace!("out: {out:?}");

    Ok(out)
}
