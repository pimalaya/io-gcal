use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use ical::{
    recur::instant::IcalRecurTimeline,
    tree::cst::{IcalCst, IcalItem},
    tzdb,
};
use jiff::Timestamp;

use crate::v3::rest::{
    calendars::GcalConferenceSolutionType,
    events::{
        GcalConferenceData, GcalEntryPoint, GcalEntryPointType, GcalEvent,
        GcalEventAttendeeResponseStatus, GcalEventDateTime, GcalEventExtendedProperties,
        GcalEventReminder, GcalEventReminderMethod, GcalEventReminders, GcalEventStatus,
        GcalEventTransparency, GcalEventVisibility,
        ical::{
            CALENDAR_STASH_PREFIX, EVENT_STASH_PREFIX, GcalEventIcalError, GcalEventSeries,
            MAX_STASH_CHUNK, MAX_STASH_TOTAL, instant, is_named, lead_minutes,
        },
    },
};

/// One of every managed shape, plus a property (CATEGORIES) and a
/// component (VLOCATION) no Google field models.
const CALENDAR: &str = concat!(
    "BEGIN:VCALENDAR\r\n",
    "VERSION:2.0\r\n",
    "PRODID:-//Pimalaya//calendula//EN\r\n",
    "X-WR-CALNAME:Work\r\n",
    "BEGIN:VEVENT\r\n",
    "UID:event-1@example.org\r\n",
    "DTSTAMP:20260101T000000Z\r\n",
    "DTSTART:20260814T090000Z\r\n",
    "DTEND:20260814T100000Z\r\n",
    "SUMMARY:Stand-up\r\n",
    "DESCRIPTION:Daily\r\n",
    "LOCATION:Room 2\r\n",
    "STATUS:CONFIRMED\r\n",
    "TRANSP:TRANSPARENT\r\n",
    "CLASS:PRIVATE\r\n",
    "SEQUENCE:3\r\n",
    "ORGANIZER;CN=Alice:mailto:alice@example.org\r\n",
    "ATTENDEE;CN=Bob;PARTSTAT=ACCEPTED;ROLE=OPT-PARTICIPANT:mailto:bob@example.org\r\n",
    "RRULE:FREQ=WEEKLY;COUNT=4\r\n",
    "CATEGORIES:work,daily\r\n",
    "BEGIN:VALARM\r\n",
    "ACTION:DISPLAY\r\n",
    "TRIGGER:-PT15M\r\n",
    "DESCRIPTION:Reminder\r\n",
    "END:VALARM\r\n",
    "BEGIN:VLOCATION\r\n",
    "UID:room-2\r\n",
    "NAME:Room 2\r\n",
    "END:VLOCATION\r\n",
    "END:VEVENT\r\n",
    "END:VCALENDAR\r\n",
);

fn event() -> GcalEvent {
    GcalEvent::from_ical(CALENDAR.as_bytes()).unwrap()
}

#[test]
fn the_remainder_is_stashed_and_spliced_back_verbatim() {
    let event = event();
    let private = &event.extended_properties.as_ref().unwrap().private;

    let stashed_event = private[&format!("{EVENT_STASH_PREFIX}0")].clone();
    assert!(stashed_event.contains("CATEGORIES:work,daily"));
    assert!(stashed_event.contains("BEGIN:VLOCATION"));

    // NOTE: the calendar-level remainder rides its own key family,
    // so a property that cannot live inside a VEVENT goes back
    // where it came from.
    let stashed_calendar = private[&format!("{CALENDAR_STASH_PREFIX}0")].clone();
    assert_eq!(stashed_calendar, "X-WR-CALNAME:Work");

    let ical = event.to_ical();
    assert!(ical.contains("CATEGORIES:work,daily\r\n"));
    assert!(ical.contains("BEGIN:VLOCATION\r\nUID:room-2\r\nNAME:Room 2\r\nEND:VLOCATION\r\n"));

    let calname = ical.find("X-WR-CALNAME:Work").unwrap();
    assert!(calname > ical.find("END:VEVENT").unwrap());
    assert!(calname < ical.find("END:VCALENDAR").unwrap());

    assert_eq!(
        GcalEvent::from_ical(ical.as_bytes())
            .unwrap()
            .extended_properties,
        event.extended_properties
    );
}

/// An IANA name the database knows costs no extended property, the
/// projection minting its definition again on every read. A zone of
/// its own invention could never be rebuilt, so it rides the stash.
#[test]
fn a_definition_is_stashed_only_when_nothing_could_rebuild_it() {
    let known = CALENDAR.replace(
        "BEGIN:VEVENT\r\n",
        concat!(
            "BEGIN:VTIMEZONE\r\n",
            "TZID:America/New_York\r\n",
            "BEGIN:STANDARD\r\n",
            "DTSTART:20071104T020000\r\n",
            "TZOFFSETFROM:-0400\r\n",
            "TZOFFSETTO:-0500\r\n",
            "END:STANDARD\r\n",
            "END:VTIMEZONE\r\n",
            "BEGIN:VEVENT\r\n",
        ),
    );

    let event = GcalEvent::from_ical(known.as_bytes()).unwrap();
    let private = &event.extended_properties.as_ref().unwrap().private;
    let stashed = private[&format!("{CALENDAR_STASH_PREFIX}0")].clone();
    assert_eq!(stashed, "X-WR-CALNAME:Work");

    let custom = known.replace("America/New_York", "Custom/Zone");
    let event = GcalEvent::from_ical(custom.as_bytes()).unwrap();
    let private = &event.extended_properties.as_ref().unwrap().private;
    let stashed = private[&format!("{CALENDAR_STASH_PREFIX}0")].clone();
    assert!(stashed.contains("TZID:Custom/Zone"), "{stashed}");
    assert!(event.to_ical().contains("TZID:Custom/Zone\r\n"));
}

/// An event stashed before the projection minted zones still holds
/// a definition under a name the database knows, and rebuilding
/// alongside it would leave two VTIMEZONE under one TZID.
#[test]
fn a_stashed_definition_is_not_doubled_by_a_minted_one() {
    let event = GcalEvent {
        start: Some(GcalEventDateTime {
            date_time: Some(String::from("2024-07-14T12:00:00+02:00")),
            time_zone: Some(String::from("Europe/Paris")),
            ..Default::default()
        }),
        extended_properties: Some(GcalEventExtendedProperties {
            private: BTreeMap::from([(
                format!("{CALENDAR_STASH_PREFIX}0"),
                String::from(concat!(
                    "BEGIN:VTIMEZONE\n",
                    "TZID:Europe/Paris\n",
                    "BEGIN:STANDARD\n",
                    "DTSTART:19701025T030000\n",
                    "TZOFFSETFROM:+0200\n",
                    "TZOFFSETTO:+0100\n",
                    "END:STANDARD\n",
                    "END:VTIMEZONE",
                )),
            )]),
            shared: BTreeMap::new(),
        }),
        ..Default::default()
    };

    let ical = event.to_ical();
    assert_eq!(ical.matches("TZID:Europe/Paris").count(), 1, "{ical}");
}

#[test]
fn a_line_too_long_for_a_chunk_runs_over_the_next_ones() {
    let long = format!("X-HUGE:{}", "a".repeat(MAX_STASH_CHUNK));
    let wide = format!("X-WIDE:{}", "b".repeat(MAX_STASH_CHUNK - 8));
    let calendar = CALENDAR.replace(
        "CATEGORIES:work,daily\r\n",
        &format!("{long}\r\n{wide}\r\nCATEGORIES:work,daily\r\n"),
    );

    let event = GcalEvent::from_ical(calendar.as_bytes()).unwrap();
    let private = &event.extended_properties.as_ref().unwrap().private;
    let stash: String = (0..)
        .map_while(|index| private.get(&format!("{EVENT_STASH_PREFIX}{index}")))
        .cloned()
        .collect();

    assert!(stash.contains(&long), "the oversized line was left out");
    assert!(stash.contains("X-WIDE"));
    assert!(stash.contains("CATEGORIES:work,daily"));

    assert!(private.len() >= 3);
    assert!(private.values().all(|chunk| chunk.len() <= MAX_STASH_CHUNK));
}

#[test]
fn an_update_keeps_the_zone_so_a_series_does_not_drift() {
    // NOTE: what the live API returns for a zoned recurring event in
    // a calendar in UTC: the instant in UTC, the event's zone beside
    // it. The write must keep the zone, or Google re-expands the
    // series in UTC and shifts every occurrence after a
    // daylight-saving change.
    let mut current = event();
    current.start = paris("2026-10-20T07:00:00Z");
    current.end = paris("2026-10-20T07:30:00Z");

    let merged = GcalEvent::from_ical(current.to_ical().as_bytes())
        .unwrap()
        .merge(&current);

    for (merged, current) in [(&merged.start, &current.start), (&merged.end, &current.end)] {
        let (merged, current) = (merged.as_ref().unwrap(), current.as_ref().unwrap());
        assert_eq!(merged.time_zone.as_deref(), Some("Europe/Paris"));
        assert_eq!(instant(merged).unwrap(), instant(current).unwrap());
    }

    // NOTE: a document holding the series as UTC stamps, projected
    // before boundaries kept their zone, takes it from the server.
    let stale = event().merge(&current);
    let start = stale.start.as_ref().unwrap();
    assert_eq!(start.date_time.as_deref(), Some("2026-08-14T09:00:00Z"));
    assert_eq!(start.time_zone.as_deref(), Some("Europe/Paris"));
}

