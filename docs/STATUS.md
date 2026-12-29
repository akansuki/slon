# Slon: status and decisions (2026-12-29)

Source of truth: this file in the repo. Why things work the way they do: [DESIGN.md](DESIGN.md). A copy is kept in the claude.ai Project "Rewrite pgAdmin in Rust" (`claude/slon-status.md`).

Formerly codenamed pgrs; renamed to **Slon** (Serbian for "elephant", the Postgres mascot) on 2026-10-15. Name checked only against
GitHub / npm / crates.io: no GUI client with that name; NinoFloris/Slon is a .NET Postgres protocol library, npm has an empty
`slon` package. No trademark search done.

Lightweight pgAdmin alternative: Rust backend, TypeScript (Svelte 5) frontend, Tauri 2, targets Windows (WebView2) and, from 0.4.0, macOS 13+ (WebKit).

## Rename notes (pgrs -> slon)
- Renamed: app/product name, binary and lib (`slon`, `slon_lib`), bundle identifier `dev.slon.app`, Credential Manager service
  `slon`, `SLON_*` environment variables (`SLON_MEMORY_SECRETS`, `SLON_EXPORT_DIR`, `SLON_TEST_*`, `SLON_REQUIRE_DB`), localStorage keys
  `slon.*`, PostgreSQL `application_name`. Crates `pg-core` / `pg-profiles` keep their names.
