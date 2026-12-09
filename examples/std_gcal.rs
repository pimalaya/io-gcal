//! # Std catalogue
//!
//! Std catalogue: list the upcoming events of the primary calendar.
//!
//! Lists the events of the primary calendar with recurring series
//! expanded into instances, and prints each one; the session opens its
//! connection to the Calendar API as the request needs it. Needs an
//! OAuth 2.0 access token with the calendar.readonly scope, read from
//! the `GCAL_ACCESS_TOKEN` environment variable:
//!
//! ```sh
//! GCAL_ACCESS_TOKEN="<token>" cargo run --example std_gcal
//! ```
//!
//! The crate picks no TLS provider: this example's catalogue takes
//! io-free-hosts' std net module with the provider its dev-dependency
//! enables (`rustls-ring`).

use std::{env, sync::Arc};

use io_free_hosts::net::view::NetView;
use io_gcal::v3::{
    client::{GcalRun, GcalSession},
    rest::events::list::GcalEventListParams,
};
use secrecy::SecretString;

io_free::app! {
    net: io_free_hosts::net::std;
    env: io_free_hosts::env::std;
}

/// The application's configuration: the net view alone, shared with the
/// net module.
struct Config(Arc<NetView>);

impl AsRef<Arc<NetView>> for Config {
    fn as_ref(&self) -> &Arc<NetView> {
        &self.0
    }
}

fn main() {
    env_logger::try_init().ok();

    let token = env::var("GCAL_ACCESS_TOKEN").expect("GCAL_ACCESS_TOKEN not set");
    let http_auth = SecretString::from(format!("Bearer {token}"));

    let config = Config(Arc::new(NetView::default()));
    let mut app = App::new(&config);
    let mut session = GcalSession::new(http_auth);

    let params = GcalEventListParams {
        max_results: Some(10),
        single_events: true,
        ..Default::default()
    };

    let events = app
        .gcal_event_list(&mut session, "primary", &params)
        .unwrap();

    for event in &events.items {
        let start = event
            .start
            .as_ref()
            .and_then(|start| start.date_time.as_deref().or(start.date.as_deref()))
            .unwrap_or("(no start)");

        println!(
            "{start}: {}",
            event.summary.as_deref().unwrap_or("(no title)")
        );
    }
}