#[test]
fn a_utc_stamp_keeps_its_instant_in_the_zone_google_names() {
    // NOTE: what the live API returns from a calendar in UTC: the
    // instant, the event's zone beside it. Reading the literal time
    // as that zone's wall time would shift it; reading the instant on
    // that zone's clock keeps it.
    let mut event = event();
    event.start = paris("2026-08-14T09:00:00Z");
    event.end = paris("2026-08-14T10:00:00Z");

    let ical = event.to_ical();
    assert!(
        ical.contains("DTSTART;TZID=Europe/Paris:20260814T110000\r\n"),
        "{ical}"
    );
    assert!(
        ical.contains("DTEND;TZID=Europe/Paris:20260814T120000\r\n"),
        "{ical}"
    );

    let back = GcalEvent::from_ical(ical.as_bytes()).unwrap();
    let start = back.start.as_ref().unwrap();
    assert_eq!(start.time_zone.as_deref(), Some("Europe/Paris"));
    let sent = event.start.as_ref().unwrap();
    assert_eq!(instant(start).unwrap(), instant(sent).unwrap());
}

/// A timed boundary in Europe/Paris, its instant spelled `date_time`.
fn paris(date_time: &str) -> Option<GcalEventDateTime> {
    Some(GcalEventDateTime {
        date_time: Some(String::from(date_time)),
        time_zone: Some(String::from("Europe/Paris")),
        ..Default::default()
    })
}

#[test]
fn a_merge_keeps_the_provider_only_fields_and_clears_what_the_document_dropped() {
    let mut current = event();
    current.color_id = Some(String::from("7"));
    current.guests_can_modify = Some(true);
    current.summary = Some(String::from("Old title"));
    current
        .extended_properties
        .as_mut()
        .unwrap()
        .private
        .insert(String::from("other-client.key"), String::from("keep me"));

    let stripped = CALENDAR.replace("LOCATION:Room 2\r\n", "");
    let merged = GcalEvent::from_ical(stripped.as_bytes())
        .unwrap()
        .merge(&current);

    assert_eq!(merged.color_id.as_deref(), Some("7"));
    assert_eq!(merged.guests_can_modify, Some(true));

    assert_eq!(merged.summary.as_deref(), Some("Stand-up"));
    assert_eq!(merged.location, None);

    let private = &merged.extended_properties.as_ref().unwrap().private;
    assert_eq!(
        private.get("other-client.key").map(String::as_str),
        Some("keep me")
    );
    assert!(private.contains_key(&format!("{EVENT_STASH_PREFIX}0")));
}

/// A Meet with a video and a phone entry point.
fn meet() -> GcalConferenceData {
    GcalConferenceData {
        entry_points: vec![
            GcalEntryPoint {
                entry_point_type: Some(GcalEntryPointType::Video),
                uri: Some(String::from("https://meet.example.org/abc-defg-hij")),
                label: Some(String::from("meet.example.org/abc-defg-hij")),
                ..GcalEntryPoint::default()
            },
            GcalEntryPoint {
                entry_point_type: Some(GcalEntryPointType::Phone),
                uri: Some(String::from("tel:+33-1-00-00-00-00")),
                label: Some(String::from("+33 1 00 00 00 00")),
                pin: Some(String::from("123456")),
                ..GcalEntryPoint::default()
            },
        ],
        ..GcalConferenceData::default()
    }
}

#[test]
fn a_lead_time_reads_only_the_negative_whole_minute_durations() {
    assert_eq!(lead_minutes("-PT15M"), Some(15));
    assert_eq!(lead_minutes("-P1D"), Some(1440));
    assert_eq!(lead_minutes("-P1DT2H30M"), Some(1590));
    assert_eq!(lead_minutes("-PT0M"), Some(0));

    assert_eq!(lead_minutes("PT15M"), None);
    assert_eq!(lead_minutes("-PT90S"), None);
    assert_eq!(lead_minutes("-P5W"), None);
    assert_eq!(lead_minutes("-PT15X"), None);
    assert_eq!(lead_minutes("-PTM"), None);
}

/// The logical lines of a projected document, its folds resolved.
fn logical_lines(document: &str) -> Vec<String> {
    document
        .replace("\r\n ", "")
        .split("\r\n")
        .map(str::to_string)
        .collect()
}

/// The stash under `prefix` as it is stored, chunks joined in order.
fn stored(event: &GcalEvent, prefix: &str) -> String {
    let private = &event.extended_properties.as_ref().unwrap().private;

    (0..)
        .map_while(|index| private.get(&format!("{prefix}{index}")))
        .cloned()
        .collect()
}

/// An event whose VEVENT stash is stored as `stash`, in one chunk.
fn stashing(stash: String) -> GcalEvent {
    let boundary = |stamp: &str| {
        Some(GcalEventDateTime {
            date_time: Some(String::from(stamp)),
            ..Default::default()
        })
    };

    GcalEvent {
        ical_uid: Some(String::from("stash@example.org")),
        start: boundary("2026-08-14T09:00:00Z"),
        end: boundary("2026-08-14T10:00:00Z"),
        extended_properties: Some(GcalEventExtendedProperties {
            private: BTreeMap::from([(format!("{EVENT_STASH_PREFIX}0"), stash)]),
            shared: BTreeMap::new(),
        }),
        ..Default::default()
    }
}

#[test]
fn a_folded_line_is_stashed_whole_and_comes_back_without_a_stray_cr() {
    let url = format!("URL:https://example.org/{}", "a".repeat(120));
    let name = format!("NAME:{}", "b".repeat(120));

    // NOTE: the last fold is one a stray CR already slipped into.
    for fold in ["\r\n ", "\r\n\t", "\n ", "\r\r\n "] {
        let folded = |line: &str| format!("{}{fold}{}\r\n", &line[..70], &line[70..]);
        let calendar = CALENDAR
            .replace("CATEGORIES:work,daily\r\n", &folded(&url))
            .replace("NAME:Room 2\r\n", &folded(&name));

        let event = GcalEvent::from_ical(calendar.as_bytes()).unwrap();
        let stash = stored(&event, EVENT_STASH_PREFIX);
        let lines: Vec<&str> = stash.split('\n').collect();
        assert!(lines.contains(&url.as_str()), "{fold:?}: {stash:?}");
        assert!(lines.contains(&name.as_str()), "{fold:?}: {stash:?}");

        let ical = event.to_ical();
        assert!(!ical.contains("\r\r"), "{fold:?}: {ical:?}");

        let lines = logical_lines(&ical);
        assert!(lines.contains(&url), "{fold:?}: {ical:?}");
        assert!(lines.contains(&name), "{fold:?}: {ical:?}");

        let again = GcalEvent::from_ical(ical.as_bytes()).unwrap();
        assert_eq!(again.extended_properties, event.extended_properties);
    }
}

/// A fold was once stored as read, then with one more CR each time
/// the document came back.
#[test]
fn a_stash_stored_with_its_folds_reads_back_whole() {
    let url = format!("URL:https://example.org/{}", "a".repeat(120));

    for fold in ["\r\n ", "\r\n\t", "\n ", "\r\r\n ", "\r\r\r\n "] {
        let event = stashing(format!(
            "CATEGORIES:work\n{}{fold}{}\nBEGIN:VLOCATION\nNAME:Room 2\nEND:VLOCATION",
            &url[..70],
            &url[70..],
        ));

        let ical = event.to_ical();
        assert!(!ical.contains("\r\r"), "{fold:?}: {ical:?}");
        assert!(logical_lines(&ical).contains(&url), "{fold:?}: {ical:?}");
        assert!(
            ical.contains("CATEGORIES:work\r\nURL:"),
            "{fold:?}: {ical:?}"
        );
        assert!(
            ical.contains("BEGIN:VLOCATION\r\nNAME:Room 2\r\nEND:VLOCATION\r\nEND:VEVENT\r\n"),
            "{fold:?}: {ical:?}"
        );
    }
}

/// A stash another writer left unbalanced never closes the VEVENT
/// early nor leaves a component open.
#[test]
fn an_unbalanced_stash_never_breaks_the_document() {
    let event = stashing(String::from(
        "END:VEVENT\nCATEGORIES:work\nno content line\nBEGIN:VLOCATION\nNAME:Room 2",
    ));

    let ical = event.to_ical();
    assert!(
        ical.ends_with(concat!(
            "CATEGORIES:work\r\n",
            "BEGIN:VLOCATION\r\n",
            "NAME:Room 2\r\n",
            "END:VLOCATION\r\n",
            "END:VEVENT\r\n",
            "END:VCALENDAR\r\n",
        )),
        "{ical}"
    );
    assert_eq!(ical.matches("END:VEVENT").count(), 1, "{ical}");
}

/// A xorshift generator, so every run draws the same cases.
struct Cases(u64);

