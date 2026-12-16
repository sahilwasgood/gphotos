# Changelog

## Unreleased

### Added
- `--agent` JSON-lines CLI for AI agents: read commands always available, writes
  gated behind `GPHOTOS_AGENT_WRITE=1` or `--allow-write`. See `AGENT.md`.
- `install.sh`: one-command user install (binary, helpers, desktop entry, icon),
  plus an all-in-one dependency + GitHub clone command for Debian/Ubuntu.
- Transparent logo exports in `assets/`, using the app's own `draw_logo()` art and
  native animation (rotating sun, drifting/bobbing cloud).
- CI workflow: build, Rust unit tests, cookie-helper tests, installer syntax check.
- Tag-triggered (`v*`) release workflow that attaches a Linux x86-64 tarball.
- Windows and macOS compile checks in CI (both passing, and now blocking).
- Release tarball includes `INSTALL.md` as `README.md`; release workflow runs
  both test suites before packaging.
- GitHub issue and pull request templates, code of conduct; repository description
  and topics.
- README rebuilt as a landing page with the app's native animated logo as its hero.

### Fixed
- Agent CLI now recovers automatically from a stale cached session token instead
  of reporting an empty library. The same stale-token failure no longer breaks
  the desktop UI: an empty revalidation page now forces a fresh capture.
- Uploads stage for review first; nothing uploads until **Start upload**.
- Failed thumbnail fetches retry after a cooldown; visible-tile texture budget raised.
- Documentation: corrected binary name, test counts, `GPHOTOS_ROOT` default and
  installed command in examples.
- "Log out of ALL accounts" now runs immediately; its flag was checked earlier
  in the same frame and never took effect.
- First-run flow: the sign-in page now explains sign-in, library and uploads in three steps; Settings leads with Uploads (including auto-upload status); sign-in lands straight in the library.
- Uploads no longer vanish silently: the staged queue survives a busy or
  missing-uploader start, uploads use the app-selected account, failures show
  the real uploader error, and the grid refreshes after a successful upload.
  `install.sh` also copies a locally available `gotohp-cli_amd64`.

### Changed
- README rewritten to lead with installation and first run.
- Logo and icon renamed consistently: the corner mark is the logo, the square
  mark is the icon.
- Repository security features enabled: secret scanning, push protection and
  Dependabot security updates.
