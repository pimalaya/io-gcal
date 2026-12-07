//! # Google Calendar client error
//!
//! [`GcalClientError`], what every method of the client surfaces fails
//! with: a Calendar exchange, or the implementor's own transport.

use core::fmt;

use alloc::boxed::Box;

use io_http::coroutine::{HttpSendError, http_send_error};

use crate::v3::send::GcalSendError;

/// Errors returned by the client surfaces.
#[derive(Debug)]
pub enum GcalClientError {
    /// A Calendar exchange failed.
    Send(GcalSendError),
    /// The implementor's own transport failed.
    ///
    /// [`GcalClientStd`] answers its network failures to the
    /// coroutine, so they come back in its error; this variant is for
    /// failures outside any coroutine, such as a JNI upcall or a
    /// runtime-specific socket error.
    ///
    /// [`GcalClientStd`]: crate::v3::client::std::GcalClientStd
    Transport(Box<dyn core::error::Error + Send + Sync>),
}

impl GcalClientError {
    /// The HTTP exchange failure this error comes from, if any, whatever
    /// the method: the connection could not be opened
    /// ([`HttpSendError::Connect`], no byte of the request written), was
    /// lost or interrupted once the exchange started
    /// ([`HttpSendError::Net`]), or the response could not be read
    /// ([`HttpSendError::Send`]).
    ///
    /// `None` for a failure of the Calendar API's own: a status, a
    /// redirect, a response that does not parse, an argument refused;
    /// and `None` for a request refused before any byte of it was sent
    /// ([`HttpSendError::is_refused`]), which fails the same way when
    /// sent again.
    ///
    /// It walks the source chain with io-http's [`http_send_error`], so
    /// that a caller tells a network failure from a refusal without
    /// matching every method's error.
    pub fn http_send_error(&self) -> Option<&HttpSendError> {
        match self {
            Self::Transport(err) => http_send_error(err.as_ref()),
            err => http_send_error(err),
        }
    }
}

impl fmt::Display for GcalClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send(err) => fmt::Display::fmt(err, f),
            Self::Transport(err) => fmt::Display::fmt(err, f),
        }
    }
}

impl core::error::Error for GcalClientError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Send(err) => err.source(),
            Self::Transport(err) => err.source(),
        }
    }
}

impl From<GcalSendError> for GcalClientError {
    fn from(err: GcalSendError) -> Self {
        Self::Send(err)
    }
}