impl Cases {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }

    fn pick<'a>(&mut self, pool: &[&'a str]) -> &'a str {
        pool[self.below(pool.len())]
    }

    /// A content line no Google field models, of any name and width.
    fn line(&mut self) -> String {
        const NAMES: &[&str] = &[
            "CATEGORIES",
            "COMMENT",
            "URL",
            "ATTACH",
            "GEO",
            "RESOURCES",
            "RELATED-TO",
            "X-APPLE-STRUCTURED-LOCATION",
        ];
        const TOKEN: &[&str] = &["A", "Q", "Z", "b", "x", "0", "9", "-"];
        const PARAMS: &[&str] = &[
            "LANGUAGE=fr",
            "FMTTYPE=text/plain",
            "X-KEY=clé",
            "X-FLAG",
            "ALTREP=\"cid:part;one\"",
            "X-ADDRESS=\"12 rue de l'Été: 東京\"",
        ];
        const TEXT: &[&str] = &[
            "a", "Z", "7", " ", ":", ";", ",", "\\", "\"", "=", "-", "é", "ß", "日", "本", "😀",
        ];

        let mut line = match self.below(3) {
            0 => String::from(self.pick(NAMES)),
            _ => String::from("X-"),
        };

        if line == "X-" {
            for _ in 0..=self.below(24) {
                line.push_str(self.pick(TOKEN));
            }
        }

        for _ in 0..self.below(3) {
            line.push(';');
            line.push_str(self.pick(PARAMS));
        }

        line.push(':');

        // NOTE: empty, around the fold limit, up to a chunk wide, or
        // wider than three.
        let width = match self.below(5) {
            0 => self.below(8),
            1 => 60 + self.below(30),
            2 => self.below(4000),
            _ => self.below(900),
        };
        let end = line.len() + width;

        while line.len() < end {
            line.push_str(self.pick(TEXT));
        }

        line
    }

    /// Folds a line at any octet, or between characters only.
    fn fold(&mut self, line: &str, between_characters: bool) -> Vec<u8> {
        let rate = 2 + self.below(80);
        let mut wire = Vec::new();

        for (at, byte) in line.bytes().enumerate() {
            let allowed = at > 0 && (!between_characters || line.is_char_boundary(at));

            if allowed && self.below(rate) == 0 {
                wire.extend_from_slice(self.pick(&["\r\n ", "\r\n\t", "\n "]).as_bytes());
            }

            wire.push(byte);
        }

        wire
    }
}

#[test]
fn any_unmanaged_line_survives_the_round_trip_however_it_is_folded() {
    let (head, rest) = CALENDAR.split_once("CATEGORIES:work,daily\r\n").unwrap();
    let (body, tail) = rest.split_once("NAME:Room 2\r\n").unwrap();
    let mut cases = Cases(0x9e37_79b9_7f4a_7c15);

    for case in 0..500 {
        // NOTE: the former stash kept a fold as text, so it only
        // ever held one between two characters.
        let between_characters = case % 2 == 0;

        let mut lines: Vec<String> = (0..=cases.below(3)).map(|_| cases.line()).collect();
        let nested = cases.line();

        let mut document = head.as_bytes().to_vec();
        let mut former = Vec::new();

        for line in &lines {
            let folded = cases.fold(line, between_characters);
            document.extend_from_slice(&folded);
            document.extend_from_slice(b"\r\n");
            former.push(String::from_utf8_lossy(&folded).into_owned());
        }

        let folded = cases.fold(&nested, between_characters);
        document.extend_from_slice(body.as_bytes());
        document.extend_from_slice(&folded);
        document.extend_from_slice(b"\r\n");
        document.extend_from_slice(tail.as_bytes());

        lines.extend([
            String::from("BEGIN:VLOCATION"),
            String::from("UID:room-2"),
            nested,
            String::from("END:VLOCATION"),
        ]);
        former.extend([
            String::from("BEGIN:VLOCATION"),
            String::from("UID:room-2"),
            String::from_utf8_lossy(&folded).replace('\r', ""),
            String::from("END:VLOCATION"),
        ]);

        let event = GcalEvent::from_ical(&document).unwrap();
        assert_eq!(
            stored(&event, EVENT_STASH_PREFIX),
            lines.join("\n"),
            "case {case}"
        );

        let ical = event.to_ical();
        assert!(
            ical.lines().all(|line| line.len() <= 75),
            "case {case}: {ical:?}"
        );
        assert!(
            !ical.replace("\r\n", "").contains(['\r', '\n']),
            "case {case}: {ical:?}"
        );

        let projected = logical_lines(&ical);
        let mut projected = projected.iter();

        for line in &lines {
            assert!(
                projected.any(|projected| projected == line),
                "case {case}: {line:?} missing from {ical:?}"
            );
        }

        let again = GcalEvent::from_ical(ical.as_bytes()).unwrap();
        assert_eq!(
            again.extended_properties, event.extended_properties,
            "case {case}"
        );
        assert_eq!(again.to_ical(), ical, "case {case}");

        if between_characters {
            let mut legacy = event.clone();
            let private = &mut legacy.extended_properties.as_mut().unwrap().private;
            private.retain(|key, _| !key.starts_with(EVENT_STASH_PREFIX));
            private.insert(format!("{EVENT_STASH_PREFIX}0"), former.join("\n"));

            assert_eq!(legacy.to_ical(), ical, "case {case}");
        }
    }
}

#[test]
fn a_text_holding_a_marker_leaves_every_line_in_its_component() {
    let zoned = |stamp: &str| {
        Some(GcalEventDateTime {
            date_time: Some(String::from(stamp)),
            time_zone: Some(String::from("Europe/Paris")),
            ..Default::default()
        })
    };

    let mut series = event();
    series.start = zoned("2026-08-14T09:00:00");
    series.end = zoned("2026-08-14T10:00:00");
    series.conference_data = Some(meet());

    let mut exception = series.clone();
    exception.recurrence.clear();
    exception.summary = Some(String::from("Stand-up moved"));
    exception.original_start_time = zoned("2026-08-21T09:00:00");

    let mark = |event: &mut GcalEvent, field: usize, text: &str| {
        let text = Some(String::from(text));

        match field {
            0 => event.ical_uid = text,
            1 => event.summary = text,
            2 => event.description = text,
            3 => event.location = text,
            4 => event.organizer.as_mut().unwrap().display_name = text,
            5 => event.attendees[0].display_name = text,
            _ => {
                if let Some(conference) = &mut event.conference_data {
                    conference.entry_points[0].label = text;
                }
            }
        }
    };

    let document = series.to_ical_series(&[&exception]);
    let read = GcalEvent::from_ical(document.as_bytes()).unwrap();

    for marker in [
        "END:VEVENT",
        "END:VCALENDAR",
        "BEGIN:VEVENT",
        "BEGIN:VALARM",
    ] {
        for text in [marker.to_string(), format!("about {marker} here")] {
            for field in 0..7 {
                let mut marked = series.clone();
                mark(&mut marked, field, &text);

                let mut expected = read.clone();
                mark(&mut expected, field, &text);

                let document = marked.to_ical_series(&[&exception]);
                let back = GcalEvent::from_ical(document.as_bytes())
                    .unwrap_or_else(|err| panic!("{text:?} in field {field}: {err}"));
                assert_eq!(back, expected, "{text:?} in field {field}:\n{document}");

                let calendar = IcalCst::parse(&document).unwrap();
                let count = |name: &str| {
                    calendar
                        .items
                        .iter()
                        .filter(|item| {
                            matches!(item, IcalItem::Component(child) if is_named(child, name))
                        })
                        .count()
                };
                assert_eq!(count("VEVENT"), 2, "{text:?} in field {field}:\n{document}");
                assert_eq!(
                    count("VTIMEZONE"),
                    1,
                    "{text:?} in field {field}:\n{document}"
                );
                assert!(
                    document.ends_with("END:VEVENT\r\nEND:VCALENDAR\r\n"),
                    "{text:?} in field {field}:\n{document}"
                );
            }
        }
    }
}

#[test]
fn a_line_wider_than_a_chunk_round_trips_whole() {
    let wide = format!("X-WIDE:{}", "é".repeat(1500));
    let nested = format!("NAME:{}", "日".repeat(1000));
    let calendar = CALENDAR
        .replace("CATEGORIES:work,daily\r\n", &format!("{wide}\r\n"))
        .replace("NAME:Room 2\r\n", &format!("{nested}\r\n"));

    let event = GcalEvent::from_ical(calendar.as_bytes()).unwrap();
    let private = &event.extended_properties.as_ref().unwrap().private;
    assert!(private.values().all(|chunk| chunk.len() <= MAX_STASH_CHUNK));

    let ical = event.to_ical();
    let lines = logical_lines(&ical);
    assert!(lines.contains(&wide), "{ical}");
    assert!(lines.contains(&nested), "{ical}");

    let again = GcalEvent::from_ical(ical.as_bytes()).unwrap();
    assert_eq!(again.extended_properties, event.extended_properties);
}

#[test]
fn a_stash_over_the_budget_tells_which_lines_stay_out() {
    let lines: Vec<String> = (0..40)
        .map(|index| format!("X-LINE-{index}:{}", "a".repeat(1000)))
        .collect();
    let name = format!("NAME:{}", "b".repeat(2000));
    let calendar = CALENDAR
        .replace(
            "CATEGORIES:work,daily\r\n",
            &format!("{}\r\n", lines.join("\r\n")),
        )
        .replace("NAME:Room 2\r\n", &format!("{name}\r\n"))
        .replace("END:VLOCATION\r\n", "END:VLOCATION\r\nX-AFTER:1\r\n");

    let err = GcalEvent::from_ical(calendar.as_bytes()).unwrap_err();
    let message = err.to_string();
    let GcalEventIcalError::StashFull { event, left_out } = err else {
        panic!("expected a full stash: {err}");
    };

    // NOTE: 29 lines fill the budget, and what follows them stays
    // out unit by unit, the component whole, while the two short
    // lines after it still find room.
    let (kept, mut dropped) = lines.split_at(29);
    let component = [
        String::from("BEGIN:VLOCATION"),
        String::from("UID:room-2"),
        name,
        String::from("END:VLOCATION"),
    ];
    assert_eq!(left_out.last().unwrap(), &component);

    for unit in &left_out[..left_out.len() - 1] {
        assert_eq!(unit, &dropped[..1]);
        dropped = &dropped[1..];
    }
    assert!(dropped.is_empty());

    assert_eq!(
        stored(&event, EVENT_STASH_PREFIX),
        format!("{}\nX-AFTER:1", kept.join("\n"))
    );
    assert_eq!(stored(&event, CALENDAR_STASH_PREFIX), "X-WR-CALNAME:Work");
    assert_eq!(event.summary.as_deref(), Some("Stand-up"));

    assert!(message.contains("X-LINE-29, X-LINE-30"), "{message}");
    assert!(message.ends_with("X-LINE-39, VLOCATION"), "{message}");

    let private = &event.extended_properties.as_ref().unwrap().private;
    let total: usize = private.values().map(String::len).sum();
    assert!(total <= MAX_STASH_TOTAL);
}

