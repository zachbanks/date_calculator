# date_calculator

A CLI that reports the human-readable time between two dates. Accepts
absolute dates and relative, human-readable expressions for both the
start and end date.

## Usage

```bash
date_calculator [OPTIONS] <START> <END>
```

Installed globally as `dcalc` (symlinked into `/opt/homebrew/bin`, which
is ahead of `/usr/bin` on `PATH`). Not named `dc` — that's already the
system's arbitrary-precision calculator at `/usr/bin/dc`.

```bash
$ date_calculator 2026-01-01 2026-07-08
6 months, 7 days (188 total days)

$ date_calculator today "today plus 2 weeks"
14 days (14 total days)

$ date_calculator "today minus three months" today
3 months, 0 days (90 total days)

$ date_calculator --format short 2024-06-15 today
753 days
```

### Date expressions

Each argument is a **base** plus zero or more **offsets**, which may
appear in either order:

- **Base**: a relative keyword (`today`, `now`, `yesterday`, `tomorrow`)
  or an absolute date (`2026-07-08`, `07/08/2026`, `July 8, 2026`,
  `8 July`). If the year is omitted from an absolute date, the current
  year is assumed. If the base is omitted entirely, it defaults to today.
- **Offset**: `[plus|minus|+|-]? <number> <day|week|month|year>(s)? [ago]?`.
  Numbers may be digits (`2`, `+2`, `-3`) or English words (`two`,
  `twenty-one`, `twenty one`). A trailing `ago` negates the offset.
  Compact shorthand also works: a signed number glued directly to a
  single-letter unit, e.g. `+2w`, `-3d`, `1m`, `1y`.

Examples: `"today plus 2 weeks"`, `"minus three months today"`,
`"2 weeks ago"`, `"today plus 1 month plus 10 days"`, `"today +2w"`,
`"today -3d"`.

Output is colored (green result, yellow reversed-order note, red errors)
on a real terminal, and automatically plain when piped, redirected, or
when `NO_COLOR` is set.

### Options

- `-f, --format <long|short>` — `long` (default) shows a calendar
  breakdown plus total days, e.g. `2 years, 1 month, 4 days (761 total
  days)`. `short` shows only total days, e.g. `761 days`.
- `--reference <YYYY-MM-DD>` — override what "today" resolves to.
  Useful for scripting and testing against a fixed date.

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

Logic lives in a library (`src/lib.rs`) with three modules, kept
independently testable and reusable by other front ends:

- `date_expr` — parses a date expression string into a `NaiveDate`.
- `duration` — computes a calendar-aware year/month/day breakdown
  between two dates and renders it as text.
- `cli` — clap argument definitions.

`src/main.rs` wires the library to stdin/stdout/exit codes.
