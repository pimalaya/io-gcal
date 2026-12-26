//! # Transfer a calendar (`calendars.transferOwnership`)
//!
//! Transfer the data ownership of a calendar
//! (`calendars.transferOwnership`).
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/calendars/transferOwnership>

use alloc::{string::ToString, vec::Vec};

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::send::{GcalNoResponse, GcalSendError, gcal_api_url, gcal_request_with, gcal_send};

/// I/O-free coroutine handing the data ownership of a calendar to
/// another user (`calendars.transferOwnership`).
///
/// Sends the `calendars.transferOwnership` request for the given
/// calendar id and new data owner.
///
/// A calendar has a single data owner, distinct from the users holding
/// the owner role on it. `use_admin_access` runs the transfer with
/// domain administrator privileges, and is required by the API rather
/// than optional.
pub async fn gcal_calendar_transfer_ownership<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    new_data_owner: &str,
    use_admin_access: bool,
) -> Result<GcalNoResponse, GcalSendError> {
    debug!("prepare calendar ownership transfer");
    trace!("calendar_id: {calendar_id:?}");
    trace!("new_data_owner: {new_data_owner:?}");
    trace!("use_admin_access: {use_admin_access:?}");

    let mut url = gcal_api_url(&["calendars", calendar_id, "transferOwnership"])?;

    url.query_pairs_mut()
        .append_pair("newDataOwner", new_data_owner)
        .append_pair("useAdminAccess", &use_admin_access.to_string());

    let content_type = Some("application/json");
    let request = gcal_request_with(http_auth, "POST", url, content_type, Vec::new(), None)?;

    let out = gcal_send(io, request).await?;

    debug!("calendar ownership transferred");
    trace!("out: {out:?}");

    Ok(out)
}