#[test]
fn a_lead_time_past_what_fits_leaves_the_alarm_in_the_stash() {
    // NOTE: the first overflows its product, the second the sum.
    for trigger in ["-P99999999999999999W", "-P30000000000000W30000000000000W"] {
        assert_eq!(lead_minutes(trigger), None, "{trigger}");

        let calendar = CALENDAR.replace("TRIGGER:-PT15M", &format!("TRIGGER:{trigger}"));
        let event = GcalEvent::from_ical(calendar.as_bytes()).unwrap();
        assert!(event.reminders.as_ref().unwrap().overrides.is_empty());
        assert!(stored(&event, EVENT_STASH_PREFIX).contains(trigger));
    }
}

/// The stand-up of 11 August moved an hour later, on its own.
const OVERRIDE: &str = concat!(
    "BEGIN:VEVENT\r\n",
    "UID:event-1@example.org\r\n",
    "RECURRENCE-ID;TZID=Europe/Paris:20260811T090000\r\n",
    "DTSTART;TZID=Europe/Paris:20260811T100000\r\n",
    "DTEND;TZID=Europe/Paris:20260811T110000\r\n",
    "SUMMARY:Stand-up moved\r\n",
    "END:VEVENT\r\n",
);

/// The RECURRENCE-ID of the 24 November occurrence, in Paris.
const PARIS_24: &str = "RECURRENCE-ID;TZID=Europe/Paris:20261124T140000";

#[test]
fn every_managed_field_survives_the_round_trip() {
    let event = event();

    assert_eq!(event.ical_uid.as_deref(), Some("event-1@example.org"));
    assert_eq!(event.summary.as_deref(), Some("Stand-up"));
    assert_eq!(event.description.as_deref(), Some("Daily"));
    assert_eq!(event.location.as_deref(), Some("Room 2"));
    assert_eq!(event.status, Some(GcalEventStatus::Confirmed));
    assert_eq!(event.transparency, Some(GcalEventTransparency::Transparent));
    assert_eq!(event.visibility, Some(GcalEventVisibility::Private));
    assert_eq!(event.sequence, Some(3));
    assert_eq!(event.recurrence, vec!["RRULE:FREQ=WEEKLY;COUNT=4"]);

    let organizer = event.organizer.as_ref().unwrap();
    assert_eq!(organizer.email.as_deref(), Some("alice@example.org"));
    assert_eq!(organizer.display_name.as_deref(), Some("Alice"));

    let attendee = &event.attendees[0];
    assert_eq!(attendee.email.as_deref(), Some("bob@example.org"));
    assert_eq!(attendee.optional, Some(true));
    assert_eq!(
        attendee.response_status,
        Some(GcalEventAttendeeResponseStatus::Accepted)
    );

    let reminders = event.reminders.as_ref().unwrap();
    assert_eq!(reminders.use_default, Some(false));
    assert_eq!(reminders.overrides[0].minutes, Some(15));
    assert_eq!(
        reminders.overrides[0].method,
        Some(GcalEventReminderMethod::Popup)
    );

    // NOTE: a recurring event needs a named zone, and the UTC
    // boundaries only carried an offset.
    assert_eq!(
        event.start.as_ref().unwrap().time_zone.as_deref(),
        Some("UTC")
    );

    let ical = event.to_ical();
    for line in [
        "UID:event-1@example.org\r\n",
        "SUMMARY:Stand-up\r\n",
        "DESCRIPTION:Daily\r\n",
        "LOCATION:Room 2\r\n",
        "STATUS:CONFIRMED\r\n",
        "TRANSP:TRANSPARENT\r\n",
        "CLASS:PRIVATE\r\n",
        "SEQUENCE:3\r\n",
        "RRULE:FREQ=WEEKLY;COUNT=4\r\n",
        "TRIGGER:-PT15M\r\n",
    ] {
        assert!(ical.contains(line), "missing {line:?} in:\n{ical}");
    }
}

#[test]
fn both_boundary_shapes_project_and_a_floating_one_is_refused() {
    let all_day = CALENDAR
        .replace("DTSTART:20260814T090000Z", "DTSTART;VALUE=DATE:20260814")
        .replace("DTEND:20260814T100000Z", "DTEND;VALUE=DATE:20260815");
    let event = GcalEvent::from_ical(all_day.as_bytes()).unwrap();
    assert_eq!(
        event.start.as_ref().unwrap().date.as_deref(),
        Some("2026-08-14")
    );
    assert!(event.to_ical().contains("DTSTART;VALUE=DATE:20260814\r\n"));

    let zoned = CALENDAR.replace(
        "DTSTART:20260814T090000Z",
        "DTSTART;TZID=Europe/Paris:20260814T090000",
    );
    let event = GcalEvent::from_ical(zoned.as_bytes()).unwrap();
    let start = event.start.as_ref().unwrap();
    assert_eq!(start.date_time.as_deref(), Some("2026-08-14T09:00:00"));
    assert_eq!(start.time_zone.as_deref(), Some("Europe/Paris"));
    assert!(
        event
            .to_ical()
            .contains("DTSTART;TZID=Europe/Paris:20260814T090000\r\n")
    );

    // NOTE: no zone and no offset, so no Google form at all, and
    // the write is refused by name.
    let floating = CALENDAR.replace("DTSTART:20260814T090000Z", "DTSTART:20260814T090000");
    let err = GcalEvent::from_ical(floating.as_bytes())
        .unwrap_err()
        .to_string();
    assert!(err.contains("DTSTART"), "unexpected error: {err}");
}

#[test]
fn a_duration_gives_the_end_in_the_shape_of_the_start() {
    let utc = CALENDAR.replace("DTEND:20260814T100000Z", "DURATION:PT1H30M");
    let event = GcalEvent::from_ical(utc.as_bytes()).unwrap();
    let end = event.end.as_ref().unwrap();
    assert_eq!(end.date_time.as_deref(), Some("2026-08-14T10:30:00Z"));

    let zoned = CALENDAR
        .replace(
            "DTSTART:20260814T090000Z",
            "DTSTART;TZID=Europe/Paris:20260814T233000",
        )
        .replace("DTEND:20260814T100000Z", "DURATION:PT1H");
    let event = GcalEvent::from_ical(zoned.as_bytes()).unwrap();
    let end = event.end.as_ref().unwrap();
    assert_eq!(end.date_time.as_deref(), Some("2026-08-15T00:30:00"));
    assert_eq!(end.time_zone.as_deref(), Some("Europe/Paris"));

    let all_day = CALENDAR
        .replace("DTSTART:20260814T090000Z", "DTSTART;VALUE=DATE:20260814")
        .replace("DTEND:20260814T100000Z", "DURATION:P1W");
    let event = GcalEvent::from_ical(all_day.as_bytes()).unwrap();
    assert_eq!(
        event.end.as_ref().unwrap().date.as_deref(),
        Some("2026-08-21")
    );
}

#[test]
fn a_duration_is_dropped_for_the_dtend_it_became() {
    let ical = CALENDAR.replace("DTEND:20260814T100000Z", "DURATION:PT1H30M");
    let event = GcalEvent::from_ical(ical.as_bytes()).unwrap();
    let ical = event.to_ical();
    assert!(ical.contains("DTEND:20260814T103000Z\r\n"), "{ical}");
    assert!(!ical.contains("DURATION"), "{ical}");
}

#[test]
fn a_duration_that_gives_no_end_is_refused_by_name() {
    for (start, duration) in [
        // NOTE: an event cannot end before it starts.
        ("DTSTART:20260814T090000Z", "DURATION:-PT1H"),
        // NOTE: a date moves by whole days only.
        ("DTSTART;VALUE=DATE:20260814", "DURATION:PT12H"),
        ("DTSTART:20260814T090000Z", "DURATION:soon"),
    ] {
        let ical = CALENDAR
            .replace("DTSTART:20260814T090000Z", start)
            .replace("DTEND:20260814T100000Z", duration);
        let err = GcalEvent::from_ical(ical.as_bytes()).unwrap_err();
        assert!(
            matches!(err, GcalEventIcalError::NoEnd),
            "{start} {duration}: {err}"
        );
    }
}

#[test]
fn a_timed_event_without_end_ends_at_its_start() {
    let utc = CALENDAR.replace("DTEND:20260814T100000Z\r\n", "");
    let event = GcalEvent::from_ical(utc.as_bytes()).unwrap();
    let end = event.end.as_ref().unwrap();
    assert_eq!(end.date_time.as_deref(), Some("2026-08-14T09:00:00Z"));
    assert_eq!(event.end, event.start);

    let zoned = CALENDAR
        .replace(
            "DTSTART:20260814T090000Z",
            "DTSTART;TZID=Europe/Paris:20260814T090000",
        )
        .replace("DTEND:20260814T100000Z\r\n", "");
    let event = GcalEvent::from_ical(zoned.as_bytes()).unwrap();
    let end = event.end.as_ref().unwrap();
    assert_eq!(end.date_time.as_deref(), Some("2026-08-14T09:00:00"));
    assert_eq!(end.time_zone.as_deref(), Some("Europe/Paris"));
}

