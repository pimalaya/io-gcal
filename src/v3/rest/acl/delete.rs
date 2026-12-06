//! Delete an access control rule (`acl.delete`).
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/acl/delete>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::send::{GcalNoResponse, GcalSendError, gcal_api_url, gcal_request, gcal_send};

/// I/O-free coroutine deleting an access control rule by id
/// (`acl.delete`).
///
/// Sends the `acl.delete` request for the given calendar and rule id.
///
/// A 404 or a 410 after a lost connection may answer the caller's own
/// deletion: io-http's layer resends a DELETE once on a new connection
/// when a reused one fails before any byte of the response, and a first
/// attempt that landed left nothing for the second to delete. Read the
/// rule again before concluding.
pub async fn gcal_acl_rule_delete<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    rule_id: &str,
) -> Result<GcalNoResponse, GcalSendError> {
    debug!("prepare calendar acl rule deletion");
    trace!("calendar_id: {calendar_id:?}");
    trace!("rule_id: {rule_id:?}");

    let url = gcal_api_url(&["calendars", calendar_id, "acl", rule_id])?;
    let request = gcal_request(http_auth, "DELETE", url)?;

    let out = gcal_send(io, request).await?;

    debug!("acl rule deleted");
    trace!("out: {out:?}");

    Ok(out)
}
