//! # Commands
//!
//! The session the commands are lent, driven by hand over io-net's
//! vocabulary: each yield answered in process, up to the first read, so
//! that what it connects with is read back without a network. Also the
//! bounds of the async commands and the failures of the coroutines as a
//! host reports them.

mod scripted;

use core::{future::Future, pin::pin};

use io_free::{
    buffer::{Handle, ReadBuffers},
    io::Io,
    pump::{Pump, PumpState},
    vocab::Yields,
};
use io_gcal::v3::{
    client::{GcalRunAsync, GcalSession},
    rest::{
        calendars::{clear::gcal_calendar_clear, get::gcal_calendar_get},
        colors::get::gcal_colors_get,
        events::{delete::gcal_event_delete, list::gcal_event_list},
    },
};
use io_http::{coroutine::HttpSendError, rfc9112::send::Http11SendError};
use io_net::{
    Net, NetClose, NetError, NetWrite, NetYield,
    connect::{NetConnect, NetProfile},
    tls::NetTlsUpgrade,
};

use crate::scripted::*;

/// Drives `coroutine` over io-net's vocabulary by hand, each connection
/// opening and each TLS upgrade and write succeeding, up to its first
/// read; gives the profile of each connection opened.
fn connects<F: Future>(coroutine: F) -> Vec<NetProfile> {
    let coroutine = pin!(coroutine);
    let mut pump = Pump::<Net, _, _>::new(coroutine, ReadBuffers::new(64, 64 * 1024));
    let mut profiles = Vec::new();

    loop {
        match pump.resume() {
            PumpState::Yielded { request, answer } => match request {
                NetYield::Connect(to) => {
                    let handle = Handle(profiles.len() as u32);
                    profiles.push(to.profile);
                    answer.reply(<Net as Yields<NetConnect>>::reply(Ok(handle)));
                }
                NetYield::TlsUpgrade(_) => {
                    answer.reply(<Net as Yields<NetTlsUpgrade>>::reply(Ok(())));
                }
                NetYield::Write(_) => {
                    answer.reply(<Net as Yields<NetWrite>>::reply(Ok(())));
                }
                NetYield::Close(_) => {
                    answer.reply(<Net as Yields<NetClose>>::reply(Ok(())));
                }
                NetYield::Read(_) => break profiles,
                _ => panic!("unexpected network request"),
            },
            PumpState::Complete(_) => break profiles,
        }
    }
}

/// Every request connects with the session's profile, whatever profile
/// its coroutine asked.
#[test]
fn a_command_connects_with_the_session_profile() {
    let mut session = GcalSession::new(auth());
    session.profile = NetProfile(3);
    let run = session.run(Io::<Net>::new(), async |http, auth| {
        gcal_colors_get(http, auth).await
    });

    assert_eq!(connects(run), [NetProfile(3)]);
}

/// The futures of the async commands move onto a spawned task, whatever
/// the catalogue they run on: checked when the test compiles, over any
/// runner, each future coerced to `dyn Send`.
#[test]
fn async_commands_are_send() {
    fn _check<R: GcalRunAsync>(app: &mut R, session: &mut GcalSession) {
        let send = |_: &dyn Send| {};
        let event = Default::default();
        let params = Default::default();
        let channel = Default::default();

        send(&app.gcal_calendar_list_entry_list(session, &Default::default()));
        send(&app.gcal_event_list(session, "primary", &Default::default()));
        send(&app.gcal_event_patch(session, "primary", "ev1", &event, &params, Some("\"e\"")));
        send(&app.gcal_event_watch(session, "primary", &Default::default(), &channel));
        send(&app.gcal_free_busy_query(session, &Default::default()));
    }
}

/// The same network failure reads the same whatever the coroutine, and a
/// failure of the Calendar API's own reads as none.
#[test]
fn http_send_error_tells_the_network_from_a_refusal() {
    let auth = auth();

    let connect = fail(HttpSendError::Connect(NetError::TimedOut));
    let params = Default::default();
    let list = gcal_event_list(IO, &auth, "primary", &params);
    let err = script(list, vec![connect]).output.unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Connect(_))),
        "{err:?}"
    );

    let lost = fail(HttpSendError::Net(NetError::Eof));
    let delete = gcal_event_delete(IO, &auth, "primary", "ev1", None, None);
    let err = script(delete, vec![lost]).output.unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Net(_))),
        "{err:?}"
    );

    let cut = fail(HttpSendError::Send(Http11SendError::Eof));
    let clear = gcal_calendar_clear(IO, &auth, "primary");
    let err = script(clear, vec![cut]).output.unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Send(_))),
        "{err:?}"
    );

    let refused = fail(HttpSendError::UrlMissingHost);
    let get = gcal_calendar_get(IO, &auth, "primary");
    let err = script(get, vec![refused]).output.unwrap_err();
    assert!(err.http_send_error().is_none(), "{err:?}");

    let colors = gcal_colors_get(IO, &auth);
    let err = script(colors, vec![send(403, b"")]).output.unwrap_err();
    assert!(err.http_send_error().is_none(), "{err:?}");
    assert_eq!(err.status(), Some(403), "{err:?}");
}