#[test]
fn an_all_day_event_without_end_lasts_one_day() {
    let all_day = CALENDAR
        .replace("DTSTART:20260814T090000Z", "DTSTART;VALUE=DATE:20261231")
        .replace("DTEND:20260814T100000Z\r\n", "");
    let event = GcalEvent::from_ical(all_day.as_bytes()).unwrap();
    let end = event.end.as_ref().unwrap();
    assert_eq!(end.date.as_deref(), Some("2027-01-01"));
    assert_eq!(end.date_time, None);
    assert!(event.to_ical().contains("DTEND;VALUE=DATE:20270101\r\n"));
}

#[test]
fn a_given_end_is_kept_and_an_unreadable_one_refused() {
    let end = event().end.unwrap();
    assert_eq!(end.date_time.as_deref(), Some("2026-08-14T10:00:00Z"));

    // NOTE: a floating DTEND has no Google form, and the start must
    // not stand in for an end the document does give.
    let floating = CALENDAR.replace("DTEND:20260814T100000Z", "DTEND:20260814T100000");
    let err = GcalEvent::from_ical(floating.as_bytes()).unwrap_err();
    assert!(matches!(err, GcalEventIcalError::NoEnd), "{err}");
}

#[test]
fn a_zero_length_event_projects_without_dtend() {
    assert!(event().to_ical().contains("DTEND:20260814T100000Z\r\n"));

    for (start, end) in [
        ("DTSTART:20260814T090000Z", ""),
        ("DTSTART;TZID=Europe/Paris:20260814T090000", ""),
        ("DTSTART:20260814T090000Z", "DURATION:PT0S\r\n"),
        ("DTSTART:20260814T090000Z", "DTEND:20260814T090000Z\r\n"),
    ] {
        let ical = CALENDAR
            .replace("DTSTART:20260814T090000Z", start)
            .replace("DTEND:20260814T100000Z\r\n", end);
        let event = GcalEvent::from_ical(ical.as_bytes()).unwrap();
        let ical = event.to_ical();
        assert!(ical.contains(start), "{start} {end}: {ical}");
        assert!(!ical.contains("DTEND"), "{start} {end}: {ical}");
        assert!(!ical.contains("DURATION"), "{start} {end}: {ical}");

        let back = GcalEvent::from_ical(ical.as_bytes()).unwrap();
        assert_eq!(back.end, event.end, "{start} {end}");
    }

    // NOTE: one instant, spelled in two zones as Google may return it.
    let google = GcalEvent {
        start: Some(GcalEventDateTime {
            date_time: Some(String::from("2026-08-14T11:00:00+02:00")),
            time_zone: Some(String::from("Europe/Paris")),
            ..Default::default()
        }),
        end: Some(GcalEventDateTime {
            date_time: Some(String::from("2026-08-14T09:00:00Z")),
            time_zone: Some(String::from("UTC")),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(!google.to_ical().contains("DTEND"));
}

#[test]
fn a_stashed_end_never_comes_back() {
    let alarm = concat!(
        "BEGIN:VALARM\r\n",
        "ACTION:AUDIO\r\n",
        "TRIGGER:-PT5M\r\n",
        "REPEAT:1\r\n",
        "DURATION:PT5M\r\n",
        "END:VALARM\r\n",
    );

    let zero_length = CALENDAR
        .replace(
            "DTEND:20260814T100000Z",
            "DTEND:20260814T090000Z\r\nDURATION:-PT1H",
        )
        .replace("END:VEVENT", &format!("{alarm}END:VEVENT"));
    let event = GcalEvent::from_ical(zero_length.as_bytes()).unwrap();
    let ical = event.to_ical();
    assert!(!ical.contains("DTEND"), "{ical}");
    assert!(!ical.contains("DURATION:-PT1H"), "{ical}");
    assert!(ical.contains(alarm), "{ical}");

    let floating = CALENDAR.replace(
        "DTEND:20260814T100000Z",
        "DTEND:20260814T100000\r\nDURATION:PT1H30M",
    );
    let ical = GcalEvent::from_ical(floating.as_bytes()).unwrap().to_ical();
    assert_eq!(ical.matches("DTEND").count(), 1, "{ical}");
    assert!(ical.contains("DTEND:20260814T103000Z\r\n"), "{ical}");
}

/// A UTC-stamped event references no zone and so owes none, while
/// one written in Google's own web UI, a wall time under an IANA
/// name with no stash to splice back, owes the definition.
#[test]
fn a_named_zone_arrives_with_the_definition_it_references() {
    assert!(!event().to_ical().contains("BEGIN:VTIMEZONE"));

    let zoned = GcalEvent {
        ical_uid: Some(String::from("google-made@google.com")),
        start: Some(GcalEventDateTime {
            date_time: Some(String::from("2024-07-14T12:00:00-04:00")),
            time_zone: Some(String::from("America/New_York")),
            ..Default::default()
        }),
        end: Some(GcalEventDateTime {
            date_time: Some(String::from("2024-07-14T13:00:00-04:00")),
            time_zone: Some(String::from("America/New_York")),
            ..Default::default()
        }),
        ..Default::default()
    };

    let ical = zoned.to_ical();
    assert!(ical.contains("DTSTART;TZID=America/New_York:20240714T120000\r\n"));
    assert!(ical.contains("TZID:America/New_York\r\n"), "{ical}");

    assert!(ical.find("BEGIN:VTIMEZONE").unwrap() < ical.find("BEGIN:VEVENT").unwrap());
    assert_eq!(ical.matches("BEGIN:VTIMEZONE").count(), 1);
}

/// A TZID reaches the document through more than the boundaries: an
/// EXDATE or an RDATE is spliced back verbatim. Collecting only the
/// zones the boundaries named would leave those dangling, their
/// definition being no longer stashed either.
#[test]
fn a_zone_named_by_a_stashed_line_is_defined_too() {
    let raw = CALENDAR.replace(
        "BEGIN:VEVENT\r\n",
        concat!(
            "BEGIN:VTIMEZONE\r\n",
            "TZID:Europe/Paris\r\n",
            "BEGIN:STANDARD\r\n",
            "DTSTART:19701025T030000\r\n",
            "TZOFFSETFROM:+0200\r\n",
            "TZOFFSETTO:+0100\r\n",
            "END:STANDARD\r\n",
            "END:VTIMEZONE\r\n",
            "BEGIN:VEVENT\r\n",
            "EXDATE;TZID=Europe/Paris:20260821T110000\r\n",
        ),
    );

    let event = GcalEvent::from_ical(raw.as_bytes()).unwrap();
    let ical = event.to_ical();

    assert!(ical.contains("EXDATE;TZID=Europe/Paris:"), "{ical}");
    assert!(ical.contains("TZID:Europe/Paris\r\n"), "{ical}");
}

/// A folded line is one logical line split across several physical
/// ones, so a zone name can straddle the break: reading the
/// physical lines would see half a name and miss the reference.
#[test]
fn a_zone_named_across_a_fold_is_still_seen() {
    let folded = concat!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//X//EN\r\n",
        "BEGIN:VEVENT\r\nUID:folded@example.org\r\n",
        "DTSTAMP:20260101T000000Z\r\n",
        "DTSTART:20260814T090000Z\r\nDTEND:20260814T100000Z\r\n",
        "RECURRENCE-ID;TZID=Europe/\r\n Paris:20260814T110000\r\n",
        "END:VEVENT\r\nEND:VCALENDAR\r\n",
    );

    let event = GcalEvent::from_ical(folded.as_bytes()).unwrap();
    assert!(event.to_ical().contains("TZID:Europe/Paris\r\n"));
}

#[test]
fn an_offset_less_boundary_never_takes_the_server_zone() {
    // NOTE: a TZID names wall time, so relabelling it would move the
    // event; only a self-describing UTC stamp may be relabelled.
    let mut current = event();
    current.start = Some(GcalEventDateTime {
        date_time: Some(String::from("2026-10-20T07:00:00Z")),
        time_zone: Some(String::from("Europe/Paris")),
        ..Default::default()
    });

    let zoned = CALENDAR.replace(
        "DTSTART:20260814T090000Z",
        "DTSTART;TZID=America/New_York:20260814T090000",
    );
    let merged = GcalEvent::from_ical(zoned.as_bytes())
        .unwrap()
        .merge(&current);

    let start = merged.start.as_ref().unwrap();
    assert_eq!(start.date_time.as_deref(), Some("2026-08-14T09:00:00"));
    assert_eq!(start.time_zone.as_deref(), Some("America/New_York"));
}

#[test]
fn a_zoned_stamp_keeps_its_zone_so_a_series_expands_where_it_should() {
    let mut event = event();
    event.start = Some(GcalEventDateTime {
        date_time: Some(String::from("2026-08-14T09:00:00+02:00")),
        time_zone: Some(String::from("Europe/Paris")),
        ..Default::default()
    });

    let ical = event.to_ical();
    assert!(
        ical.contains("DTSTART;TZID=Europe/Paris:20260814T090000\r\n"),
        "{ical}"
    );

    // NOTE: back out offset-less, the form Google reads as wall
    // time in the named zone.
    let start = GcalEvent::from_ical(ical.as_bytes())
        .unwrap()
        .start
        .unwrap();
    assert_eq!(start.date_time.as_deref(), Some("2026-08-14T09:00:00"));
    assert_eq!(start.time_zone.as_deref(), Some("Europe/Paris"));
}

/// A weekly series of four from 15 March 2027 at 09:00 in Paris, its
/// boundaries spelled `start` and `end`.
fn weekly(start: &str, end: &str) -> GcalEvent {
    GcalEvent {
        id: Some(String::from("w1")),
        ical_uid: Some(String::from("weekly@x.org")),
        start: paris(start),
        end: paris(end),
        recurrence: vec![String::from("RRULE:FREQ=WEEKLY;COUNT=4")],
        ..Default::default()
    }
}

/// The occurrences of `uid` a client expands from `document`, in UTC,
/// each saying whether an override placed it.
fn occurrences(document: &str, uid: &str) -> Vec<(String, bool)> {
    let cst = IcalCst::parse(document.as_bytes()).unwrap();
    let calendar = cst.decode();
    let zones = tzdb::zones(&calendar.components, 2027);

    IcalRecurTimeline::of_uid(&calendar.components, uid, &zones)
        .expand(i64::MIN, i64::MAX)
        .map(|occurrence| {
            let start = Timestamp::from_second(occurrence.start).unwrap();
            (start.to_string(), occurrence.over)
        })
        .collect()
}

/// What Google returns for the series from a calendar in UTC (a `Z`),
/// in New York (its offset) and in Paris: the instant rendered in the
/// calendar's zone, the event's own zone beside it.
#[test]
fn a_stamp_reads_as_wall_time_in_the_zone_google_names() {
    for (start, end) in [
        ("2027-03-15T08:00:00Z", "2027-03-15T09:00:00Z"),
        ("2027-03-15T04:00:00-04:00", "2027-03-15T05:00:00-04:00"),
        ("2027-03-15T09:00:00+01:00", "2027-03-15T10:00:00+01:00"),
    ] {
        let ical = weekly(start, end).to_ical();

        for line in [
            "DTSTART;TZID=Europe/Paris:20270315T090000\r\n",
            "DTEND;TZID=Europe/Paris:20270315T100000\r\n",
            "RRULE:FREQ=WEEKLY;COUNT=4\r\n",
            "TZID:Europe/Paris\r\n",
        ] {
            assert!(ical.contains(line), "{start}: no {line:?} in:\n{ical}");
        }

        // NOTE: expanded as a client expands it, the series keeps
        // 09:00 in Paris across the change of 28 March, as Google's
        // own instances do.
        assert_eq!(
            occurrences(&ical, "weekly@x.org"),
            [
                (String::from("2027-03-15T08:00:00Z"), false),
                (String::from("2027-03-22T08:00:00Z"), false),
                (String::from("2027-03-29T07:00:00Z"), false),
                (String::from("2027-04-05T07:00:00Z"), false),
            ],
            "{start}"
        );
    }
}

/// The series above with its 29 March occurrence moved to 11:00, both
/// as Google returns them from a calendar in UTC.
#[test]
fn an_override_names_its_occurrence_in_the_zone_of_its_series() {
    let master = weekly("2027-03-15T08:00:00Z", "2027-03-15T09:00:00Z");
    let exception = GcalEvent {
        id: Some(String::from("w1_20270329T070000Z")),
        ical_uid: Some(String::from("weekly@x.org")),
        recurring_event_id: Some(String::from("w1")),
        original_start_time: paris("2027-03-29T07:00:00Z"),
        start: paris("2027-03-29T09:00:00Z"),
        end: paris("2027-03-29T10:00:00Z"),
        ..Default::default()
    };

    let document = master.to_ical_series(&[&exception]);

    for line in [
        "RECURRENCE-ID;TZID=Europe/Paris:20270329T090000\r\n",
        "DTSTART;TZID=Europe/Paris:20270329T110000\r\n",
    ] {
        assert!(document.contains(line), "no {line:?} in:\n{document}");
    }

    // NOTE: the override takes the place of the occurrence it names
    // rather than standing beside it.
    assert_eq!(
        occurrences(&document, "weekly@x.org"),
        [
            (String::from("2027-03-15T08:00:00Z"), false),
            (String::from("2027-03-22T08:00:00Z"), false),
            (String::from("2027-03-29T09:00:00Z"), true),
            (String::from("2027-04-05T07:00:00Z"), false),
        ]
    );

    let series = GcalEventSeries::from_ical(document.as_bytes()).unwrap();
    let [instance] = series.instances.as_slice() else {
        panic!("one instance: {:?}", series.instances);
    };
    assert!(instance.replaces(&exception), "{instance:?}");
}

/// A zone the bundled database does not know cannot place an instant
/// on its wall clock: the instant stays, in UTC. A time without offset
/// already is wall time there, and keeps its TZID.
#[test]
fn a_zone_the_database_does_not_know_keeps_the_instant() {
    let at = |date_time: &str| GcalEvent {
        start: Some(GcalEventDateTime {
            date_time: Some(String::from(date_time)),
            time_zone: Some(String::from("Mars/Olympus_Mons")),
            ..Default::default()
        }),
        ..Default::default()
    };

    for stamp in ["2027-03-15T08:00:00Z", "2027-03-15T10:00:00+02:00"] {
        let ical = at(stamp).to_ical();
        assert!(
            ical.contains("DTSTART:20270315T080000Z\r\n"),
            "{stamp}: {ical}"
        );
        assert!(!ical.contains("TZID"), "{stamp}: {ical}");
    }

    let ical = at("2027-03-15T10:00:00").to_ical();
    assert!(
        ical.contains("DTSTART;TZID=Mars/Olympus_Mons:20270315T100000\r\n"),
        "{ical}"
    );
}

#[test]
fn a_second_projection_reproduces_the_first_one_byte_for_byte() {
    let once = event().to_ical();
    let twice = GcalEvent::from_ical(once.as_bytes()).unwrap().to_ical();

    assert_eq!(once, twice);
}

#[test]
fn a_non_vevent_component_is_refused_by_name() {
    let todo = concat!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//x//y//EN\r\n",
        "BEGIN:VTODO\r\nUID:1\r\nDTSTAMP:20260101T000000Z\r\n",
        "SUMMARY:Not an event\r\nEND:VTODO\r\nEND:VCALENDAR\r\n",
    );

    let err = GcalEvent::from_ical(todo.as_bytes())
        .unwrap_err()
        .to_string();
    assert!(err.contains("VTODO"), "unexpected error: {err}");
}

#[test]
fn each_entry_point_is_minted_as_a_conference_and_dropped_on_the_way_back() {
    let mut event = event();
    event.conference_data = Some(meet());

    let document = event.to_ical();
    // NOTE: a line past 75 octets may come folded (RFC 5545 3.1).
    let unfolded = document.replace("\r\n ", "");

    assert!(
        unfolded.contains(
            "CONFERENCE;VALUE=URI;FEATURE=AUDIO,VIDEO;LABEL=meet.example.org/abc-defg-hij:https://meet.example.org/abc-defg-hij\r\n"
        ),
        "{document}"
    );
    assert!(
        unfolded.contains(
            "CONFERENCE;VALUE=URI;FEATURE=PHONE;LABEL=+33 1 00 00 00 00:tel:+33-1-00-00-00-00\r\n"
        ),
        "{document}"
    );
    assert!(!document.contains("X-GOOGLE-CONFERENCE"), "{document}");

    let back = GcalEvent::from_ical(document.as_bytes()).unwrap();
    assert_eq!(back.conference_data, None);
    assert!(!format!("{:?}", back.extended_properties).contains("CONFERENCE"));
}

#[test]
fn a_conference_minted_under_its_former_name_is_dropped_too() {
    let legacy = CALENDAR.replace(
        "SUMMARY:Stand-up\r\n",
        "SUMMARY:Stand-up\r\nX-GOOGLE-CONFERENCE:https://meet.example.org/x\r\n",
    );
    let event = GcalEvent::from_ical(legacy.as_bytes()).unwrap();
    assert!(!format!("{:?}", event.extended_properties).contains("X-GOOGLE-CONFERENCE"));
}

#[test]
fn an_online_meeting_asked_for_becomes_a_stable_meet_request() {
    let asked = CALENDAR.replace(
        "SUMMARY:Stand-up\r\n",
        "SUMMARY:Stand-up\r\nX-PIMDIR-ONLINE-MEETING:TRUE\r\n",
    );
    let event = GcalEvent::from_ical(asked.as_bytes()).unwrap();

    let request = event
        .conference_data
        .as_ref()
        .and_then(|conference| conference.create_request.as_ref())
        .expect("a create request");
    assert_eq!(
        request
            .conference_solution_key
            .as_ref()
            .and_then(|key| key.solution_type.as_ref()),
        Some(&GcalConferenceSolutionType::HangoutsMeet)
    );
    let id = request.request_id.clone().unwrap();
    assert!(id.starts_with("pimdir-"), "{id}");
    assert!(!format!("{:?}", event.extended_properties).contains("ONLINE-MEETING"));

    // NOTE: the same document asks again with the same id, so Google
    // replays the meeting instead of minting a second one.
    let again = GcalEvent::from_ical(asked.as_bytes()).unwrap();
    assert_eq!(
        again
            .conference_data
            .unwrap()
            .create_request
            .unwrap()
            .request_id,
        Some(id.clone())
    );

    let restamped = asked.replace("DTSTAMP:20260101T000000Z", "DTSTAMP:20260102T000000Z");
    let other = GcalEvent::from_ical(restamped.as_bytes()).unwrap();
    assert_ne!(
        other
            .conference_data
            .unwrap()
            .create_request
            .unwrap()
            .request_id,
        Some(id)
    );

    let declined = CALENDAR.replace(
        "SUMMARY:Stand-up\r\n",
        "SUMMARY:Stand-up\r\nX-PIMDIR-ONLINE-MEETING:FALSE\r\n",
    );
    let event = GcalEvent::from_ical(declined.as_bytes()).unwrap();
    assert_eq!(event.conference_data, None);
    assert!(!format!("{:?}", event.extended_properties).contains("ONLINE-MEETING"));
}

#[test]
fn a_merge_keeps_the_conference_the_server_holds() {
    let mut current = event();
    current.conference_data = Some(meet());

    let merged = event().merge(&current);
    assert_eq!(merged.conference_data, Some(meet()));

    // NOTE: asking again for a meeting the event already has creates
    // none (Annex B.1: only a component the current one lacks).
    let asked = CALENDAR.replace(
        "SUMMARY:Stand-up\r\n",
        "SUMMARY:Stand-up\r\nX-PIMDIR-ONLINE-MEETING:TRUE\r\n",
    );
    let merged = GcalEvent::from_ical(asked.as_bytes())
        .unwrap()
        .merge(&current);
    assert_eq!(merged.conference_data, Some(meet()));

    let merged = GcalEvent::from_ical(asked.as_bytes())
        .unwrap()
        .merge(&event());
    assert!(merged.conference_data.unwrap().create_request.is_some());
}

#[test]
fn an_alarm_google_cannot_model_stays_in_the_stash() {
    let absolute = CALENDAR.replace("TRIGGER:-PT15M", "TRIGGER;VALUE=DATE-TIME:20260814T084500Z");
    let event = GcalEvent::from_ical(absolute.as_bytes()).unwrap();

    assert_eq!(event.reminders.as_ref().unwrap().use_default, Some(true));
    assert!(event.reminders.as_ref().unwrap().overrides.is_empty());

    let stash = event.to_ical();
    assert!(stash.contains("TRIGGER;VALUE=DATE-TIME:20260814T084500Z\r\n"));
}

#[test]
fn an_exception_names_the_instance_it_replaces() {
    let mut exception = event();
    exception.recurrence.clear();
    exception.recurring_event_id = Some(String::from("master-1"));
    exception.original_start_time = Some(GcalEventDateTime {
        date_time: Some(String::from("2026-08-11T09:00:00Z")),
        time_zone: Some(String::from("UTC")),
        ..Default::default()
    });

    let ical = exception.to_ical();

    assert!(
        ical.contains("RECURRENCE-ID:20260811T090000Z\r\n"),
        "{ical}"
    );
}

#[test]
fn a_series_and_its_exception_fold_into_one_resource() {
    let mut master = event();
    master.id = Some(String::from("master-1"));

    let mut exception = event();
    exception.id = Some(String::from("master-1_20260811T090000Z"));
    exception.ical_uid = Some(String::from("minted-by-google@google.com"));
    exception.recurrence.clear();
    exception.summary = Some(String::from("Stand-up moved"));
    exception.recurring_event_id = Some(String::from("master-1"));
    exception.original_start_time = Some(GcalEventDateTime {
        date_time: Some(String::from("2026-08-11T09:00:00Z")),
        time_zone: Some(String::from("UTC")),
        ..Default::default()
    });

    let document = master.to_ical_series(&[&exception]);

    // NOTE: one resource, two components, and the one UID RFC 4791
    // 4.1 allows a resource to carry.
    assert_eq!(document.matches("BEGIN:VEVENT\r\n").count(), 2);
    assert_eq!(document.matches("BEGIN:VCALENDAR\r\n").count(), 1);
    assert_eq!(
        document.matches("UID:event-1@example.org\r\n").count(),
        2,
        "{document}"
    );
    assert!(!document.contains("minted-by-google@google.com"));

    assert!(document.contains("RRULE:FREQ=WEEKLY;COUNT=4\r\n"));
    assert!(document.contains("RECURRENCE-ID:20260811T090000Z\r\n"));
    assert!(document.contains("SUMMARY:Stand-up moved\r\n"));

    // NOTE: a whole component, not a run of lines.
    assert_eq!(document.matches("END:VEVENT\r\n").count(), 2);
}

#[test]
fn a_folded_exception_gets_the_zone_it_names_defined() {
    let mut master = event();
    master.id = Some(String::from("master-1"));

    let mut exception = event();
    exception.recurrence.clear();
    exception.recurring_event_id = Some(String::from("master-1"));
    exception.original_start_time = Some(GcalEventDateTime {
        date_time: Some(String::from("2026-08-11T09:00:00Z")),
        time_zone: Some(String::from("UTC")),
        ..Default::default()
    });
    exception.start = Some(GcalEventDateTime {
        date_time: Some(String::from("2026-08-11T14:00:00+02:00")),
        time_zone: Some(String::from("Europe/Paris")),
        ..Default::default()
    });

    let document = master.to_ical_series(&[&exception]);

    // NOTE: RFC 5545 3.2.19, so a TZID the master never named still
    // owes a VTIMEZONE minted over the folded document.
    assert!(document.contains("TZID=Europe/Paris"), "{document}");
    assert!(document.contains("TZID:Europe/Paris\r\n"), "{document}");
}

#[test]
fn a_document_holding_one_occurrence_reads_as_that_instance() {
    let document = format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{OVERRIDE}END:VCALENDAR\r\n");

    let instance = GcalEvent::from_ical(document.as_bytes()).unwrap();

    let original = instance.original_start_time.as_ref().unwrap();
    assert_eq!(original.date_time.as_deref(), Some("2026-08-11T09:00:00"));
    assert_eq!(original.time_zone.as_deref(), Some("Europe/Paris"));
    assert_eq!(instance.summary.as_deref(), Some("Stand-up moved"));
    assert!(instance.recurrence.is_empty());
    assert!(
        instance.extended_properties.is_none(),
        "the identity is not stashed: {:?}",
        instance.extended_properties
    );
    assert!(
        instance
            .to_ical()
            .contains("RECURRENCE-ID;TZID=Europe/Paris:20260811T090000\r\n")
    );
}

#[test]
fn a_series_reads_as_its_master_whatever_comes_first() {
    let document = CALENDAR.replace("BEGIN:VEVENT\r\n", &format!("{OVERRIDE}BEGIN:VEVENT\r\n"));

    let master = GcalEvent::from_ical(document.as_bytes()).unwrap();

    assert_eq!(master, event());
}

#[test]
fn a_merge_keeps_the_instance_the_server_names() {
    let document = format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{OVERRIDE}END:VCALENDAR\r\n");
    let original = GcalEventDateTime {
        date_time: Some(String::from("2026-08-11T09:00:00+02:00")),
        time_zone: Some(String::from("Europe/Paris")),
        ..Default::default()
    };
    let current = GcalEvent {
        id: Some(String::from("master-1_20260811T070000Z")),
        recurring_event_id: Some(String::from("master-1")),
        original_start_time: Some(original.clone()),
        ..Default::default()
    };

    let merged = GcalEvent::from_ical(document.as_bytes())
        .unwrap()
        .merge(&current);

    assert_eq!(merged.id, current.id);
    assert_eq!(merged.recurring_event_id.as_deref(), Some("master-1"));
    assert_eq!(merged.original_start_time, Some(original));
    assert_eq!(merged.summary.as_deref(), Some("Stand-up moved"));
}

/// A daily series of four from 23 November at 14:00 in Paris, its
/// 25 November occurrence excluded, `extra` in its master and
/// `overrides` after it.
fn series(extra: &str, overrides: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nX-WR-CALNAME:Work\r\nBEGIN:VEVENT\r\n\
         UID:series@x.org\r\nDTSTAMP:20261115T090000Z\r\n\
         DTSTART;TZID=Europe/Paris:20261123T140000\r\n\
         DTEND;TZID=Europe/Paris:20261123T150000\r\n\
         RRULE:FREQ=DAILY;COUNT=4\r\nEXDATE;TZID=Europe/Paris:20261125T140000\r\n\
         SUMMARY:Review\r\n{extra}END:VEVENT\r\n{overrides}END:VCALENDAR\r\n"
    )
}

