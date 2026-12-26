---
cairn: delta
change: calendars-on-io-pim
---

# Delta

Into cairn/spec/pim.md, a new file.

## ADDED Requirements

### Requirement: The binding is the configuration
With the `pim` feature, which implies `client` and `ical`, `pim::GcalPimConfig` (the ALPN protocols, a `NetProfile`) SHALL implement io-pim's `PimBackend` with `type Session = GcalSession`, `PimSessionOpen`, `PimCapabilities` and the nine calendar capabilities Google serves, in their `Send` variant. It SHALL hold no session and no secret, and build with no std. `session_open` SHALL send nothing: the session carries `Bearer` and the token given in clear, the profile and the ALPN protocols. `session_keep` SHALL do nothing and `session_close` close the connections. `event_search` SHALL keep the refusal of the contract and be left out of the declaration, the caller matching the events it lists.

#### Scenario: A search
- GIVEN a session opened by the binding
- WHEN `event_search` runs
- THEN it fails coded `unsupported` and no request is sent

### Requirement: Calendars are the entries of the calendar list
`calendar_list` SHALL read every page of the calendar list and give each entry in the order of Google, under its `summaryOverride`, else its `summary`, else its id, an empty description being none, its colour the `backgroundColor`, the primary calendar the default one. `calendar_create` SHALL insert the calendar, then set the colour on its entry (`colorRgbFormat=true`); a colour refused SHALL fail with the code of the refusal, naming the calendar, which stays. `calendar_update` SHALL patch the calendar when a name or a description is given, a description cleared being sent empty, then the entry when a colour is, and send nothing for what is kept. `calendar_delete` SHALL delete the calendar.

An id given to a creation SHALL be refused coded `unsupported`, and a colour cleared by an update coded `backend`, before any request.

#### Scenario: A colour cleared with a new name
- GIVEN a calendar
- WHEN `calendar_update` runs with a name and a colour cleared
- THEN it fails and no request is sent, the calendar keeping its name

### Requirement: A series and its occurrences are one item
`event_list` and `event_get` SHALL give a series and the occurrences that differ from it as one iCalendar, under the id and the etag of the series. A listing SHALL gather them across the pages it reads, whichever comes first; an occurrence whose series is on none of them SHALL be an item of its own. `event_get` SHALL read the event, then, for a series, every page of the events of its `UID`, those of another series left out. A cancelled event SHALL be not found.

#### Scenario: An occurrence before its series
- GIVEN a calendar listing an occurrence on its first page and its series on the second
- WHEN `event_list` runs with no `take`
- THEN one item holds both

### Requirement: A page of events counts the items
`event_list` SHALL read the events in pages of 250 and stop reading once they make the places before the page, the page and one more, which tells `more`. A window SHALL be asked of Google as `timeMin` and `timeMax`, its bounds in UTC, the end excluded, and a `UID` as `iCalUID`; both SHALL be read to the last page. A kind other than events SHALL give no item and send no request. A page Google refuses SHALL fail the whole listing.

#### Scenario: To-dos
- GIVEN any calendar
- WHEN `event_list` runs for to-dos
- THEN it gives no item and sends no request

### Requirement: An event is inserted or imported
`event_add` SHALL insert an event naming attendees and either no organizer or the calendar itself, mailing them all unless `send_updates` says otherwise, and an event with no `UID`, passing `send_updates` as given; it SHALL import any other, which keeps its `UID` and mails nobody. Mailing the attendees of an event someone else organizes SHALL be refused before any request. A `UID` the calendar holds SHALL be refused coded `item-duplicate`, nothing written.

#### Scenario: The copy of an invitation
- GIVEN an event organized by another address, with attendees
- WHEN `event_add` runs with `send_updates` set to `All`
- THEN it fails naming the organizer and no request is sent

### Requirement: Occurrences follow their series one by one
`event_add` and `event_update` SHALL write the series, then each occurrence of the contents over the instance Google lists in its place, merged onto it and under its etag. A cancelled occurrence Google does not list SHALL be skipped; any other SHALL fail. An occurrence refused to an addition SHALL delete the series, a series that could not be deleted being noted `SeriesLeft` with its id and the failure; refused to an update, it SHALL fail saying that the series is updated. The etag SHALL be given when no occurrence was written.

`event_update` SHALL merge the contents onto the event read first, and write it under the version given alone. `event_update` and `event_delete` SHALL send `sendUpdates` when it is given alone.

#### Scenario: An occurrence refused
- GIVEN Google refusing the occurrence of a series just created, then its deletion
- WHEN `event_add` runs
- THEN it fails with the code of the first refusal, and its notes give `SeriesLeft`

### Requirement: What Google cannot hold is noted
Each line, or component, the projection leaves out for want of room SHALL be noted `LeftOut`, by an addition and by an update, on the failure of either too. An online meeting asked in the contents SHALL be declared unsupported: the ask is sent without `conferenceDataVersion`, which Google ignores.

#### Scenario: Too many lines
- GIVEN an event whose unmanaged lines overflow the stash
- WHEN `event_add` runs
- THEN it succeeds and notes each line left out

### Requirement: The failures of the binding
A failure SHALL read as the `GcalSendError` it is under the code of the contract, its text then its sources, that error kept as its origin. The code SHALL be: `secret` for a 401; `rate-limited` for a 429 and for a 403 naming a rate limit or a quota, by reason or by message, the daily limit of unauthenticated requests aside; `permission-denied` for any other 403; `precondition-failed` for a 412; else `backend`. Over it, a 404 or a 410 on an event SHALL be `event-not-found`, and a 400 on the write of one `event-invalid`. A calendar Google does not hold SHALL be coded `backend`. Contents the projection refuses SHALL be coded `backend`, nothing sent.

`GcalPimConfig::error` SHALL give the same for a command the caller ran itself on the session, `GcalPimConfig::error_code` its code without taking the error, the codes of events aside.

#### Scenario: A burst
- GIVEN Google answering 403 with the reason `userRateLimitExceeded`
- WHEN any capability runs
- THEN it fails coded `rate-limited`

## MODIFIED Requirements

In cairn/spec/testing.md:

- **Two levels**: the unit tests of the binding live in src/pim/tests.rs, driven by hand over io-net's vocabulary; with the `pim` feature the live suite runs the binding through an endpoint, on a catalogue with io-process-std beside.

## REMOVED Requirements

None.