- No migration, on purpose: saved connections lived in `%APPDATA%\dev.pgrs.app` and passwords under the Credential Manager
  service `pgrs`; the renamed app starts empty (old data can be deleted or copied to `%APPDATA%\dev.slon.app\`; old passwords must be re-entered).
- E2E: fixed a race in the TLS check (first `idle()` can win against the Run click), now waits for the result row.

## macOS (0.4.0)
- One universal disk image (Apple Silicon + Intel), signed ad hoc, not notarized: the person approves it once in
  System Settings > Privacy & Security. Keychain may ask again after an update (the ad-hoc signature changes per build).
- UI differences are in `src/lib/platform.ts` (Command only, history on Cmd+Y, names of the system stores); the shell's are in
  `src-tauri/src/macos.rs` (menu without *Close Window*, smart dashes and quotes off) and `src-tauri/Info.plist`.
- **Not yet run on a Mac.** Written and tested on Linux; the `macos` CI job is the first to compile it for macOS. To try by hand:
  first open past Gatekeeper, save a connection with its password and reconnect after a restart, Cmd+T / Cmd+W / Cmd+Y / Cmd+Enter,
  Cmd+C in the grid and in the editor, typing `--` and `'` in the editor, export through the save dialog, verify-full with no CA file.
- tauri-driver does not support macOS, so the end-to-end suite stays on Linux.

## State
Vertical slice is built, verified and confirmed running on Windows: connect, lazy tree, CodeMirror 6 SQL editor, streamed
results in a virtualized grid with client-side type-aware sorting, server-side cancel, multiple query tabs (one connection each).

Confirmed working on Windows (before the rename): saved connections, grid copy/selection, resizable columns, schema-aware
autocomplete. On 2026-10-15 the user reported "everything is working" for the later additions (table properties, TLS verify modes,
EXPLAIN, messages, sidebar, triggers/sequences, export, history, restored tabs) without itemizing what was tried. The renamed build has not been run on Windows.

Features: connect (incl. TLS verify-ca/verify-full with PEM or OS store), lazy tree with table properties (columns, indexes,
constraints, triggers, sequences, CREATE script), SQL editor with schema-aware autocomplete, streamed sortable grid with copy and
resizable columns, cancel, multiple tabs, EXPLAIN / EXPLAIN ANALYZE plan view, server messages tab, resizable sidebar,
export (CSV/TSV/JSON/JSONL) of the grid's rows or of a whole result past the 100,000-row cap,
deleting selected rows and editing cells in the grid without writing SQL,
query history (Ctrl+H), remembered tabs per server, version in the sidebar footer
(click to copy bug-report details) and the connection in the title bar.

Verified on Linux (PostgreSQL 16): 23 pg-core unit + 39 integration tests, 22 pg-profiles store tests + 12 history/workspace
tests (+1 ignored real credential store), 2 src-tauri tests, 107 UI unit tests, svelte-check clean, 182/182 end-to-end checks.
A 2,000,000-row export (143 MB) ran in 2.9 s with the engine's peak RSS at 5 MB.
Not verified: Excel opening the exported CSV, Windows certificate store as trust source, real RDS / company CA, plans from other
server versions (parser written against PG 16 JSON; PG 18 adds fields it ignores).

## Releases
`.github/workflows/release.yml` builds on a Windows and then a macOS runner when a `v*` tag is pushed and attaches both
Windows installers and the macOS disk image to one **draft** release, so the assets are reviewed before anything is public. A guard step fails the run when the tag does not
match the version in `src-tauri/tauri.conf.json`, which is what names the installer files; keep `package.json` and
`src-tauri/Cargo.toml` in step with it when bumping. Windows installers are unsigned and the
macOS app is not notarized (see the Next list).

## Screenshots
`e2e/screenshots.mjs` drives the real app through tauri-driver and writes `docs/img/*.png`; `e2e/demo.sql` is the
schema they are taken against. The committed set was rendered from a release build on Linux/WebKitGTK, whose fallback monospace font is
wider than the one WebView2 uses, so a timestamp column ellipsizes there that fits on Windows. Re-run the script on
Windows (without xvfb) for the rendering users actually see.

## Layout
- crates/pg-core: engine (tokio-postgres + rustls/ring), no UI deps; ddl.rs builds CREATE scripts; explain.rs runs EXPLAIN;
  notice.rs collects server messages; gridedit.rs resolves row identity and runs grid deletes and cell edits;
  export.rs is the CSV/JSON formatter for both export paths; query.rs defines the RowSink that streams a result to a file
- crates/pg-profiles: saved connections (profiles.json + OS credential store via keyring); history.rs, workspace.rs and
  jsonfile.rs (atomic JSON files for history and tabs)
- src-tauri: thin command layer; results stream over a Tauri Channel; export.rs (save dialog, `.part` files, the FileSink
  that writes a streaming export)
- src: Svelte UI (plan.ts, history.ts, layout.ts pure helpers with tests; export.ts holds only the options and file names;
  PlanView, MessagesView, ExportDialog, HistoryPanel components); e2e: WebDriver test; scripts/test-db.sh: throwaway
  Postgres (private CA, TLS) for tests

## Decisions
- Simple query protocol (text values, multi-statement scripts); column types via a prior `prepare` (single statement only).
- Client-side sorting on a 100,000-row cap per statement; UI warns when truncated. Sorting applies after the query finishes.
- Cap on a single statement cancels the server; scripts are never cancelled at the cap (would roll back the implicit transaction).
- Completion is signalled by finished/failed events on the same channel as rows (command return value can overtake channel messages).
- Custom virtualized grid instead of TanStack Table/Virtual.
- TLS: prefer/require encrypt without verification (libpq semantics). verify-ca = chain only; verify-full = chain + host name.
  Verifying modes never fall back to plain text. CA file replaces the system store when given. No client certificates, no revocation.
- Saved connections: settings in `%APPDATA%\dev.slon.app\profiles.json` (macOS: `~/Library/Application Support/dev.slon.app`; no secrets); password only if "Remember the password" is
  ticked, stored in Windows Credential Manager or macOS Keychain (service `slon`, key `connection:<id>`); a blank password uses the saved one only
  while host/port/user match; saves are atomic across file + credential store.
- Debug builds accept `SLON_MEMORY_SECRETS=1` (E2E never touches a real vault) and `SLON_EXPORT_DIR` (skips the native save dialog).
- Copy format: tab-separated, quoted when needed; single cell verbatim; NULL copies as empty. Grid drags use mouse events.
- Autocomplete: one catalog query per tab/database (cap 5,000 relations); bare columns from tables in the current statement.
- Table properties: CREATE script uses server `quote_ident`; gaps: grants, rules, policies, storage options, inheritance/partition
  children, foreign table options. Sequences from pg_depend (serial/OWNED BY and identity); numbers as text; `last_value` can run
  ahead of the rows with CACHE > 1.
- EXPLAIN: always `FORMAT JSON`. Analyze runs in BEGIN..ROLLBACK, or SAVEPOINT..ROLLBACK TO when a user transaction is open.
  One statement only (`prepare`d first). Not rolled back by Postgres: sequence values, outside-world calls.
- Server messages: connection driven through `poll_message`, queued in a NoticeBox; only order and elapsed time are reliable;
  cap 10,000 per run; LISTEN/NOTIFY not shown.
- Export: *Export* writes the rows the grid holds (<=100,000), in displayed sort order; *Export all rows* runs the statement
  once and streams every row to the file while the grid still shows its capped preview, so it is bounded by disk, not memory.
  One statement only (checked by the `prepare` that already runs), and it must return rows. Bytes go to `<name>.part` and the
  file is renamed only when complete. CSV per RFC 4180, NULL = empty field, empty string = `""`; JSON numbers keep server
  digits. The page may only write to a path the Rust-side save dialog returned.
- The file format is formatted in Rust (`pg-core/src/export.rs`), not in the page: streamed rows must not pass through the
  WebView, and two implementations of one format would drift. The port was diffed against the TypeScript original.
- Debug builds accept `SLON_MAX_ROWS` so the end-to-end test can shrink the grid's cap (it is 20,000 there).
- History/tabs: plain-text JSON files in the config folder, atomic writes; a damaged file is moved to `*.bad`. Password check on
  statements is best effort. Results are not persisted.
- Grid writes: catalog lookup, value quoting and the `SAVEPOINT` transaction probe are pipelined into one round trip
  (`join!`, not `try_join!` — the probe's answer must be read even when another leg failed, or its savepoint is
  orphaned); `BEGIN` rides with the statement. Three round trips per write. A refused edit rolls back to the probe's
  savepoint, so it never costs the person an open transaction of their own; a failed rollback is reported alongside the
  original error rather than swallowed. The busy guard is taken at the entry point (`row_identity`, `plan_delete`,
  `delete_rows`, `update_cell`), so a grid write cannot interleave with a statement running in the same tab.

## Next
Inserting rows in the grid, copy as INSERT/JSON, client certificates, import/export of saved
connections, EXPLAIN options (VERBOSE, SETTINGS, text view), comparing two plans, grants/rules/policies in table properties,
autocomplete for CTEs/functions/types, code signing for the Windows installers, notarization for macOS.