/// The occurrence `recurrence_id` names, moved to 24 November at 16:00.
fn moved(recurrence_id: &str) -> String {
    format!(
        "BEGIN:VEVENT\r\nUID:series@x.org\r\nDTSTAMP:20261115T090000Z\r\n\
         {recurrence_id}\r\nDTSTART;TZID=Europe/Paris:20261124T160000\r\n\
         DTEND;TZID=Europe/Paris:20261124T170000\r\nSUMMARY:Review\r\n\
         END:VEVENT\r\n"
    )
}

/// An instance of the series as Google lists it, originally starting
/// at `original`.
fn listed(original: GcalEventDateTime) -> GcalEvent {
    GcalEvent {
        id: Some(String::from("m1_20261124T130000Z")),
        recurring_event_id: Some(String::from("m1")),
        original_start_time: Some(original),
        ..Default::default()
    }
}

/// A listed original start at a date-time, in `zone`.
fn at(date_time: &str, zone: &str) -> GcalEventDateTime {
    GcalEventDateTime {
        date_time: Some(String::from(date_time)),
        time_zone: Some(String::from(zone)),
        ..Default::default()
    }
}

#[test]
fn a_series_carries_its_override_to_its_instance() {
    let document = series("", &moved(PARIS_24));

    let series = GcalEventSeries::from_ical(document.as_bytes()).unwrap();

    assert_eq!(
        series.master,
        GcalEvent::from_ical(document.as_bytes()).unwrap()
    );
    assert_eq!(
        series.master.recurrence,
        [
            "RRULE:FREQ=DAILY;COUNT=4",
            "EXDATE;TZID=Europe/Paris:20261125T140000"
        ]
    );
    assert!(series.left_out.is_empty(), "{:?}", series.left_out);
    let [instance] = series.instances.as_slice() else {
        panic!("one instance: {:?}", series.instances);
    };

    let original = instance.original_start_time.as_ref().unwrap();
    assert_eq!(original.date_time.as_deref(), Some("2026-11-24T14:00:00"));
    assert_eq!(original.time_zone.as_deref(), Some("Europe/Paris"));
    let start = instance.start.as_ref().unwrap();
    assert_eq!(start.date_time.as_deref(), Some("2026-11-24T16:00:00"));
    assert!(instance.recurrence.is_empty());
    assert!(
        instance.extended_properties.is_none(),
        "the calendar remainder stays with the master: {:?}",
        instance.extended_properties
    );
}

