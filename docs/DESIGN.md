# Design decisions worth knowing

Why Slon works the way it does. The current state and the to-do list are in [STATUS.md](STATUS.md).

**Simple query protocol, text values.** Statements run through the simple query protocol, so the
server formats every value exactly as `psql` would (dates, numerics, arrays, JSON, ...) and
scripts with several statements work. Column *types* come from a `prepare` beforehand, which is
only possible for a single statement; for scripts the grid falls back to inferring numeric
columns from their values.

**Client-side sorting, bounded.** Sorting happens in the UI on the rows received, using
the column type: numbers compare numerically and exactly (a `bigint` above 2^53 sorts correctly),
booleans `f < t`, NULL last when ascending like PostgreSQL. Results are capped at 100,000 rows per
statement and the status bar says so when a result is truncated, because a sort over a truncated
result is only a sort of what was fetched. Sorting is applied when the query finishes.

**Cancellation.** Each tab owns its connection, so cancelling one never touches another. Cancel
sends a real PostgreSQL cancel request. When a *single* statement hits the row cap, the server is
cancelled so it stops producing rows; scripts are never cancelled at the cap, because the error
would roll back the implicit transaction around the whole script (there is a test for exactly
that).

**Completion is ordered with the data.** A Tauri command's return value and its channel messages
travel on different paths, so a command can resolve before the last row batch is processed. The
backend therefore sends explicit `finished` / `failed` events on the same channel as the rows.

**TLS.** `prefer` / `require` encrypt the connection without verifying the server certificate,
like libpq's modes of the same name (so self-signed servers work). `verify-ca` checks that the
certificate chains to a trusted CA; `verify-full` also checks that it was issued for the host name you
typed (use the name in the certificate, not an IP, unless the certificate lists the IP). Trusted CAs
come from the PEM file you choose (needed for private CAs and AWS RDS: `global-bundle.pem`), or, when the
field is empty, from the operating system's store (Windows certificate store, macOS Keychain), like libpq's
`sslrootcert=system`. Both verifying modes refuse to fall back to plain text. Errors say what is wrong
("not signed by a CA you trust", "not issued for '<host>'", expired) and what to do about it.
Not supported yet: client certificates, CRL/OCSP revocation checks.

**Table properties.** Expanding a table runs a handful of catalog queries (columns with types,
defaults, identity/generated, comments; indexes; constraints; triggers; the sequences behind `serial` and
identity columns) and shows them under the table. Triggers show timing, events and level (`BEFORE INSERT OR
UPDATE · ROW`) and are flagged when disabled; sequences show their column and type, with last value, step and
range in the tooltip (with `CACHE` above 1 the last value can run ahead of the rows). The *CREATE script* is
rebuilt from the catalog, quoted by the server's own `quote_ident`: `serial` sequences are created before the
table and `OWNED BY` the column afterwards, identity options are kept when they differ from the defaults,
triggers follow the indexes (with `DISABLE` / `ENABLE REPLICA` / `ENABLE ALWAYS` when needed). Integration
tests replay the script on an empty slate and check that the result describes itself identically. Known
limits: grants, storage options, rules, policies, table inheritance / partition children are not included;
a foreign table's server and options are not reproduced; the trigger function is not part of the script.

**Explain.** *Explain* shows the plan the server would use without running anything; *Explain analyze*
really runs the statement and shows actual timings, row counts and buffers. Both ask for
`EXPLAIN (FORMAT JSON)` and the UI works from that document (the *Copy JSON* button hands it to tools
such as explain.dalibo.com). Analyze is wrapped in a transaction that is always rolled back, or, when you
have a transaction of your own open in the tab, in a savepoint so yours survives; effects PostgreSQL does
not roll back (sequence values, calls to the outside world) still happen. Only one statement can be
explained: a script is refused before anything runs, because `EXPLAIN` would otherwise execute whatever
follows the first statement. The tree shows, per node, its *own* time or cost (children subtracted) as a
share of the whole, and flags row estimates that are 10x off, sorts and hashes that spilled to disk,
filters that discarded 90% or more of the rows read, parallel workers that did not start, and index-only
scans with heap fetches. Self time is summed over all loops; for parallel nodes it is an approximation.

**Server messages.** `RAISE NOTICE`, warnings (`there is no transaction in progress`), `NOTICE: ... does
not exist, skipping`, `VACUUM VERBOSE` output and the like arrive in a **Messages** tab next to Results,
with severity, detail, hint, the function call stack (`CONTEXT`) and the time since the run started.
The tab opens by itself for a statement that returns no rows, and messages show up while the statement is
still running (a `DO` block reporting progress). A run that fails keeps the messages raised before the
error. *Copy all* produces psql-style text. The engine drives the connection through `poll_message`
because merely awaiting the connection discards notices. Limits: messages are not tied to a particular
statement of a script (the connection can run ahead of the reader, so only their order and time are
reliable), at most 10,000 are shown per run (a closing line says how many were left out), and
`LISTEN/NOTIFY` notifications are not shown.

