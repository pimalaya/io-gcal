# I/O Google Calendar [![Documentation](https://img.shields.io/docsrs/io-gcal?style=flat&logo=docs.rs&logoColor=white)](https://docs.rs/io-gcal/latest/io_gcal) [![Coverage](https://img.shields.io/codecov/c/github/pimalaya/io-gcal/master?style=flat&logo=codecov&logoColor=white)](https://codecov.io/gh/pimalaya/io-gcal) [![Matrix](https://img.shields.io/badge/chat-%23pimalaya-blue?style=flat&logo=matrix&logoColor=white)](https://matrix.to/#/#pimalaya:matrix.org) [![Mastodon](https://img.shields.io/badge/news-%40pimalaya-blue?style=flat&logo=mastodon&logoColor=white)](https://fosstodon.org/@pimalaya) [![Sponsor](https://img.shields.io/badge/sponsor-pink?style=flat&logo=github-sponsors&logoColor=white)](https://pimalaya.org/sponsor/)

Google Calendar API client library for Rust

This library is composed of 2 layers, all no_std, behind the `client` feature (enabled by default):

- Low-level **I/O-free** coroutines on [io-free](https://github.com/pimalaya/io-free): `async fn`s containing the whole Calendar API logic, each asking [io-http](https://github.com/pimalaya/io-http)'s `HttpSend` of its host, usable anywhere
- High-level **commands**: `GcalRun` and `GcalRunAsync`, io-free's runners extended with one command per method, called on the application's `app!` catalogue with a `GcalSession` lent from command to command; the sockets, TLS and proxy belong to its net module ([io-net-std](https://github.com/pimalaya/io-net-std) ships one)

## Table of contents

- [Features](#features)
- [API coverage](#api-coverage)
- [Usage](#usage)
- [Examples](#examples)
- [AI policy](https://github.com/pimalaya/.github/blob/master/AI_POLICY.md)
- [License](#license)
- [Social](#social)
- [Contributing](./CONTRIBUTING.md)
- [Sponsoring](#sponsoring)

## Features

- **I/O-free coroutines**: plain `async fn`s with no socket, no async runtime and no forced I/O model; a host answers their HTTP requests with io-http's layer or an HTTP stack of its own (requires `client` feature, enabled by default).
- **Events**: create, read, update and delete events, expand a recurring series into its instances, move an event between calendars, and create one from a plain sentence.
- **Calendars**: create, read, update, delete, empty and hand over a calendar, and manage the list a user has subscribed to along with its colours, reminders and notifications.
- **Sharing**: read and write the access control rules of a calendar.
- **Free/busy**: ask when a set of calendars is busy, without reading any event.
- **Push notifications**: open a channel on the events, the ACL, the calendar list or the settings, and close it when done.
- **Incremental sync**: enumerate once, then pull only what changed with a sync token, re-baselining when it expires.
- **iCalendar** (`ical` feature): turn an event, or a series with its instances, into a VEVENT document and back, merged onto the server copy.
- **io-pim backend** (requires `pim` feature): `pim::GcalPimConfig` serves the calendars and events of an account through the calendar capabilities of [io-pim](https://github.com/pimalaya/io-pim), on the `GcalSession` its caller lends.
- **Bearer-token authentication**: requests carry the `Authorization: Bearer` value you provide; minting and refreshing it stays under your control.
- **Commands** (requires `client` feature): `GcalRun` and `GcalRunAsync`, every Calendar REST method as a command of the application's catalogue, the connections of a session kept alive from command to command. The crate ships no client and picks no TLS provider: the catalogue's net module connects.

> [!TIP]
> I/O Google Calendar is written in [Rust](https://www.rust-lang.org/) and uses [cargo features](https://doc.rust-lang.org/cargo/reference/features.html) to gate the client layers. The default feature set is declared in [Cargo.toml](./Cargo.toml) or on [docs.rs](https://docs.rs/crate/io-gcal/latest/features).

## API coverage

The crate targets version 3 of the [Google Calendar API](https://developers.google.com/workspace/calendar/api/v3/reference), whose whole surface is covered: 8 resources, 38 methods. Deprecated query parameters the reference documents as ignored or superseded are omitted; deprecated fields are kept, since the API still returns them.

| Resource       | What is covered                                                                                                          |
|----------------|--------------------------------------------------------------------------------------------------------------------------|
| [acl]          | List, get, insert, update, patch, delete and watch the access control rules of a calendar                                 |
| [calendarList] | List, get, insert, update, patch, delete and watch the calendars a user has subscribed to                                 |
| [calendars]    | Get, insert, update, patch, delete and clear a calendar, and transfer its data ownership                                  |
| [channels]     | Stop a notification channel opened by any of the watch methods                                                            |
| [colors]       | Get the global event and calendar colour palettes                                                                         |
| [events]       | List, get, insert, update, patch, delete, import and watch events; list the instances of a series; move one; quick add one |
| [freebusy]     | Query the busy periods of a set of calendars and groups                                                                   |
| [settings]     | List, get and watch the settings of a user                                                                                |

[acl]: https://developers.google.com/workspace/calendar/api/v3/reference/acl
[calendarList]: https://developers.google.com/workspace/calendar/api/v3/reference/calendarList
[calendars]: https://developers.google.com/workspace/calendar/api/v3/reference/calendars
[channels]: https://developers.google.com/workspace/calendar/api/v3/reference/channels
[colors]: https://developers.google.com/workspace/calendar/api/v3/reference/colors
[events]: https://developers.google.com/workspace/calendar/api/v3/reference/events
[freebusy]: https://developers.google.com/workspace/calendar/api/v3/reference/freebusy
[settings]: https://developers.google.com/workspace/calendar/api/v3/reference/settings

## Usage

An application declares its catalogue once with io-free's `app!`, then calls the commands of `GcalRun` on it, lending each a `GcalSession` that holds the credential and the connections kept from command to command:

```rust,ignore
use io_free::app;
use io_gcal::v3::client::{GcalRun, GcalSession};
use secrecy::SecretString;

app! {
    net: io_net_std;
    env: io_env_std;
}

let mut app = App::new(&config);
let mut session = GcalSession::new(SecretString::from("Bearer token"));

let calendars = app.gcal_calendar_list_entry_list(&mut session, &Default::default())?;
let events = app.gcal_event_list(&mut session, "primary", &Default::default())?;
```

An async catalogue (`app_async!`) runs the same commands through `GcalRunAsync`, each a `Send` future. A request no command covers runs `gcal_send` through `GcalSession::run` inside `app.run`.

See documentation at [docs.rs](https://docs.rs/io-gcal/latest/io_gcal).

## Examples

See complete examples at [./examples](./examples).

## License

This project is licensed under either of:

- [MIT license](LICENSE-MIT)
- [Apache License, Version 2.0](LICENSE-APACHE)

## Social

- Chat on [Matrix](https://matrix.to/#/#pimalaya:matrix.org)
- News on [Mastodon](https://fosstodon.org/@pimalaya) or [RSS](https://fosstodon.org/@pimalaya.rss)
- Mail at [pimalaya.org@posteo.net](mailto:pimalaya.org@posteo.net)

## Sponsoring

[![nlnet](https://nlnet.nl/logo/banner-160x60.png)](https://nlnet.nl/)

Special thanks to the [NLnet foundation](https://nlnet.nl/) and the [European Commission](https://www.ngi.eu/) that have been financially supporting the project for years:

- 2022 → 2023: [NGI Assure](https://nlnet.nl/project/Himalaya/)
- 2023 → 2024: [NGI Zero Entrust](https://nlnet.nl/project/Pimalaya/)
- 2024 → 2026: [NGI Zero Core](https://nlnet.nl/project/Pimalaya-PIM/)
- 2026 → 2027: [NGI Zero Commons Fund](https://nlnet.nl/project/Pimalaya-pimdir/)

This program is part of Pimalaya, free software funded entirely by grants and donations. If you find it useful, consider [sponsoring](https://pimalaya.org/sponsor/) its development:

[![GitHub](https://img.shields.io/badge/-GitHub%20Sponsors-fafbfc?logo=GitHub%20Sponsors)](https://github.com/sponsors/soywod)
[![Ko-fi](https://img.shields.io/badge/-Ko--fi-ff5e5a?logo=Ko-fi&logoColor=ffffff)](https://ko-fi.com/pimalaya)
[![Buy Me a Coffee](https://img.shields.io/badge/-Buy%20Me%20a%20Coffee-ffdd00?logo=Buy%20Me%20A%20Coffee&logoColor=000000)](https://www.buymeacoffee.com/pimalaya)
[![Liberapay](https://img.shields.io/badge/-Liberapay-f6c915?logo=Liberapay&logoColor=222222)](https://liberapay.com/pimalaya)
[![thanks.dev](https://img.shields.io/badge/-thanks.dev-000000?logo=data:image/svg+xml;base64,PHN2ZyB3aWR0aD0iMjQuMDk3IiBoZWlnaHQ9IjE3LjU5NyIgY2xhc3M9InctMzYgbWwtMiBsZzpteC0wIHByaW50Om14LTAgcHJpbnQ6aW52ZXJ0IiB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciPjxwYXRoIGQ9Ik05Ljc4MyAxNy41OTdINy4zOThjLTEuMTY4IDAtMi4wOTItLjI5Ny0yLjc3My0uODktLjY4LS41OTMtMS4wMi0xLjQ2Mi0xLjAyLTIuNjA2di0xLjM0NmMwLTEuMDE4LS4yMjctMS43NS0uNjc4LTIuMTk1LS40NTItLjQ0Ni0xLjIzMi0uNjY5LTIuMzQtLjY2OUgwVjcuNzA1aC41ODdjMS4xMDggMCAxLjg4OC0uMjIyIDIuMzQtLjY2OC40NTEtLjQ0Ni42NzctMS4xNzcuNjc3LTIuMTk1VjMuNDk2YzAtMS4xNDQuMzQtMi4wMTMgMS4wMjEtMi42MDZDNS4zMDUuMjk3IDYuMjMgMCA3LjM5OCAwaDIuMzg1djEuOTg3aC0uOTg1Yy0uMzYxIDAtLjY4OC4wMjctLjk4LjA4MmExLjcxOSAxLjcxOSAwIDAgMC0uNzM2LjMwN2MtLjIwNS4xNTYtLjM1OC4zODQtLjQ2LjY4Mi0uMTAzLjI5OC0uMTU0LjY4Mi0uMTU0IDEuMTUxVjUuMjNjMCAuODY3LS4yNDkgMS41ODYtLjc0NSAyLjE1NS0uNDk3LjU2OS0xLjE1OCAxLjAwNC0xLjk4MyAxLjMwNXYuMjE3Yy44MjUuMyAxLjQ4Ni43MzYgMS45ODMgMS4zMDUuNDk2LjU3Ljc0NSAxLjI4Ny43NDUgMi4xNTR2MS4wMjFjMCAuNDcuMDUxLjg1NC4xNTMgMS4xNTIuMTAzLjI5OC4yNTYuNTI1LjQ2MS42ODIuMTkzLjE1Ny40MzcuMjYuNzMyLjMxMi4yOTUuMDUuNjIzLjA3Ni45ODQuMDc2aC45ODVabTE0LjMxNC03LjcwNmgtLjU4OGMtMS4xMDggMC0xLjg4OC4yMjMtMi4zNC42NjktLjQ1LjQ0NS0uNjc3IDEuMTc3LS42NzcgMi4xOTVWMTQuMWMwIDEuMTQ0LS4zNCAyLjAxMy0xLjAyIDIuNjA2LS42OC41OTMtMS42MDUuODktMi43NzQuODloLTIuMzg0di0xLjk4OGguOTg0Yy4zNjIgMCAuNjg4LS4wMjcuOTgtLjA4LjI5Mi0uMDU1LjUzOC0uMTU3LjczNy0uMzA4LjIwNC0uMTU3LjM1OC0uMzg0LjQ2LS42ODIuMTAzLS4yOTguMTU0LS42ODIuMTU0LTEuMTUydi0xLjAyYzAtLjg2OC4yNDgtMS41ODYuNzQ1LTIuMTU1LjQ5Ny0uNTcgMS4xNTgtMS4wMDQgMS45ODMtMS4zMDV2LS4yMTdjLS44MjUtLjMwMS0xLjQ4Ni0uNzM2LTEuOTgzLTEuMzA1LS40OTctLjU3LS43NDUtMS4yODgtLjc0NS0yLjE1NXYtMS4wMmMwLS40Ny0uMDUxLS44NTQtLjE1NC0xLjE1Mi0uMTAyLS4yOTgtLjI1Ni0uNTI2LS40Ni0uNjgyYTEuNzE5IDEuNzE5IDAgMCAwLS43MzctLjMwNyA1LjM5NSA1LjM5NSAwIDAgMC0uOTgtLjA4MmgtLjk4NFYwaDIuMzg0YzEuMTY5IDAgMi4wOTMuMjk3IDIuNzc0Ljg5LjY4LjU5MyAxLjAyIDEuNDYyIDEuMDIgMi42MDZ2MS4zNDZjMCAxLjAxOC4yMjYgMS43NS42NzggMi4xOTUuNDUxLjQ0NiAxLjIzMS42NjggMi4zNC42NjhoLjU4N3oiIGZpbGw9IiNmZmYiLz48L3N2Zz4=)](https://thanks.dev/u/gh/soywod)
[![PayPal](https://img.shields.io/badge/-PayPal-0079c1?logo=PayPal&logoColor=ffffff)](https://www.paypal.com/paypalme/soywod)
