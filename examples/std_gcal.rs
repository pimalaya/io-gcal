//! # Std client
//!
//! Full std client: list the upcoming events of the primary calendar.
//!
//! Lists the events of the primary calendar with recurring series
//! expanded into instances, and prints each one; the client opens its
//! connection to the Calendar API as the request needs it. Needs an
//! OAuth 2.0 access token with the calendar.readonly scope, read from
//! the `GCAL_ACCESS_TOKEN` environment variable:
//!
//! ```sh
//! GCAL_ACCESS_TOKEN="<token>" cargo run --example std_gcal
//! ```
//!
//! The crate picks no TLS provider: this example takes rustls with ring
//! from pimalaya-stream, a dev dependency of the crate.

use std::env;

use io_gcal::v3::{
    client::{GcalClient, std::GcalClientStd},
    rest::events::list::GcalEventListParams,
};
use secrecy::SecretString;

fn main() {
    env_logger::try_init().ok();

    let token = env::var("GCAL_ACCESS_TOKEN").expect("GCAL_ACCESS_TOKEN not set");
    let http_auth = SecretString::from(format!("Bearer {token}"));

    let mut client = GcalClientStd::new(http_auth, Default::default());

    let params = GcalEventListParams {
        max_results: Some(10),
        single_events: true,
        ..Default::default()
    };

    let events = client.event_list("primary", &params).unwrap();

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