**Sidebar width.** Drag the border between the sidebar and the query area (double-click or Enter resets it;
arrow keys, Shift+arrows, Home and End work when it has focus). The width is kept between 180 px and 800 px,
never leaves the query area under 360 px, and is remembered in the webview's local storage (if storage is
unavailable the app starts at the default width).

**Saved connections.** Settings (name, host, port, database, user, SSL mode, last-used time) live in
`profiles.json` in the app's config folder (`%APPDATA%\dev.slon.app` on Windows, `~/Library/Application Support/dev.slon.app` on macOS). A password is only stored
if you tick *Remember the password*, and then it goes to the operating system's credential store
(Windows Credential Manager or macOS Keychain, entry `slon` / `connection:<id>`), never into the file. The UI only ever
learns *whether* a password is saved. A blank password field means "use the saved one", but only while
host, port and user still match the profile, so editing the host cannot send the saved password
somewhere else. Saving changes the password and the file together: if the file write fails the
credential is rolled back. A damaged or newer-format `profiles.json` is reported and left untouched,
never overwritten. Debug builds honour `SLON_MEMORY_SECRETS=1` to keep passwords in memory (used by
the end-to-end test so it never touches a real vault).

**macOS.** One code base, with the differences in two places: `src/lib/platform.ts` (UI) and
`src-tauri/src/macos.rs` (shell). Shortcuts use Command, and *only* Command: Ctrl+A, Ctrl+H, Ctrl+T and others
are the system's text-editing keys and stay with the editor. History is ⌘Y because ⌘H hides the app. The menu
bar is Tauri's default without *Close Window*, which owns ⌘W and would quit the app when the page does not get
the key first. The system's smart dashes and quotes are switched off for the app, since they can turn `--` into
a dash and `'` into a curly quote inside SQL. The app is signed ad hoc and not notarized: Apple Silicon refuses
unsigned code altogether, while Gatekeeper still wants a one-time approval. An ad-hoc signature changes with
every build, so the Keychain may ask again after an update before it hands over a saved password.

**Copying.** Click a cell, drag or Shift+click / Shift+arrows for a block, click a row number for whole
rows, Ctrl+A for everything. Ctrl+C copies tab-separated text that pastes straight into Excel (values with
tabs, line breaks or quotes are quoted); a single cell is copied verbatim; NULL becomes an empty field.
Ctrl+Shift+C adds the column names. Sorting clears the selection, because the rows move.

**Autocomplete.** When a tab opens, one catalog query fetches every relation and its columns (capped at
5,000 relations). Qualified names (`schema.table.`, `alias.`) come from CodeMirror's SQL schema support;
bare column names are suggested from the tables the *current statement* mentions (`FROM`, `JOIN`,
`UPDATE`, `INTO`), and names that need quoting are inserted quoted. The names refresh by themselves after
a statement containing `CREATE`/`ALTER`/`DROP`, and with the *Refresh names* button. Limits: comma-joined
tables (`FROM a, b`), CTE and subquery column names are not resolved.

**Export.** Two ways out, one file format. *Export* saves what the grid holds (at most the 100,000 rows
it keeps, in the sorted order currently shown). *Export all rows* ignores that cap: it runs the statement
and writes every row the server returns straight to disk. Both offer CSV/TSV, JSON (array of objects) and
JSON Lines, and both remember their options. The file is chosen in the native save dialog, which is
opened by the Rust side; the page can only write to a path that dialog just returned, and only
`.csv/.tsv/.json/.jsonl/.txt`. CSV follows RFC 4180 (CRLF line ends); like `COPY ... CSV`, NULL is an
empty field and an empty string is `""`. A UTF-8 byte order mark is on by default because Excel on
Windows otherwise garbles č, ć, š, đ. In JSON, numbers keep the digits the server sent (no float rounding
of bigint/numeric), booleans become true/false, json/jsonb values are embedded as JSON, and everything
else is a string. The end-to-end test sets `SLON_EXPORT_DIR` (debug builds only) to skip the native
dialog, and `SLON_MAX_ROWS` to shrink the grid's cap so the gap between the two paths is testable without
100,000 rows.

