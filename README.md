<img src="crates/countdown/assets/icon.svg" alt="" width="96" height="96" align="right">

# datekit

Date tools that share one date-expression parser:

- `dcalc` (`crates/dcalc`): a CLI that reports the time between two dates.
- `datekit-core` (`crates/core`): the shared parser and duration library.

The rest of this file documents `dcalc`.

## dcalc

A CLI that reports the human-readable time between two dates — optionally
with a time of day. Accepts absolute dates and relative, human-readable
expressions for both the start and end date.

## Usage

```bash
date_calculator [OPTIONS] <END>
date_calculator [OPTIONS] <START> <END>
```

With one date argument, START defaults to today. Installed globally as
`dcalc` (a symlink at `~/.local/bin/dcalc` pointing to
`target/release/date_calculator`). Not named `dc` — that's already the system's
arbitrary-precision calculator at `/usr/bin/dc`.

Each of START and END can be one quoted argument, or spread across
several unquoted words. Word splitting isn't a blind halfway cut — it
tries every split point and picks one where both sides are valid
expressions, so `yd 1600 td 2300` (2 words each) and
`today last tue 1500` (1 word / 3 words) both work with no quotes at
all (see [Time of day](#time-of-day)).

```bash
$ date_calculator 2026-01-01 2026-07-08
Start: Thursday, January 01, 2026
End:   Wednesday, July 08, 2026
6 months, 7 days (188 total days)

$ date_calculator today "today plus 2 weeks"
14 days (14 total days)

$ date_calculator --reference 2026-07-08 "today minus three months" today
3 months (91 total days)

$ date_calculator --reference 2026-07-08 yd +10w
Start: Tuesday, July 07, 2026
End:   Wednesday, September 16, 2026
Wed, Sept 16, 2026 :: 2 months, 9 days (71 total days)

$ date_calculator --reference 2026-07-08 --format short 2024-06-15 today
753 days

$ date_calculator --reference 2026-07-08 2028-04-01   # START defaults to today
1 year, 8 months, 24 days (633 total days)
```

Start/End are always echoed above the result (see the first example),
as a long-form date (`Weekday, Month DD, YYYY`), with a clock time
appended only when the expression carried a time of day (see
[Time of day](#time-of-day)). When END includes an offset calculation,
the final result line begins with the compact resolved target, e.g.
`Wed, Sept 16, 2026 :: 2 months, 9 days (71 total days)`. Later
examples in this file omit these lines for brevity where they don't add
anything new.

### Date expressions

Each argument is a **base** plus zero or more **offsets**, which may
appear in either order:

- **Base**: a relative keyword — `today`/`td`, `now`, `yesterday`/`yest`/
  `yd`/`yday`, `tomorrow`/`tmrw`/`tm`/`tom`/`tmr`/`tmw` — or an absolute date. `now` is distinct
  from `today`: bare `now` (no explicit time attached) carries the
  actual current time of day, while `today` (and every other keyword)
  defaults to midnight. `now at 3pm` or `now @ 1400` still uses the
  given time, same as any other base. Missing fields default the same
  way a calendar app's "new event" date picker would:
  - Full date (`2026-07-08`, `2026/07/08`, `07/08/2026`, `07.08.2026`,
    `12/17 2023`, `July 8, 2026`, `8 July`): used as-is. A year-first
    slash date needs a 4-digit year. A slash/dash date's year can be joined with a
    third `/`/`-` (`07/08/2026`) or just a space (`07/08 2026`). If the
    year is omitted entirely, the current year is assumed.
  - Year + month, day omitted (`2028-04`, `04/2028`, `April 2028`):
    day defaults to the 1st.
  - Bare year (`1998`, `2028`): month and day both default to the 1st,
    i.e. `1998` means January 1st, 1998.
  - A 2-digit year (`28`, `07/08/99`) is windowed to a 4-digit one:
    `00`-`68` → `2000`-`2068`, `69`-`99` → `1969`-`1999`. So `28` means
    2028, not 28 AD.
  If the base is omitted entirely, it defaults to today. Keyword aliases
  are user-configurable, see [Configuration](#configuration).
  - Day of the week (`mon`, `tue`, `wed`, `thu`, `fri`, `sat`, `sun`, full
    names, or single-letter `m`/`t`/`w`/`r`/`f` — `r` for thu**r**sday,
    since `t` is Tuesday) means the *next* occurrence of that day,
    strictly in the future — even if today already is that day, e.g.
    bare `wed` on a Wednesday means 7 days out, not today. Prefix with
    `next` for the same meaning explicitly, or `prev`/`previous`/`last`
    for the most recent past occurrence instead: `"wed"`, `"next fri"`,
    `"last mon"`.
- **Offset**: `[plus|minus|+|-]? <number> <unit> [ago]?`. The operator
  can be the words `plus`/`minus` or the bare symbols `+`/`-`, either as
  their own token (`"td - 21 years"`) or glued to the number
  (`"td -21y"`). Numbers may be digits (`2`, `+2`, `-3`) or English
  words (`two`, `twenty-one`, `twenty one`). Units accept the full word,
  singular or plural (`day`/`days`, `week`/`weeks`, `month`/`months`,
  `year`/`years`) or an abbreviation (`wk`/`wks`, `mo`/`mos`,
  `yr`/`yrs`). A trailing `ago` negates the offset. `in` works like `+`
  (`in 2 days`, `in 3 weeks`). `next` or `last` before a unit means one
  of it: `next week` is +1w, `last year` is -1y. An hour or minute
  offset with no date or time counts from now (`+2h`, `in 90 minutes`).
  Compact shorthand also works: a signed number glued directly to a
  unit with no space, e.g. `+2w`, `-3d`, `1m`, `1y`, or `-21yrs`,
  `+2wks`, `1mos`.
  An offset can also be glued straight onto a date with no space, in
  either order: `11/24/2026+90d`, `2026-11-24-90d`, `td+1m+2w`, or
  `90d+11/24/2026` (offset first takes only a `+` connector).

Examples: `"today plus 2 weeks"`, `"minus three months today"`,
`"2 weeks ago"`, `"today plus 1 month plus 10 days"`, `"today +2w"`,
`"today -3d"`, `"td -21y"`, `"td -21yrs"`, `"td - 21 years"`.

```bash
$ date_calculator now wed          # time from right now to next Wednesday
Start: Thursday, July 09, 2026 12:15
End:   Wednesday, July 15, 2026 00:00
5 days, 11 hours, 44 minutes (131:44:55)

$ date_calculator --reference 2026-07-08 now "last fri"
5 days (5 total days)

$ date_calculator --reference 2026-07-08 today last tue 1500   # no quotes needed
Start: Wednesday, July 08, 2026 00:00
End:   Tuesday, July 07, 2026 15:00
9 hours (09:00:00)
```

### Time of day

Attach a time with `at` or `@`: `"yesterday at 1200"`, `"td @ 1pm"`.
Accepts 24-hour (`14:30`, `1430`), 12-hour (`2pm`, `2:30pm`, `2:30 PM`,
`9 a.m.`), short (`9a`, `9p`, `9:30p`, `930p`), `noon` and `midnight`.
A marked time (with `:`, am/pm or `9p`) can go before or after any date,
with no `at`: `12/25 9p`, `9a tom`, `fri 9p`, `-2d 9:30a`. Offsets can include hours/minutes and combine with a time, in any
order: `"td @ 1pm + 2 hours"`, `"td @ 1pm +30min"`. A bare time with no
date at all (`"1pm"`, `"14:30"`) implies today. If no time is given, it
defaults to midnight — exactly like the pre-time-of-day behavior, so
plain date-only usage is unaffected.

A single keyword (`td`, `yd`, `tm`, ...) immediately followed by a bare
time needs no `at`/`@` at all, which combines with the even-split
argument rule above to allow a fully unquoted, no-punctuation form.
A bare time can also trail an offset with no keyword or connector at
all, e.g. `"+2d 0600"` (today plus 2 days, at 06:00) — once an offset
is already present, a leftover bare 3-4 digit token is read as a clock
time rather than a bare year, since nobody offsets a bare year by days
in practice.

An ISO-8601-style `T` glues a date directly to a time with no space and
no `at`/`@`, e.g. `12/10T1234` or `2025-12-01T12:23:23` (`T` is
case-insensitive). This works with any absolute date form — full,
year+month, or bare year — and any time-of-day form (24-hour, 12-hour,
or military `hrs` notation): `2028-04T1200`, `2028T1200`, `12/10T2pm`,
`12/17T2023hrs`.

```bash
$ date_calculator --reference 2026-07-08 "yesterday at 1200" today
Start: Tuesday, July 07, 2026 12:00
End:   Wednesday, July 08, 2026 00:00
12 hours (12:00:00)

$ date_calculator --reference 2026-07-08 "td @ 1pm" "td @ 1pm + 2 hours"
Start: Wednesday, July 08, 2026 13:00
End:   Wednesday, July 08, 2026 15:00
2 hours (02:00:00)

$ date_calculator --reference 2026-07-08 yd 1600 td 2309
Start: Tuesday, July 07, 2026 16:00
End:   Wednesday, July 08, 2026 23:09
1 day, 7 hours, 9 minutes (31:09:00)

$ date_calculator --reference 2026-07-08 today 12/10T1234
Start: Wednesday, July 08, 2026 00:00
End:   Thursday, December 10, 2026 12:34
5 months, 2 days, 12 hours, 34 minutes (3732:34:00)
```

When either side has a time of day, the breakdown includes hours/minutes
and the parenthetical is the exact elapsed span as `HH:MM:SS` (`HH` is
uncapped, not clamped to 24 — a 31-hour span reads `(31:09:00)`, not a
rounded-off "(1 total day)"). Pure-date diffs (no time of day on either
side) keep the plain "(N total days)" parenthetical instead, and the
Start/End echo above omits the clock time, e.g. `Wednesday, July 08,
2026` with no trailing `00:00`. `--time-format hour12` switches the
Start/End clock portion to 12-hour (`1:00 PM` instead of `13:00`) when
one is shown; it only affects that echoed output, not what's accepted
as input or the `HH:MM:SS` parenthetical, which is always 24-hour-style
digits.

Output is colored (green result, dimmed Start/End, red errors) on a
real terminal, and automatically plain when piped, redirected, or when
`NO_COLOR` is set.

### Time zones

A time of day can carry a zone after it. Without one, a time is read in
your home zone (`$TZ`, else the system zone).

- Abbreviations: `9pm PST`, `td @ 1400 ET`. They map to a region, so they
  follow daylight saving: `PST`, `PDT` and `PT` all mean Los Angeles time
  on that date. The built-in table is US-first (`CST` is US Central, `IST`
  is India). Add or repoint abbreviations in the config file.
- IANA names: `9pm America/Los_Angeles`, `tm 0900 asia/tokyo`.
- Raw UTC offsets: `UTC`, `9pm UTC-8`, `GMT+5:30`. These are fixed.

An unknown zone is an error, never a guess. A zone on a date with no
time (`12/25 PST`) is an error: date-only values are plain calendar
dates.

Zoned times are measured and shown in your home zone, with the time as
written after it:

```bash
$ TZ=America/New_York date_calculator --reference 2026-07-08 "td @ 1800" "9pm PST"
Start: Wednesday, July 08, 2026 18:00
End:   Thursday, July 09, 2026 00:00 (21:00 PDT)
6 hours (06:00:00)
```

Add `in <zone>` at the end to convert. With one expression, dcalc shows
it in its own zone and in the target zone. With two, Start and End are
shown in the target zone.

```bash
$ date_calculator --reference 2026-07-08 9pm PST in UTC
From: Wednesday, July 08, 2026 21:00 PDT
To:   Thursday, July 09, 2026 04:00 UTC

$ date_calculator now in Asia/Tokyo
From: Saturday, December 05, 2026 20:28 EST
To:   Sunday, December 06, 2026 10:28 JST
```

### Options

- `-f, --format <long|short>` — `long` (default) shows Start/End, then a
  calendar breakdown plus total days, e.g. `2 years, 1 month, 4 days
  (761 total days)`. `short` shows only total days, e.g. `761 days`.
- `--time-format <hour24|hour12>` — clock style for the Start/End echo
  when a time of day is involved. Default `hour24`.
- `--reference <YYYY-MM-DD>` — override what "today" resolves to.
  Useful for scripting and testing against a fixed date.
- `--config <PATH>` — use this TOML file for keyword aliases instead of
  the default lookup path (see below). Unlike the default lookup, a path
  given here must exist.

## Configuration

Relative keywords (`today`, `yesterday`, `tomorrow`) resolve through a
table of aliases that comes pre-populated with the built-ins above. You
can add your own, or repoint a built-in, with a TOML config file:

```toml
# ~/.config/date_calculator/config.toml
[aliases]
2moro = "tomorrow"
yst = "yesterday"
```

Each value must be `"today"`, `"yesterday"`, or `"tomorrow"`
(case-insensitive).

Time zone abbreviations go in a `[zones]` table. Each value must be an
IANA zone name:

```toml
[zones]
IST = "Asia/Jerusalem"   # repoint a built-in
AWST = "Australia/Perth" # add a new one
``` Without `--config`, the file is looked up at:

1. `$DATE_CALCULATOR_CONFIG`, if set
2. `$XDG_CONFIG_HOME/date_calculator/config.toml`, if `XDG_CONFIG_HOME` is set
3. `~/.config/date_calculator/config.toml`

A missing file at the default location is not an error — the config file
is entirely optional. A missing file passed explicitly via `--config` is.

## countdown server

`crates/countdown` is a self-hosted countdown server. It stores entries
in SQLite and sends lead-time alerts. Run it on a private network only
(for example, behind Tailscale). Do not expose it to the internet.

```bash
COUNTDOWN_API_TOKEN_FILE=/path/to/token \
COUNTDOWN_DB=/data/countdown.db \
COUNTDOWN_ADDR=127.0.0.1:8787 \
COUNTDOWN_PUBLIC_URL=https://countdown.example.ts.net \
  cargo run --release -p countdown
```

| Variable | Meaning |
|---|---|
| `COUNTDOWN_API_TOKEN` / `_FILE` | Bearer token for `/api/v1`. Required. |
| `COUNTDOWN_DB` | SQLite file. Default `countdown.db`. |
| `COUNTDOWN_ADDR` | Listen address. Default `127.0.0.1:8787`. |
| `COUNTDOWN_PUBLIC_URL` | Base URL for links in alerts. |
| `COUNTDOWN_HA_WEBHOOK_URL` / `_FILE` | Home Assistant webhook URL. Turns on the `ha` channel. |
| `COUNTDOWN_PUSHOVER_TOKEN` / `_FILE` | Pushover application token. |
| `COUNTDOWN_PUSHOVER_USER` / `_FILE` | Pushover user key. With the token, turns on `pushover`. |

The Home Assistant webhook and the Pushover keys can also be set in Settings →
Notifications. Settings save as soon as a field changes; there are no
Save buttons. Saved values override the environment and apply at once,
with no restart. Saved secrets are never shown again; a saved key shows
as •••••••• in its field. Send Test sends a test message with the keys as
typed. Each channel has a status chip: green Working (the last message,
a test or an alert, went through), yellow Untested (set up, nothing
sent since its settings changed), red Failing (hover for the error) or
red Off (no keys).

Every token and key can be given directly or as a `_FILE` path, for
example a Docker secret. Keep them out of the repo. The server never
logs them. Alert errors keep only the service's own reason (Pushover's
`errors`, HA's `message`) and mask the sender's secrets, including the
webhook ID. The log shows
which channels are on at startup. A due alert on a channel that is off
is marked failed, with the reason.

The webhook ID is the secret: anyone who has it can post to the hook.
Over `http://` it is not encrypted, so keep HA and the server on the
same trusted network, or use an `https://` address.

`countdown backup -` writes an online copy of `COUNTDOWN_DB` to stdout
and exits. It is safe while the server runs.

The container image, the homelab stack (tailnet-only, with a Tailscale
sidecar) and the nightly backup are in
[`deploy/homelab/`](deploy/homelab/README.md).

Alerts:

- **Home Assistant:** the alert is posted to the webhook. Home
  Assistant owns the rest: an automation picks who is notified and how.
  See [Home Assistant](#home-assistant) below.
- **Pushover:** the message URL opens the entry. The entry's first URL
  is in the text. Priority is normal (0) or high (1); emergency is not
  used.
- Network errors, rate limits and 5xx responses are retried for up to
  an hour. Other errors (such as a bad token) fail at once.

### Home Assistant

countdown does not choose a phone or a notify service. It posts each
alert to a webhook, and an automation in Home Assistant does the rest.

1. In Home Assistant, create an automation with a **Webhook** trigger.
   Copy its webhook ID; use a long random one, it is the secret.
2. In countdown, Settings → Notifications → Webhook URL:
   `http://<home-assistant>:8123/api/webhook/<id>`. Press Send Test.
3. Add actions. The alert is in `trigger.json`:

| Field | Meaning |
|---|---|
| `title` | e.g. "Dentist recall: 7 days". |
| `message` | The date. |
| `url` | Opens the entry in countdown. |
| `link` | The entry's first URL, or null. |
| `high_priority` | true for high-priority entries. |

An example automation that notifies one phone:

```yaml
alias: Countdown alerts
triggers:
  - trigger: webhook
    webhook_id: countdown-<long-random-id>
    allowed_methods: [POST]
    local_only: true
actions:
  - action: notify.mobile_app_<your_phone>
    data:
      title: "{{ trigger.json.title }}"
      message: "{{ trigger.json.message }}"
      data:
        url: "{{ trigger.json.url }}"
        clickAction: "{{ trigger.json.url }}"
        push:
          interruption-level: "{{ 'time-sensitive' if trigger.json.high_priority else 'active' }}"
```

Home Assistant answers 200 to every webhook, even one with no
automation. So a green Working chip means HA got the alert, not that
an automation ran. Check the automation's trace in HA once.

### Web UI

Open the server's address in a browser. The tabs are Countdowns,
Calculator, Templates, Trash and Settings. The pages need no login,
because the private network is the access boundary. Only `/api/v1`
needs the token.

- **Countdowns:** a live clock (home zone, UTC offset, Zulu time, day
  of the year, ISO week, and the next event counting down), a quick-add
  field with a live preview, then one card per entry: the title, then
  the days in large type. Click the clock's time or date to copy it;
  Settings → Appearance → Clock picks 12 or 24 hour. Sort them Soonest first, Latest first, or in
  a Custom order you set by dragging (or with Shift J / Shift K). The
  custom order is kept while a date sort is chosen. Done entries are
  listed below. The cards reload every minute.
  After a delete or archive, an Undo button shows at the top.
- **Entry page:** a live timer (days, hours, minutes, seconds) and the
  alerts. Edit (or E) opens the edit page; Esc goes back without saving.
  Color is a row of swatches, a custom color, or none (follow the
  template); templates use the same picker.
- **Calculator:** dcalc in the browser. Type a start and an end in any
  common format, or pick them with the calendar buttons (a typed time
  is kept). Syntax Reference (or R) shows and hides the syntax sheet.
- **Templates:** edit, create, delete, or make a template the default.
- **Trash:** deleted and archived entries. Open one to restore it.
- **Settings:** theme (System follows the device; Light, Dark, One
  Dark, Tokyo Night), home zone, alert time, default channels,
  notifications and the calendar feed. A theme is one CSS file in
  `crates/countdown/assets/themes/` plus a row in `src/web/theme.rs`.
  Text is set in IBM Plex Sans, with Plex Mono for numbers and the
  clock. Settings → Appearance → Font switches to System, Inter (with
  JetBrains Mono), Geist (with Geist Mono) or Atkinson Hyperlegible;
  every font is bundled (SIL Open Font License).

The UI is keyboard-first. Cmd-K (Ctrl-K) opens the command bar: jump to
a countdown or tab, run a command, or quick-add the typed line. Press ?
for every shortcut. Some: N or / for a new countdown, J / K to move
between cards, Enter to open, E to edit (Esc leaves without saving),
A to archive, # to delete, U to undo, G then C, K, T, R or S to switch tabs, Cmd-Enter to save.

htmx is vendored in `crates/countdown/assets/`, so the pages load no
third-party scripts. The rest of the browser code is TypeScript (see
[Building](#building)). Asset links carry a content hash, so a new
version is picked up at once.

### Calendar feed

Settings → Calendar has a private iCalendar link. Subscribe to it in
Apple Calendar, Google Calendar, Fantastical or any app that takes a
calendar URL. Active and done countdowns show as events: all-day for
date-only entries, a 30-minute event for timed ones, and a matching
repeat rule (every 2 weeks, every month) when the entry repeats. Each alert also becomes an alarm on its
event, so the calendar app reminds you at the same times. Apps refresh
it about hourly. The link
is a secret: anyone with it can read your countdowns. Reset Link
replaces it, and the old one stops working.

### Quick add

One line makes an entry: a title, then a date in dcalc syntax, then
optional alert offsets, a repeat, a group and a template. The preview waits for
a date before it shows an error.

```
Dentist recall 11/24/2026+90d @30d,7d #renewal
Call mom next fri at 2pm
Launch stream 7/20 9pm PST @1h
Taxes 4/15 @!0       # no alert on the day
Rent 1/1 *1mo        # repeats every month
Oil change 8/1 /Car  # in the Car group
Thing; 12/1          # ";" forces the split between title and date
Standup tom 0900     # 9 AM tomorrow
```

Quick add and the Date field also read bare 24-hour times: `0900`,
`930`, `2100`. A 4-digit number within 50 years of now (`2030`) is
still a year; write `8pm` or `2000h` for 8 PM.

### Repeats

An entry can repeat every N days, weeks, months or years: `*1d`, `*2w`,
`*3mo`, `*1y` (or `*daily`, `*weekly`, `*monthly`, `*yearly`) in quick
add, or the Repeat field on the entry or template. `never` stops it.
When one occurrence is over, the entry moves to the next one and its
alerts start again. Occurrences count from the first date, so a monthly
entry on the 31st falls on the 30th or 28th in shorter months and goes
back to the 31st after. Templates can repeat too; an entry's own Repeat
wins over its template's. The API takes `repeat` ("2w"; "" never; null
follows the template) and returns `repeat` and `repeat_text`; the older
`repeats_yearly` still works.

### Groups

A group collects entries under one name, like a folder. The board
shows entries with no group first, then each group A to Z as its own
bordered section with a count. Put an entry in a group with `/Car` in
quick add (letters, digits, `-` and `_`) or the Group field on the
entry page, which suggests the names in use. A blank Group takes the
entry out. Names can have spaces in the Group field and be up to 40
characters. Each entry is in at most one group. In Custom sort, drag
cards within their group. The API takes and returns `group` ("" or
null is no group).

### Alert offsets

Offsets are comma-separated: `30m`, `2h`, `1d`, `1w`, `1mo`, `1y`. An
alert at the time itself (`0`, "Day Of") is always added; `!0` turns
it off.

**`m` means minutes here, and `mo` means months.** In dcalc date math,
`+1m` means one month. The difference is deliberate: alert lead times
are often minutes, and date math rarely is.

Date-only entries alert at the alert time (default 9:00 AM) in the home
zone. Minute and hour offsets are exact elapsed time. Day to year
offsets keep the wall-clock time across daylight saving.

### API

All endpoints need `Authorization: Bearer <token>`. Errors are
`{"error": {"code": "...", "message": "..."}}`.

| Method and path | Does |
|---|---|
| `GET /api/v1/entries?state=active\|done\|archived\|trashed` | List entries. |
| `POST /api/v1/entries` | Create from `{"line": "..."}` or `{"title", "date", ...}`. |
| `GET`, `PATCH`, `DELETE /api/v1/entries/{id}` | Read, edit, move to Trash. |
| `POST /api/v1/entries/{id}/restore`, `/archive` | Restore or archive. |
| `GET`, `POST /api/v1/templates`; `GET`, `PATCH`, `DELETE /api/v1/templates/{id}` | Templates. |
| `POST /api/v1/templates/{id}/default` | Make a template the default. |
| `POST /api/v1/parse` | Preview `{"line"}` without saving, or calculate `{"start", "end", "in"}` like dcalc. |
| `GET`, `PATCH /api/v1/settings` | Home zone, alert time, default channels. |

Alerts sent more than 5 minutes late are tagged "(late)". Alerts more
than 24 hours old (for example, after downtime) are marked missed and
not sent. Failed sends retry with backoff for an hour, even after the
entry is done. Trash is purged after 30 days. On the Trash page, each
entry has Restore and Delete, and Empty Trash deletes them all; both ask
first and can't be undone. A trashed entry's page has Delete Forever.

An entry without a template follows the current default template, so
changing the default changes its alerts. Deleting a template moves its
entries to the default.

## Building

```bash
cargo build --release
./target/release/date_calculator 2026-01-01 2026-07-08
```

The countdown web UI's browser code is TypeScript in
`crates/countdown/web/src`. esbuild bundles it into
`crates/countdown/assets/app.js`, which is committed, so `cargo build`
and the Docker image need no Node. After changing the TypeScript:

```bash
cd crates/countdown/web
npm ci            # once
npm run build     # rebuild assets/app.js; commit it with the source
```

## Testing

```bash
cargo test --workspace          # unit + doc + integration tests
cargo clippy --workspace --all-targets -- -D warnings
cd crates/countdown/web && npm run check   # tsc, node tests, bundle is current
```

## Design

The repo is a Cargo workspace.

`crates/core` (`datekit-core`) is a pure library with no I/O and no
clock reads. The caller always passes the reference time.

- `date_expr` — parses a date (and optional time-of-day) expression
  string into a `NaiveDateTime`; owns the `KeywordAliases` table
  relative keywords resolve through.
- `duration` — computes a calendar-aware year/month/day/hour/minute
  breakdown between two date-times and renders it as text.

`crates/dcalc` is the CLI. It does all date math locally.

- `config` — loads user-defined keyword aliases from a TOML file and
  layers them on top of the built-ins.
- `cli` — clap argument definitions; resolves the 1-or-2 positional
  date arguments into `(start, end)`, defaulting `start` to `"today"`.
- `main.rs` wires the libraries to stdin/stdout/exit codes.

`crates/countdown` is the server.

- `app` — every operation (entries, templates, settings, preview, the
  scheduler tick). It reads time only through an injected `Clock`.
- `schedule` — which alerts an entry needs, edits, yearly roll-over,
  late/missed/retry rules.
- `store` — SQLite, with schema migrations keyed on `user_version`.
- `api` — the JSON API; `web` — the HTML pages.
- `sender` — the push channel trait, plus the Home Assistant and
  Pushover senders.

## License

MIT. See [LICENSE](LICENSE).
