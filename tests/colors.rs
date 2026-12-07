//! # Colour palettes
//!
//! Offline coverage of the colour palettes (`colors`).

mod scripted;

use io_gcal::v3::rest::colors::{GcalColors, get::gcal_colors_get};

use crate::scripted::*;

const COLORS: &str = r##"{"kind":"calendar#colors","updated":"2012-02-14T00:00:00.000Z","calendar":{"1":{"background":"#ac725e","foreground":"#1d1d1d"}},"event":{"1":{"background":"#a4bdfc","foreground":"#1d1d1d"},"2":{"background":"#7ae7bf","foreground":"#1d1d1d"}}}"##;

#[test]
fn gets_the_palettes() {
    let (request, ret) = exchange(
        gcal_colors_get(IO, &auth()),
        &json_response("200 OK", COLORS),
    );
    let out = ret.unwrap();

    assert_eq!(out.kind.as_deref(), Some("calendar#colors"));
    assert_eq!(out.event.len(), 2);
    assert_eq!(out.event["1"].background.as_deref(), Some("#a4bdfc"));
    assert_eq!(out.calendar["1"].foreground.as_deref(), Some("#1d1d1d"));

    assert_eq!(request_line(&request), "GET /calendar/v3/colors");
}

#[test]
fn parses_empty_palettes() {
    let colors: GcalColors = serde_json::from_str("{}").unwrap();

    assert!(colors.event.is_empty());
    assert!(colors.calendar.is_empty());
}
