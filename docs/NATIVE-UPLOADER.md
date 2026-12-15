# Native Rust uploader (branch: rust-uploader)

Goal: replace the external `gotohp-cli` helper with in-app Rust code, and make
sign-in one flow. `main` keeps working; this branch merges only when the
criteria below pass.

## Why two logins exist today

- Browsing uses the web session (browser cookies via the session bridge).
- Free uploads use an Android/Pixel OAuth credential (`gotohp creds`), issued
  only through Google's EmbeddedSetup page, which distrusts existing web
  sessions and asks for the password once per account. That step is
  Google-enforced and cannot be removed.

## Target design

- `signin_auto` already captures the `oauth_token` cookie. The same capture
  stores an upload credential in the app's own config (0600), no gotohp binary.
- Uploads call the mobile upload endpoint directly from Rust (curl-via-stdin
  house pattern, secrets never in argv), mirroring gotohp's JSON summary.
- External gotohp stays as fallback until parity is proven, then is removed.

## Slices

1. Credential store + `creds` equivalents (add/list/set/remove) with tests.
2. Auth exchange: oauth_token -> stored credential (protocol TBD by research).
3. Upload session + chunked upload + commit; mediaKey/error per file.
4. Wire into the existing upload popup (account arg, mode flags, refresh).
5. Background GUI tests (virtual display or in-app hooks; never the live screen).

## Merge criteria (all required)

- `cargo test` + companion tests green; release build clean.
- Live upload of one photo and one video succeeds on this machine.
- Browsing/session flows unchanged (selftest 42/0).
- `main` untouched until then; no force-push.
