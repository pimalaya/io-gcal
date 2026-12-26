---
cairn: change
id: calendars-on-io-pim
status: landed
created: 2026-12-21
---

# Calendars on io-pim

## Why

Calendula moves onto io-pim's endpoints (its cairn, changes/on-endpoints), Google Calendar among them. The models are io-gpeople's binding and io-webdav's CalDAV one.

## What

A feature `pim` and `pim::GcalPimConfig`, which does what Calendula does on Google Calendar: the same requests in the same order, the same texts and codes.

## Decisions

- **One configuration, no `calendar` feature.** The library serves calendars alone, so `pim` pulls `ical`.
- **An id given to a creation is refused**, where Calendula's adapter dropped it with a warning, its capability check refusing it before.
- **Notes in place of warnings.** The lines left out are `LeftOut` and a series left behind `SeriesLeft`, on the error too.
- **No etag once an occurrence was written**, since it may have moved that of the series.
- **The search is left out** of the declaration, as in io-webdav: the application matches the events it lists.
- **Two texts name no command nor option any more**: that of a calendar created without its colour, and that of the attendees of someone else's event.