**Export all rows: one run, two sinks.** The obvious way to lift the cap — re-run the query and stream
that — means a second, later snapshot: a file that can disagree with the preview it was started from, and
a sort order that cannot be reproduced because the grid's sort is a client-side comparator over rows the
file never passes through. So the file is chosen *first* and the statement runs once, feeding both. The
grid still gets its first 100,000 rows and still says it was truncated; a `RowSink` handed to the query
engine gets every row as it streams past, and the early cancel that normally stops the server at the cap
is suppressed. Rows written this way never reach the page at all, so the result is bounded by the disk
rather than by memory: two million rows (143 MB) exported in 2.9 s with the engine's peak RSS at 5 MB.
The file comes out in the server's order — `ORDER BY` is the way to choose one, which is also what
pgAdmin's cursor-based grid leaves you with.

A sink writes one result set into one file, so anything that would produce a different number of them is
refused before a single row moves: the `prepare` that already runs for column types also tells us whether
this is one statement, and whether it returns rows at all. Bytes go to `<name>.part` and the file is
renamed only once it is complete, so a cancelled, failed or refused export never leaves something that
looks finished — and `finish()` is called only on the way out of a run that did not fail.

**One formatter, in Rust.** The CSV/JSON formatting used to live in TypeScript, which worked while the
only source of rows was the grid. Streaming made that untenable: rows that must not pass through the page
cannot be formatted by it, so there would have been two implementations of one file format that must
agree byte for byte. The formatter is now `crates/pg-core/src/export.rs` and the grid's export sends rows
to it rather than finished text. The port was checked by running both implementations over the same
awkward fixture — NaN, 2^53+1, `01`, embedded jsonb, CRLF, BOM, control characters, duplicate column
names — and diffing the bytes.

**Query history.** Every run (not Explain) is recorded in `history.json` in the config folder: the statement, server
(`user@host:port`), database, success or the error, duration, rows. The *History* button (Ctrl+H) opens a panel with
search, an *All servers* switch (default: this server only), *New tab* (also double-click) and *Use here* (replaces the
text of the current tab). Running the same statement again right away updates the entry (×N) instead of adding one.
Newest 1,000 are kept; statements over 100 KB are not recorded. Statements that look like they carry a password
(`PASSWORD 'x'`, `password=x`, `PASSWORD $$x$$`, also inside comments) are never stored: a best-effort check, so keep real
secrets out of SQL anyway. *Record history* in the panel switches recording off; *Clear* is two clicks. The file is plain
text. A damaged file is moved to `history.json.bad` and the history starts empty.

**Remembered tabs.** The open tabs of each server (title, database, text, which one was in front) are saved about 0.7 s
after the last change and on disconnect, in `workspaces.json`, and come back when you connect to the same
`user@host:port` ("Restored N tabs"). Restored tabs connect only when first used, so 20 tabs are not 20 connections.
Results are not saved. A fresh connection with one empty tab saves nothing. At most 50 tabs per server and 50 servers.
Closing all tabs forgets them.

**Deleting rows from the grid.** Select whole rows (click a row number, Shift to extend) and *Delete rows*
builds the statement for you. A row is only deletable when it can be traced back to exactly one row of one table:
the server reports a table OID and an attribute number per result column, so there is no SQL to parse and
`SELECT id AS whatever` still works — the key is matched by position in the table, not by name. All three rules must
hold: the columns come from a single ordinary table (not a join, a view, an aggregate or an expression), that table
has a primary key, and every key column is in the result. The button stays visible and disabled when they do not, with
the reason in the tooltip, because "nothing happens" is the worst answer. The identity is resolved by one catalog
query in the background after each run, so it costs nothing until it is needed.

Three things make it safe. The confirmation shows the exact statement, which `plan_delete` and `delete_rows` build the
same way from the same input, so the preview cannot drift from what runs. Every identifier and value is quoted by the
server (`quote_ident`, `quote_nullable`) in one round trip, never escaped by hand. And the delete runs in a transaction
that is rolled back unless the affected count is exactly the number of rows selected — so a key that turned out not to
be unique, or a row somebody else deleted first, changes nothing. If a transaction of the user's is already open a
savepoint is used instead, leaving their transaction in charge of the outcome. The grid shows a sort as a permutation,
so the selected *visual* rows are mapped back through it before the key values are read; at most 1,000 rows at a time.
Not done: editing cells, inserting rows, and `ON DELETE CASCADE` is the server's business, so a delete can still remove
more rows elsewhere than the one you confirmed.

