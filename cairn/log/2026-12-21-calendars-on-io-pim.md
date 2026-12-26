---
cairn: log
change: calendars-on-io-pim
landed: 2026-12-21
---

# Calendars on io-pim

The feature `pim` adds `pim::GcalPimConfig`, the calendar capabilities of io-pim over Google Calendar, the search left out, taken from Calendula's adapter: same requests, same texts and codes, two texts aside which named a command and an option. No public item of the crate changed.

- `GcalPimConfig::error_code` gives the code of a request an application ran itself, without taking its error, so that its raw commands hold no table of their own.
- Spec: pim.md added; testing.md, the unit tests of the binding and its live case.
- Kept from Calendula, and doubtful: a page stops being read once its places are held, so an occurrence Google lists later than its series is missing from it; a window misses an occurrence moved out of it; an online meeting asked in the contents is never created; the check of a `UID` before an import is not atomic, the import overwriting an event added in between.
- The live case was compiled and not run.
