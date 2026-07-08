# date_calculator

A CLI that reports the human-readable time between two dates — optionally
with a time of day. Accepts absolute dates and relative, human-readable
expressions for both the start and end date.

## Usage

```bash
date_calculator [OPTIONS] <END>
date_calculator [OPTIONS] <START> <END>
```

With one date argument, START defaults to today. Installed globally as
`dcalc` (symlinked into `/opt/homebrew/bin`, which is ahead of
`/usr/bin` on `PATH`). Not named `dc` — that's already the system's
arbitrary-precision calculator at `/usr/bin/dc`.

Each of START and END can be one quoted argument, or spread across
several unquoted words — the words are split evenly in half between
START and END, so `yd 1600 td 2300` needs no quotes at all (see
[Time of day](#time-of-day)).

```bash
$ date_calculator 2026-01-01 2026-07-08
6 months, 7 days (188 total days)

$ date_calculator today "today plus 2 weeks"
14 days (14 total days)

$ date_calculator "today minus three months" today
3 months, 0 days (90 total days)

$ date_calculator --format short 2024-06-15 today
753 days

$ date_calculator --reference 2026-07-08 2028-04-01   # START defaults to today
1 year, 8 months, 24 days (633 total days)
```

### Date expressions

Each argument is a **base** plus zero or more **offsets**, which may
appear in either order:

- **Base**: a relative keyword — `today`/`now`/`td`,
  `yesterday`/`yest`/`yd`, `tomorrow`/`tmrw`/`tm` — or an absolute date.
  Missing fields default the same way a calendar app's "new event" date
  picker would:
  - Full date (`2026-07-08`, `07/08/2026`, `July 8, 2026`, `8 July`):
    used as-is. If the year is omitted, the current year is assumed.
  - Year + month, day omitted (`2028-04`, `04/2028`, `April 2028`):
    day defaults to the 1st.
  - Bare year (`1998`, `2028`): month and day both default to the 1st,
    i.e. `1998` means January 1st, 1998.
  - A 2-digit year (`28`, `07/08/99`) is windowed to a 4-digit one:
    `00`-`68` → `2000`-`2068`, `69`-`99` → `1969`-`1999`. So `28` means
    2028, not 28 AD.
  If the base is omitted entirely, it defaults to today. Keyword aliases
  are user-configurable, see [Configuration](#configuration).
- **Offset**: `[plus|minus|+|-]? <number> <unit> [ago]?`. The operator
  can be the words `plus`/`minus` or the bare symbols `+`/`-`, either as
  their own token (`"td - 21 years"`) or glued to the number
  (`"td -21y"`). Numbers may be digits (`2`, `+2`, `-3`) or English
  words (`two`, `twenty-one`, `twenty one`). Units accept the full word,
  singular or plural (`day`/`days`, `week`/`weeks`, `month`/`months`,
  `year`/`years`) or an abbreviation (`wk`/`wks`, `mo`/`mos`,
  `yr`/`yrs`). A trailing `ago` negates the offset.
  Compact shorthand also works: a signed number glued directly to a
  unit with no space, e.g. `+2w`, `-3d`, `1m`, `1y`, or `-21yrs`,
  `+2wks`, `1mos`.

Examples: `"today plus 2 weeks"`, `"minus three months today"`,
`"2 weeks ago"`, `"today plus 1 month plus 10 days"`, `"today +2w"`,
`"today -3d"`, `"td -21y"`, `"td -21yrs"`, `"td - 21 years"`.

### Time of day

Attach a time with `at` or `@`: `"yesterday at 1200"`, `"td @ 1pm"`.
Accepts 24-hour (`14:30`, `1430`) or 12-hour (`2pm`, `2:30pm`, `2:30 PM`)
form. Offsets can include hours/minutes and combine with a time, in any
order: `"td @ 1pm + 2 hours"`, `"td @ 1pm +30min"`. A bare time with no
date at all (`"1pm"`, `"14:30"`) implies today. If no time is given, it
defaults to midnight — exactly like the pre-time-of-day behavior, so
plain date-only usage is unaffected.

A single keyword (`td`, `yd`, `tm`, ...) immediately followed by a bare
time needs no `at`/`@` at all, which combines with the even-split
argument rule above to allow a fully unquoted, no-punctuation form:

```bash
$ date_calculator --reference 2026-07-08 "yesterday at 1200" today
12 hours (12 total hours)
Exact: 12:00:00
Start: 2026-07-07 12:00
End:   2026-07-08 00:00

$ date_calculator --reference 2026-07-08 "td @ 1pm" "td @ 1pm + 2 hours"
2 hours (2 total hours)
Exact: 02:00:00
Start: 2026-07-08 13:00
End:   2026-07-08 15:00

$ date_calculator --reference 2026-07-08 yd 1600 td 2300
1 day, 7 hours (31 total hours)
Exact: 31:00:00
Start: 2026-07-07 16:00
End:   2026-07-08 23:00
```

When either side has a time of day, the breakdown includes hours/minutes
and the parenthetical total switches from days to hours (a 31-hour span
reads as "(31 total hours)", not the rounded-off "(1 total day)" a plain
date diff would show). An exact `HH:MM:SS` elapsed total is also shown
(`HH` is uncapped, not clamped to 24), and the resolved Start/End are
echoed below it — none of this (parenthetical-in-hours, `Exact:`,
Start/End) is shown for pure-date diffs. `--time-format hour12` switches
the Start/End echo to 12-hour clock (`1:00 PM` instead of `13:00`); it
only affects the echoed output, not what's accepted as input or the
`Exact:` line, which is always `HH:MM:SS`.

Output is colored (green result, dimmed Exact/Start/End, red errors) on a
real terminal, and automatically plain when piped, redirected, or when
`NO_COLOR` is set.

### Options

- `-f, --format <long|short>` — `long` (default) shows a calendar
  breakdown plus total days, e.g. `2 years, 1 month, 4 days (761 total
  days)`. `short` shows only total days, e.g. `761 days`.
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
(case-insensitive). Without `--config`, the file is looked up at:

1. `$DATE_CALCULATOR_CONFIG`, if set
2. `$XDG_CONFIG_HOME/date_calculator/config.toml`, if `XDG_CONFIG_HOME` is set
3. `~/.config/date_calculator/config.toml`

A missing file at the default location is not an error — the config file
is entirely optional. A missing file passed explicitly via `--config` is.

## Building

```bash
cargo build --release
./target/release/date_calculator 2026-01-01 2026-07-08
```

## Testing

```bash
cargo test          # unit + doc + integration tests
cargo clippy --all-targets -- -D warnings
```

## Design

Logic lives in a library (`src/lib.rs`) with four modules, kept
independently testable and reusable by other front ends:

- `date_expr` — parses a date (and optional time-of-day) expression
  string into a `NaiveDateTime`; owns the `KeywordAliases` table
  relative keywords resolve through.
- `duration` — computes a calendar-aware year/month/day/hour/minute
  breakdown between two date-times and renders it as text.
- `config` — loads user-defined keyword aliases from a TOML file and
  layers them on top of the built-ins.
- `cli` — clap argument definitions; resolves the 1-or-2 positional
  date arguments into `(start, end)`, defaulting `start` to `"today"`.

`src/main.rs` wires the library to stdin/stdout/exit codes.
