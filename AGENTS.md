# AGENTS.md

## Agent skills

### Issue tracker

Issues and specs live in GitHub Issues on zachbanks/datekit (gh CLI). See `docs/agents/issue-tracker.md`.

### Triage labels

Default five-role vocabulary (needs-triage, needs-info, ready-for-agent, ready-for-human, wontfix). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.

## Browser code

All browser code is TypeScript, in `crates/countdown/web/src` (strict
`tsc`, tests on `node --test`). Never write or edit plain `.js` by hand:
`crates/countdown/assets/app.js` is the esbuild bundle. After any change
there, run `npm run check` in `crates/countdown/web` and commit the
rebuilt `app.js` with its source.
