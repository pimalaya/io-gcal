//! # Get the global colour palettes (`colors.get`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/colors/get>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::colors::GcalColors,
    send::{GcalSendError, gcal_api_url, gcal_request, gcal_send},
};

/// I/O-free coroutine getting the event and calendar colour palettes
/// (`colors.get`).
///
/// Sends the `colors.get` request.
pub async fn gcal_colors_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
) -> Result<GcalColors, GcalSendError> {
    debug!("prepare calendar colors retrieval");

    let url = gcal_api_url(&["colors"])?;
    let request = gcal_request(http_auth, "GET", url)?;

    let out = gcal_send(io, request).await?;

    debug!("colors retrieved");
    trace!("out: {out:?}");

    Ok(out)
}
