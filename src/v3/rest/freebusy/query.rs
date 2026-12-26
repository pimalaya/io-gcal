//! # Query the free/busy information (`freebusy.query`)
//!
//! Query the free/busy information of a set of calendars
//! (`freebusy.query`).
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/freebusy/query>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::freebusy::{GcalFreeBusyRequest, GcalFreeBusyResponse},
    send::{GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// I/O-free coroutine querying the free/busy information of a set of
/// calendars (`freebusy.query`).
///
/// Sends the `freebusy.query` request from the given query, whose
/// interval bounds and calendar list are all required: a query naming
/// no calendar is refused before anything is asked.
pub async fn gcal_free_busy_query<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    request: &GcalFreeBusyRequest,
) -> Result<GcalFreeBusyResponse, GcalSendError> {
    debug!("prepare calendar free/busy query");

    if request.items.is_empty() {
        let err =
            GcalSendError::InvalidRequest("Free/busy query needs at least one calendar".into());
        return Err(err);
    }

    let url = gcal_api_url(&["freeBusy"])?;
    let request = gcal_request_json(http_auth, "POST", url, request, None)?;

    let out = gcal_send(io, request).await?;

    debug!("free/busy queried");
    trace!("out: {out:?}");

    Ok(out)
}
