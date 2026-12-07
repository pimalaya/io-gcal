//! # Google Calendar client connect
//!
//! The part of a client no runtime changes: [`GcalClientOptions`], how
//! its connections are secured, reach the API and wait for the server. A
//! runtime builds its host from them, as
//! [`GcalClientStd::new`](crate::v3::client::std::GcalClientStd::new)
//! does.

use core::time::Duration;

use pimalaya_stream::{proxy::Proxy, tls::Tls};

/// The default read timeout, 60 s, as io-http's own.
pub const GCAL_READ_TIMEOUT: Duration = Duration::from_secs(60);

/// Optional settings of a client.
///
/// The default uses the TLS backend default, resolves the proxy from the
/// environment and waits [`GCAL_READ_TIMEOUT`] for a read.
#[derive(Clone, Debug)]
pub struct GcalClientOptions {
    /// How `https` connections are secured. A non-empty `tls.rustls.alpn`
    /// replaces the ALPN protocols offered; empty, the default, offers
    /// `http/1.1`.
    pub tls: Tls,
    /// How the connections reach the API: [`Proxy::System`] resolves it
    /// from the environment, [`Proxy::None`] connects directly.
    pub proxy: Proxy,
    /// How long a read waits for the server, `None` waiting for ever. It
    /// bounds the connect, the TLS handshake and each write too.
    pub read_timeout: Option<Duration>,
}

impl Default for GcalClientOptions {
    fn default() -> Self {
        Self {
            tls: Tls::default(),
            proxy: Proxy::default(),
            read_timeout: Some(GCAL_READ_TIMEOUT),
        }
    }
}