#[test]
fn an_instance_finds_the_occurrence_it_replaces() {
    for recurrence_id in [PARIS_24, "RECURRENCE-ID:20261124T130000Z"] {
        let document = series("", &moved(recurrence_id));
        let series = GcalEventSeries::from_ical(document.as_bytes()).unwrap();
        let [instance] = series.instances.as_slice() else {
            panic!("one instance: {:?}", series.instances);
        };

        let current = listed(at("2026-11-24T14:00:00+01:00", "Europe/Paris"));
        assert!(instance.replaces(&current), "{recurrence_id}");
        assert!(instance.replaces(&listed(at("2026-11-24T13:00:00Z", "UTC"))));
        assert!(!instance.replaces(&listed(at("2026-11-25T14:00:00+01:00", "Europe/Paris"))));
        assert!(!instance.replaces(&GcalEvent::default()));
        assert_eq!(
            instance.instance_window(),
            Some((
                String::from("2026-11-23T00:00:00Z"),
                String::from("2026-11-26T00:00:00Z")
            ))
        );

        let merged = instance.clone().merge(&current);
        assert_eq!(merged.id, current.id);
        assert_eq!(merged.original_start_time, current.original_start_time);
        assert_eq!(merged.start, instance.start);
    }

    let all_day = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:days@x.org\r\n\
        DTSTART;VALUE=DATE:20261123\r\nDTEND;VALUE=DATE:20261124\r\n\
        RRULE:FREQ=DAILY;COUNT=4\r\nSUMMARY:Off\r\nEND:VEVENT\r\n\
        BEGIN:VEVENT\r\nUID:days@x.org\r\nRECURRENCE-ID;VALUE=DATE:20261124\r\n\
        DTSTART;VALUE=DATE:20261125\r\nDTEND;VALUE=DATE:20261126\r\n\
        SUMMARY:Off, moved\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let series = GcalEventSeries::from_ical(all_day.as_bytes()).unwrap();
    let [instance] = series.instances.as_slice() else {
        panic!("one instance: {:?}", series.instances);
    };
    let on = |date: &str| {
        listed(GcalEventDateTime {
            date: Some(String::from(date)),
            ..Default::default()
        })
    };

    assert!(instance.replaces(&on("2026-11-24")));
    assert!(!instance.replaces(&on("2026-11-25")));
    assert!(!instance.replaces(&listed(at("2026-11-24T00:00:00Z", "UTC"))));
}