**Editing cells.** *Edit* in the toolbar is a switch rather than a button (`role="switch"`, `aria-checked`), because it turns writing on
for the whole grid rather than doing one thing, and it reads "Editing" while it is on. It is off for every new result, because
writing to a table should take a deliberate act and not a stray double-click. With it on, editable cells take a
double-click, Enter saves, Escape abandons, and Ctrl+0 writes NULL (there has to be a gesture for it, or typing nothing
could only ever mean the empty string). Editability is decided per column from the same identity lookup the delete
uses: a computed column has no position in the table, a stored generated column and a `GENERATED ALWAYS AS IDENTITY`
column are rejected by the server, and `GENERATED BY DEFAULT` is fine. A read-only cell says why in its tooltip, and while the switch is on the cells that cannot be written are dimmed, so
which columns are writable is visible without hovering each one.

The value the grid holds is the server's own text for that value, so an edit is text out and text back in through the
type's input function and nothing has to be parsed on the way. The UPDATE returns the column, so the grid shows what
was *stored* rather than what was typed: `1.5` into a `numeric(10,2)` comes back as `1.50`. The value in the guard and in the returned row is rendered with `format('%s', col)`, not `col::text`: casting
`character(n)` to text drops the trailing padding the wire form carries, so a text-cast guard could never match and
every edit of a `char` column was refused as a conflict. `format` runs the type's own output function — the one the
result rows were built with — and needs no equality operator, so `json`, `xml` and `point` work too; it renders NULL
as an empty string, so NULL is kept apart with an explicit CASE.

Each edit also carries the old value into the WHERE clause, `IS NOT DISTINCT FROM` so a NULL old value matches. Zero
rows affected then means somebody else changed the row, and the edit is rolled back and reported instead
of overwriting them. A successful write says so over the grid: "Saved label in 4 ms", or "Saved price as 1.50" when the server stored
something other than what was typed — without that line the value visibly changing looks like the edit went wrong.

**Round trips, and whose transaction it is.** An edit happens while someone waits, so on a remote server every round
trip is felt. The catalog lookup, the value quoting and the transaction probe need nothing from each other, so they are
polled together with `join!` and tokio-postgres pipelines them onto the connection as one round trip; `BEGIN` then
travels with the statement in a single simple-query batch. Three round trips per write instead of six.

Whether the person already has a transaction open decides how the write is wrapped, and the probe that answers it is
`SAVEPOINT`: outside a transaction block the server answers 25P01 and nothing happens, so one attempt both asks the
question and, when the answer is yes, leaves behind exactly the savepoint the statement needs. That savepoint is what
keeps a refused edit from costing them work: a letter typed into an `int4` would otherwise abort their whole
transaction, and instead it rolls back to the savepoint. The probe runs before the request has been checked, so a
request Slon refuses hands the savepoint back by rolling back to it — which also rescues their transaction if it was
Slon's own catalog read that failed inside it. Undoing is not best-effort: when the statement failed *and* the undo
failed, both are reported, because the connection is then sitting in a transaction nobody has ended and the person
has to run `ROLLBACK` before the tab is usable again.

`join!` rather than `try_join!`, deliberately: `try_join!` abandons the other futures on the first error, and the
probe's answer has to be read even when the catalog lookup failed, or its savepoint would be left behind.

`row_identity`, `plan_delete`, `delete_rows` and `update_cell` all take the tab's busy guard before their first query
and hold it to the end, so a grid write cannot interleave with a statement running in the same tab — one connection per
tab means interleaving would mean queueing behind a result stream, or landing in the middle of someone's transaction.
The guard is taken once, at the entry point, and the inner helpers run without it.

A value the column will not take (a letter in an `int4`, a constraint, a conflict) leaves the editor open holding what
was typed, outlined in red, with the server's own message over the grid for eight seconds; Escape then abandons it and
the cell keeps its old value. The editor is `readonly` rather than `disabled` while the write is in flight, because a
disabled input loses focus and the next keystroke would go to the grid.

Not done: inserting rows, and editing several cells before one save.

**Version and title bar.** The sidebar footer reads `Slon <version> · PostgreSQL <server version>`; clicking it copies
those lines plus the OS and architecture, which is what a bug report needs. The copied text deliberately carries no host,
user or database name, so it can be pasted into a public issue. The version comes from `tauri.conf.json` through Tauri's
own package info, so the footer cannot drift from the version in the installer's file name, and a debug build says so.
There is no menu bar: a Help > About dialog would mean building that whole surface for one item. The title bar instead
carries `user@host:port — Slon` while connected and the app name alone when not, because which server a window talks
to is the thing you can get wrong. The native window title is set from Rust (`set_window_title`); the document title is
kept identical for the tools that read that instead.

**App icon.** Side-view elephant facing right on a blue tile. Source: `assets/icon.svg` (vector) and
`assets/icon-1024.png`; regenerate the set with `npx tauri icon assets/icon-1024.png`, then delete the
unused `android/`, `ios/`, `Square*` and `StoreLogo` files it also writes (only the files listed in
`tauri.conf.json` and `icon.png` are used).
