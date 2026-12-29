<script lang="ts">
  import { deletability, savedMessage } from './griddata';
  import Editor from './Editor.svelte';
  import DeleteDialog from './DeleteDialog.svelte';
  import ExportDialog from './ExportDialog.svelte';
  import type { ExportOptions } from './export';
  import Grid from './Grid.svelte';
  import Icon from './Icon.svelte';
  import MessagesView from './MessagesView.svelte';
  import { hasWarning } from './messages';
  import { shortcut } from './platform';
  import PlanView from './PlanView.svelte';
  import { app, type QueryTab } from './store.svelte';

  let { tab }: { tab: QueryTab } = $props();

  let editor: Editor;
  let pane: HTMLDivElement;
  let editorHeight = $state(260);

  const running = $derived(tab.status === 'running');
  /** Which export dialog is open, if any: the grid's rows or the whole result. */
  let exporting = $state<'grid' | 'all' | null>(null);
  let deleting = $state(false);
  let grid = $state<ReturnType<typeof Grid> | null>(null);
  const canDelete = $derived(
    deletability(tab.columns, tab.identity, tab.identityError, tab.selectedRows, running),
  );
  // Editing is offered only where at least one column could actually be written.
  const anyEditable = $derived(tab.editable.some((v) => v.ok));
  const editReason = $derived(
    tab.editable.find((v) => !v.ok)?.reason ?? 'These rows cannot be edited',
  );
  const canExport = $derived(tab.columns.length > 0 && tab.status === 'idle' && tab.rows.length > 0);
  // Exporting everything needs a statement, not a result: it runs the thing itself.
  const canExportAll = $derived(tab.status === 'idle' && tab.sql.trim().length > 0);

  /** Run the statement in the editor, writing every row it returns to `path`. */
  async function exportAll(options: ExportOptions): Promise<boolean> {
    const { text, offset } = editor.getRunText();
    editor.clearError();
    return tab.exportAll(text, options, offset);
  }

  function run() {
    if (tab.status !== 'idle') return;
    const { text, offset } = editor.getRunText();
    editor.clearError();
    void tab.run(text, offset);
  }

  function explain(analyze: boolean) {
    if (tab.status !== 'idle') return;
    const { text, offset } = editor.getRunText();
    editor.clearError();
    void tab.explain(text, offset, analyze);
  }

  const messageCount = $derived.by(() => {
    void tab.messagesVersion;
    return tab.messages.length;
  });
  const messageWarning = $derived.by(() => {
    void tab.messagesVersion;
    return hasWarning(tab.messages);
  });

  // The text can be replaced from outside (picking a statement from the history).
  $effect(() => {
    const text = tab.sql;
    if (editor && editor.getText() !== text) editor.setText(text);
  });

  // Underline the position the server pointed at.
  $effect(() => {
    void tab.errorSeq;
    const e = tab.error;
    if (e?.kind === 'query' && e.position) editor?.showError(e.position, tab.errorOffset, e.message);
  });

  function startDrag(e: PointerEvent) {
    const startY = e.clientY;
    const startH = editorHeight;
    const move = (ev: PointerEvent) => {
      editorHeight = Math.max(80, Math.min(startH + ev.clientY - startY, pane.clientHeight - 170));
    };
    const up = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
  }

  function duration(ms: number | null) {
    if (ms === null) return '';
    return ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(2)} s`;
  }

  const rowCount = $derived.by(() => {
    void tab.rowsVersion;
    return tab.rows.length;
  });
</script>

{#if deleting}
  <DeleteDialog
    {tab}
    onclose={() => (deleting = false)}
    ondone={(m) => {
      grid?.clearSelection();
      app.flash(m);
    }}
  />
{/if}

{#if exporting}
  <ExportDialog
    scope={exporting}
    columns={tab.columns}
    rows={tab.rows}
    sort={tab.sort}
    truncated={tab.truncated}
    onclose={() => (exporting = null)}
    ondone={(m) => app.flash(m)}
    onall={exportAll}
  />
{/if}

<div class="pane" bind:this={pane}>
  <div class="toolbar">
    <button class="primary" onclick={run} disabled={tab.status !== 'idle'} title={`Run\n${shortcut('Mod+Enter')} or F5. Runs the selection if there is one.`}>
      <Icon name="play" size={14} /><span class="label">Run</span>
    </button>
    <button onclick={() => tab.cancel()} disabled={!running} title={'Cancel\nStop the running query.'}>
      <Icon name="stop" size={14} /><span class="label">Cancel</span>
    </button>
    <button
      onclick={() => explain(false)}
      disabled={tab.status !== 'idle'}
      title={'Explain\nShow the execution plan the server would use. The statement is not run.'}
      data-testid="explain"
    >
      <Icon name="plan" size={14} /><span class="label">Explain</span>
    </button>
    <button
      class="lesser"
      onclick={() => explain(true)}
      disabled={tab.status !== 'idle'}
      title={'Explain analyze\nRun the statement and show the real plan with timings. Changes are rolled back.'}
      data-testid="explain-analyze"
    >
      <Icon name="stopwatch" size={14} /><span class="label">Explain analyze</span>
    </button>
    <button
      onclick={() => (exporting = 'grid')}
      disabled={!canExport}
      title={'Export\nSave the rows the grid holds as CSV, TSV, JSON or JSON Lines.'}
      data-testid="export"
    >
      <Icon name="export" size={14} /><span class="label">Export</span>
    </button>
    <button
      class="lesser"
      onclick={() => (exporting = 'all')}
      disabled={!canExportAll}
      title={'Export all rows\nRun the statement and write every row it returns straight to a file, past the grid\u2019s 100,000-row limit.'}
      data-testid="export-all"
    >
      <Icon name="exportAll" size={14} /><span class="label">Export all rows</span>
    </button>
<!-- A switch, not a button: it turns writing on for the whole grid, so it should not look
         like the one-shot actions beside it. -->
    <button
      class="toggle"
      role="switch"
      aria-checked={tab.editMode}
      onclick={() => (tab.editMode = !tab.editMode)}
      disabled={!anyEditable || running}
      title={`${tab.editMode ? 'Editing' : 'Edit'}\n${
        anyEditable ? `Let cells be edited: double-click a cell, Enter saves, ${shortcut('Mod+0')} sets NULL.` : editReason
      }`}
      data-testid="edit-mode"
    >
      <span class="track"><span class="knob"></span></span>
      <span class="label">{tab.editMode ? 'Editing' : 'Edit'}</span>
    </button>
    <button
      class="lesser"
      onclick={() => (deleting = true)}
      disabled={!canDelete.ok}
      title={`Delete rows\n${
        canDelete.ok
          ? `Delete the selected rows from ${tab.identity?.schema}.${tab.identity?.table}.`
          : canDelete.reason
      }`}
      data-testid="delete-rows"
    >
      <Icon name="trash" size={14} /><span class="label">Delete rows</span>
    </button>
    <button
      class="ghost lesser"
      onclick={() => tab.loadCompletion()}
      disabled={tab.completionLoading}
      title={'Refresh names\nReload the table and column names used for autocompletion.'}
      data-testid="refresh-schema"
    >
      <Icon name="refresh" size={14} /><span class="label">Refresh names</span>
    </button>
    <span class="spacer"></span>
    <span class="db" title="Database of this tab"><Icon name="database" size={14} /> {tab.database}</span>
  </div>

  <div class="editor" style:height="{editorHeight}px">
    <Editor bind:this={editor} value={tab.sql} schema={tab.completion} onchange={(v) => (tab.sql = v)} onrun={run} />
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="splitter" onpointerdown={startDrag} role="separator" aria-orientation="horizontal" aria-label="Resize editor"></div>

  <div class="results">
    {#if tab.error}
      <div class="banner" class:cancelled={tab.error.kind === 'cancelled'} role="alert">
        <Icon name="alert" size={16} />
        <div class="text">
          <strong>{tab.error.message}</strong>
          {#if tab.error.detail}<div>{tab.error.detail}</div>{/if}
          {#if tab.error.hint}<div class="meta">Hint: {tab.error.hint}</div>{/if}
          {#if tab.error.sqlstate && tab.error.kind !== 'cancelled'}
            <div class="meta">SQLSTATE {tab.error.sqlstate}</div>
          {/if}
        </div>
        {#if tab.error.kind === 'connection'}
          <button onclick={() => tab.reconnect()}>Reconnect</button>
        {/if}
      </div>
    {/if}

    {#if tab.plan || messageCount > 0}
      <div class="views" role="tablist" aria-label="Result view">
        <button role="tab" aria-selected={tab.view === 'results'} class:active={tab.view === 'results'} onclick={() => (tab.view = 'results')} data-testid="view-results">
          Results
        </button>
        {#if messageCount > 0}
          <button role="tab" aria-selected={tab.view === 'messages'} class:active={tab.view === 'messages'} onclick={() => (tab.view = 'messages')} data-testid="view-messages">
            Messages <span class="badge" class:warn={messageWarning} data-testid="messages-badge">{messageCount.toLocaleString()}</span>
          </button>
        {/if}
        {#if tab.plan}
          <button role="tab" aria-selected={tab.view === 'plan'} class:active={tab.view === 'plan'} onclick={() => (tab.view = 'plan')} data-testid="view-plan">
            Plan{tab.plan.analyzed ? '' : ' (estimated)'}
          </button>
        {/if}
      </div>
    {/if}

    <div class="body">
      {#if tab.view === 'messages'}
        <MessagesView messages={tab.messages} version={tab.messagesVersion} {running} />
      {:else if tab.view === 'plan' && tab.plan}
        <PlanView plan={tab.plan} json={tab.planJson} sql={tab.planSql} />
      {:else if tab.columns.length > 0}
        <Grid
          bind:this={grid}
          columns={tab.columns}
          rows={tab.rows}
          version={tab.rowsVersion}
          {running}
          bind:sort={tab.sort}
          bind:selectedRows={tab.selectedRows}
          editMode={tab.editMode}
          editable={tab.editable}
          onedit={async (r, c, v) => {
            const out = await tab.updateCell(r, c, v);
            return savedMessage(tab.columns[c].name, v, out.stored, out.elapsedMs);
          }}
        />
      {:else if tab.message}
        <div class="placeholder">{tab.message}</div>
      {:else if !tab.error}
        <div class="placeholder">
          {tab.status === 'opening' ? 'Connecting…' : running ? 'Running…' : 'Run a query to see its results here.'}
        </div>
      {/if}
    </div>
  </div>

  <div class="status">
    {#if running}
      <span class="spinner"></span>
      <span>Running… {rowCount.toLocaleString()} rows received</span>
    {:else if tab.view === 'messages'}
      <span>{messageCount.toLocaleString()} message{messageCount === 1 ? '' : 's'}</span>
      {#if tab.message}
        <span class="sep">·</span>
        <span class="statusmsg">{tab.message}</span>
      {/if}
      <span class="sep">·</span>
      <span>{duration(tab.elapsedMs)}</span>
    {:else if tab.view === 'plan' && tab.plan}
      <span>{tab.plan.analyzed ? 'Plan with actual timings' : 'Estimated plan'}</span>
      <span class="sep">·</span>
      <span>{duration(tab.elapsedMs)}</span>
    {:else if tab.columns.length > 0}
      <span>{rowCount.toLocaleString()} row{rowCount === 1 ? '' : 's'}</span>
      <span class="sep">·</span>
      <span>{duration(tab.elapsedMs)}</span>
      {#if tab.truncated}
        <span class="warn">
          <Icon name="alert" size={13} />
          <span class="warntext">
            Showing only the first {rowCount.toLocaleString()} rows; sorting applies to these rows only
          </span>
        </span>
      {/if}
      {#if tab.exported}
        <span class="sep">·</span>
        <span data-testid="exported-note">
          {tab.exported.rows.toLocaleString()} row{tab.exported.rows === 1 ? '' : 's'} written to file
        </span>
      {/if}
    {:else if tab.elapsedMs !== null}
      <span>{duration(tab.elapsedMs)}</span>
    {/if}
    <span class="spacer"></span>
    <span class="hintkeys">{shortcut('Mod+Enter')} runs · a selection runs alone</span>
  </div>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    container: pane / inline-size;
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .track {
    position: relative;
    flex: none;
    width: 26px;
    height: 14px;
    border-radius: 7px;
    background: var(--muted);
    transition: background 0.12s ease;
  }
  .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: #fff;
    transition: transform 0.12s ease;
  }
  .toggle[aria-checked='true'] {
    border-color: var(--accent);
    color: var(--text);
  }
  .toggle[aria-checked='true'] .track {
    background: var(--accent);
  }
  .toggle[aria-checked='true'] .knob {
    transform: translateX(12px);
  }
  @media (prefers-reduced-motion: reduce) {
    .track,
    .knob {
      transition: none;
    }
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
  }
  /* Buttons are a fixed height, so a label that wraps is a label that gets cut off.
     Rather than let them shrink, they give up their text: every one has a title, and
     the icon stays. The longer, less-used actions go first so that a pane only
     slightly too narrow does not turn into a row of anonymous icons. */
  .toolbar button {
    flex: none;
    white-space: nowrap;
  }
  @container pane (max-width: 1000px) {
    .toolbar button.lesser .label {
      display: none;
    }
    .toolbar button.lesser:not(.ghost) {
      padding: 0 8px;
    }
  }
  @container pane (max-width: 680px) {
    .toolbar button:not(.primary) .label {
      display: none;
    }
    .toolbar button:not(.primary):not(.ghost) {
      padding: 0 8px;
    }
  }
  .spacer {
    flex: 1;
  }
  .db {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    color: var(--muted);
  }
  .editor {
    flex: none;
    min-height: 0;
    border-bottom: 1px solid var(--border);
  }
  .splitter {
    flex: none;
    height: 5px;
    margin: -3px 0;
    cursor: row-resize;
    position: relative;
    z-index: 5;
  }
  .splitter:hover {
    background: var(--accent);
    opacity: 0.5;
  }
  .results {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .body {
    flex: 1;
    min-height: 0;
  }
  .views {
    display: flex;
    gap: 2px;
    padding: 4px 10px 0;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
  }
  .views button {
    border-radius: 6px 6px 0 0;
    border-bottom-color: transparent;
    background: transparent;
    color: var(--muted);
  }
  .badge {
    display: inline-block;
    min-width: 18px;
    padding: 0 5px;
    margin-left: 2px;
    border-radius: 9px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    font-size: 11px;
    text-align: center;
  }
  .badge.warn {
    background: var(--warn-bg);
    color: var(--warn);
    border-color: var(--warn);
  }
  .statusmsg {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .views button.active {
    background: var(--panel-2);
    color: var(--text);
    font-weight: 600;
  }
  .banner {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px 14px;
    background: var(--danger-bg);
    color: var(--danger);
    border-bottom: 1px solid var(--border);
    max-height: 40%;
    overflow: auto;
  }
  .banner.cancelled {
    background: var(--warn-bg);
    color: var(--warn);
  }
  .banner .text {
    flex: 1;
    word-break: break-word;
    white-space: pre-wrap;
  }
  .meta {
    margin-top: 2px;
    font-size: 12px;
    opacity: 0.85;
  }
  .placeholder {
    display: grid;
    place-items: center;
    height: 100%;
    color: var(--muted);
    padding: 24px;
    text-align: center;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 28px;
    padding: 0 12px;
    border-top: 1px solid var(--border);
    background: var(--panel-2);
    color: var(--muted);
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
  }
  .sep {
    opacity: 0.5;
  }
  .warn {
    display: inline-flex;
    flex: 0 1 auto;
    min-width: 0;
    gap: 5px;
    align-items: center;
    margin-left: 10px;
    color: var(--warn);
  }
  .warntext {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .hintkeys {
    flex: none;
    opacity: 0.8;
  }
</style>