#[test]
fn what_google_cannot_hold_of_a_series_is_named() {
    let ranged = moved("RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Paris:20261126T140000");
    let floating = moved("RECURRENCE-ID:20261123T140000");
    let document = series("", &format!("{}{ranged}{floating}", moved(PARIS_24)));

    let cut = GcalEventSeries::from_ical(document.as_bytes()).unwrap();

    assert_eq!(cut.instances.len(), 1, "{:?}", cut.instances);
    let named: Vec<(&str, &str)> = cut
        .left_out
        .iter()
        .map(|unit| {
            let first = unit.first().map(String::as_str).unwrap_or_default();
            let recurrence_id = unit
                .iter()
                .find(|line| line.starts_with("RECURRENCE-ID"))
                .map(String::as_str)
                .unwrap_or_default();
            (first, recurrence_id)
        })
        .collect();
    assert_eq!(
        named,
        [
            (
                "BEGIN:VEVENT",
                "RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Paris:20261126T140000"
            ),
            ("BEGIN:VEVENT", "RECURRENCE-ID:20261123T140000"),
        ]
    );

    let lone = document.replace(
        "RRULE:FREQ=DAILY;COUNT=4\r\nEXDATE;TZID=Europe/Paris:20261125T140000\r\n",
        "",
    );
    let lone = GcalEventSeries::from_ical(lone.as_bytes()).unwrap();
    assert!(lone.instances.is_empty(), "{:?}", lone.instances);
    assert_eq!(lone.left_out.len(), 3, "{:?}", lone.left_out);

    let wide: String = (0..40)
        .map(|index| format!("X-WIDE-{index}:{}\r\n", "a".repeat(1000)))
        .collect();
    let full = series(&wide, &moved(PARIS_24));
    let full = GcalEventSeries::from_ical(full.as_bytes()).unwrap();
    assert_eq!(full.instances.len(), 1, "{:?}", full.instances);
    assert!(full.master.extended_properties.is_some());
    assert!(
        full.left_out
            .iter()
            .any(|unit| unit.first().is_some_and(|line| line.starts_with("X-WIDE-"))),
        "{:?}",
        full.left_out
    );
}

#[test]
fn a_folded_recurrence_line_is_sent_unfolded() {
    let exdate = format!("EXDATE:{}", ["20260821T090000Z"; 8].join(","));
    let calendar = CALENDAR.replace(
        "CATEGORIES:work,daily\r\n",
        &format!("{}\r\n {}\r\n", &exdate[..70], &exdate[70..]),
    );

    let event = GcalEvent::from_ical(calendar.as_bytes()).unwrap();
    assert_eq!(
        event.recurrence,
        vec![String::from("RRULE:FREQ=WEEKLY;COUNT=4"), exdate.clone()]
    );

    // NOTE: the API returns the line whole, whatever its width.
    let ical = event.to_ical();
    assert!(ical.lines().all(|line| line.len() <= 75), "{ical}");
    assert!(logical_lines(&ical).contains(&exdate), "{ical}");
}

#[test]
fn a_document_without_alarm_leaves_the_reminders_as_the_server_has_them() {
    let popup = GcalEventReminder {
        method: Some(GcalEventReminderMethod::Popup),
        minutes: Some(10),
    };
    let reminders = |use_default: bool, overrides: &[GcalEventReminder]| {
        Some(GcalEventReminders {
            use_default: Some(use_default),
            overrides: overrides.to_vec(),
        })
    };
    let silent = CALENDAR.replace(
        "BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nDESCRIPTION:Reminder\r\nEND:VALARM\r\n",
        "",
    );

    // NOTE: turned off on the server, the reminders stay off through
    // the round trip of a document that never held an alarm.
    let mut current = event();
    current.reminders = reminders(false, &[]);
    let document = current.to_ical();
    assert!(!document.contains("VALARM"), "{document}");

    let merged = GcalEvent::from_ical(document.as_bytes())
        .unwrap()
        .merge(&current);
    assert_eq!(merged.reminders, reminders(false, &[]));

    // NOTE: on the calendar's defaults, they stay on them.
    current.reminders = reminders(true, &[]);
    let merged = GcalEvent::from_ical(silent.as_bytes())
        .unwrap()
        .merge(&current);
    assert_eq!(merged.reminders, reminders(true, &[]));

    // NOTE: an alarm taken out of the document is a reminder taken
    // off the event, not the calendar's defaults coming back.
    current.reminders = reminders(false, core::slice::from_ref(&popup));
    let merged = GcalEvent::from_ical(silent.as_bytes())
        .unwrap()
        .merge(&current);
    assert_eq!(merged.reminders, reminders(false, &[]));

    // NOTE: an alarm in the document wins whatever the server holds.
    for current_reminders in [reminders(true, &[]), reminders(false, &[]), None] {
        current.reminders = current_reminders;
        let merged = GcalEvent::from_ical(CALENDAR.as_bytes())
            .unwrap()
            .merge(&current);
        let merged = merged.reminders.unwrap();
        assert_eq!(merged.use_default, Some(false));
        assert_eq!(merged.overrides[0].minutes, Some(15));
    }
}

#[test]
fn a_value_this_crate_does_not_know_comes_from_the_server_copy() {
    let unknown = || String::from("somethingNew");

    let mut current = event();
    current.status = Some(GcalEventStatus::Unknown(unknown()));
    current.transparency = Some(GcalEventTransparency::Unknown(unknown()));
    current.visibility = Some(GcalEventVisibility::Unknown(unknown()));
    current.attendees[0].response_status =
        Some(GcalEventAttendeeResponseStatus::Unknown(unknown()));
    current
        .reminders
        .as_mut()
        .unwrap()
        .overrides
        .push(GcalEventReminder {
            method: Some(GcalEventReminderMethod::Unknown(unknown())),
            minutes: Some(5),
        });

    let document = current.to_ical();
    assert!(!document.contains("somethingNew"), "{document}");
    assert!(!document.contains("STATUS"), "{document}");
    assert_eq!(document.matches("BEGIN:VALARM").count(), 1, "{document}");

    let merged = GcalEvent::from_ical(document.as_bytes())
        .unwrap()
        .merge(&current);
    assert_eq!(merged.status, current.status);
    assert_eq!(merged.transparency, current.transparency);
    assert_eq!(merged.visibility, current.visibility);
    assert_eq!(merged.attendees, current.attendees);
    assert_eq!(merged.reminders, current.reminders);

    // NOTE: a value the document does give wins.
    let edited = document.replace("SEQUENCE:3\r\n", "SEQUENCE:3\r\nSTATUS:TENTATIVE\r\n");
    let merged = GcalEvent::from_ical(edited.as_bytes())
        .unwrap()
        .merge(&current);
    assert_eq!(merged.status, Some(GcalEventStatus::Tentative));
}
