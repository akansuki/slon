use pg_core::{
    CompletionSchema, ConnectionConfig, ConnectionInfo, DeleteOutcome, DeletePlan, DeleteRequest,
    ExplainResult, PgError, QueryEvent, QueryOptions, Registry, Relation, RowIdentity,
    TableDetails, UpdateOutcome, UpdateRequest,
};
use pg_profiles::{
    HistoryEntry, HistoryInput, HistoryStore, KeyringSecrets, MemorySecrets, Profile, ProfileInput,
    ProfileStore, SecretStore, Workspace, WorkspaceStore,
};
mod export;
mod macos;

use serde::Serialize;
use tauri::{ipc::Channel, Manager, State};

/// What build this is, for the footer and for bug reports.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BuildInfo {
    /// The version in tauri.conf.json, which is also the one in the installer's name.
    version: String,
    os: String,
    arch: String,
    debug: bool,
}

#[tauri::command]
fn build_info(app: tauri::AppHandle) -> BuildInfo {
    BuildInfo {
        version: app.package_info().version.to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        debug: cfg!(debug_assertions),
    }
}

/// The title bar carries the connection, so it says which server this window talks to.
#[tauri::command]
fn set_window_title(app: tauri::AppHandle, title: String) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_title(&title);
    }
}

/// Name under which passwords appear in the system's credential store (Windows Credential
/// Manager, macOS Keychain).
const CREDENTIAL_SERVICE: &str = "slon";

struct AppState {
    registry: Registry,
    profiles: ProfileStore,
    history: HistoryStore,
    workspaces: WorkspaceStore,
}

/// Connects. With `profile_id` and an empty password, the saved password of that profile
/// is used (only while host, port and user still match the profile).
#[tauri::command]
async fn connect(
    state: State<'_, AppState>,
    mut config: ConnectionConfig,
    profile_id: Option<String>,
) -> Result<ConnectionInfo, PgError> {
    if let (Some(id), true) = (&profile_id, config.password.is_empty()) {
        if let Some(saved) =
            state
                .profiles
                .password_for_connect(id, &config.host, config.port, &config.user)?
        {
            config.password = saved;
        }
    }
    let info = state.registry.connect(config).await?;
    if let Some(id) = profile_id {
        // Remembering the last-used time is a convenience; never fail a connect over it.
        let _ = state.profiles.touch(&id);
    }
    Ok(info)
}

#[tauri::command]
fn list_profiles(state: State<'_, AppState>) -> Result<Vec<Profile>, PgError> {
    state.profiles.list()
}

#[tauri::command]
fn save_profile(state: State<'_, AppState>, input: ProfileInput) -> Result<Profile, PgError> {
    state.profiles.save(input)
}

#[tauri::command]
fn delete_profile(state: State<'_, AppState>, id: String) -> Result<(), PgError> {
    state.profiles.delete(&id)
}

#[tauri::command]
fn disconnect(state: State<'_, AppState>, connection_id: u64) -> Result<(), PgError> {
    state.registry.disconnect(connection_id)
}

#[tauri::command]
async fn list_databases(
    state: State<'_, AppState>,
    connection_id: u64,
) -> Result<Vec<String>, PgError> {
    state.registry.list_databases(connection_id).await
}

#[tauri::command]
async fn list_schemas(
    state: State<'_, AppState>,
    connection_id: u64,
    database: String,
) -> Result<Vec<String>, PgError> {
    state.registry.list_schemas(connection_id, &database).await
}

#[tauri::command]
async fn list_relations(
    state: State<'_, AppState>,
    connection_id: u64,
    database: String,
    schema: String,
) -> Result<Vec<Relation>, PgError> {
    state
        .registry
        .list_relations(connection_id, &database, &schema)
        .await
}

#[tauri::command]
async fn table_details(
    state: State<'_, AppState>,
    connection_id: u64,
    database: String,
    schema: String,
    name: String,
) -> Result<TableDetails, PgError> {
    state
        .registry
        .table_details(connection_id, &database, &schema, &name)
        .await
}

#[tauri::command]
async fn completion_schema(
    state: State<'_, AppState>,
    connection_id: u64,
    database: String,
) -> Result<CompletionSchema, PgError> {
    state
        .registry
        .completion_schema(connection_id, &database)
        .await
}

#[tauri::command]
async fn open_tab(
    state: State<'_, AppState>,
    connection_id: u64,
    database: Option<String>,
) -> Result<u64, PgError> {
    state
        .registry
        .open_tab(connection_id, database.as_deref())
        .await
}

#[tauri::command]
fn close_tab(state: State<'_, AppState>, tab_id: u64) -> Result<(), PgError> {
    state.registry.close_tab(tab_id)
}

/// The row cap the grid is run with.
///
/// Debug builds accept `SLON_MAX_ROWS` so the end-to-end test can shrink it: the whole
/// point of *Export all rows* is the gap between what the grid holds and what the file
/// gets, and proving that with the real cap would mean generating 100,000 rows per check.
fn query_options() -> QueryOptions {
    let mut opts = QueryOptions::default();
    if cfg!(debug_assertions) {
        if let Some(n) = std::env::var("SLON_MAX_ROWS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|n| *n > 0)
        {
            opts.max_rows = n;
        }
    }
    opts
}

/// Where *Export all rows* should write, when a run is also an export.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportRequest {
    path: String,
    options: pg_core::ExportOptions,
}

/// What the page needs for the "saved" message. Carried on the command's return value
/// rather than the channel: unlike a row batch it has nothing to be ordered against.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportDone {
    path: String,
    rows: u64,
}

/// Streams `QueryEvent`s over `on_event`. Completion is signalled by a final
/// `finished` / `failed` event on the same channel, so the frontend sees it strictly
/// after the last row batch. The command itself only errors if the channel is gone.
///
/// With `export` set, every row additionally goes to that file as it streams, past the row
/// cap that bounds what the grid is sent. One run feeds both, so the preview on screen and
/// the file on disk come from the same execution rather than two of them.
#[tauri::command]
async fn run_query(
    state: State<'_, AppState>,
    tab_id: u64,
    sql: String,
    export: Option<ExportRequest>,
    on_event: Channel<QueryEvent>,
) -> Result<Option<ExportDone>, PgError> {
    let emit = |event| {
        // The frontend may have navigated away; losing events then is fine.
        let _ = on_event.send(event);
    };
    let opts = query_options();

    let (result, done) = match export {
        None => (
            state.registry.run_query(tab_id, &sql, &opts, emit).await,
            None,
        ),
        Some(request) => {
            let mut sink = export::FileSink::create(request.path.into(), request.options)?;
            let result = state
                .registry
                .run_query_into(tab_id, &sql, &opts, emit, Some(&mut sink))
                .await;
            if result.is_ok() {
                let done = ExportDone {
                    path: sink.path().to_string_lossy().into_owned(),
                    rows: sink.rows(),
                };
                (result, Some(done))
            } else {
                // Nothing usable was written, so leave no half-file behind.
                sink.discard();
                (result, None)
            }
        }
    };

    let terminal = match result {
        Ok(summary) => QueryEvent::Finished { summary },
        Err(error) => QueryEvent::Failed { error },
    };
    let _ = on_event.send(terminal);
    Ok(done)
}

#[tauri::command]
async fn explain(
    state: State<'_, AppState>,
    tab_id: u64,
    sql: String,
    analyze: bool,
) -> Result<ExplainResult, PgError> {
    state.registry.explain(tab_id, &sql, analyze).await
}

#[tauri::command]
async fn row_identity(
    state: State<'_, AppState>,
    tab_id: u64,
    table_oid: u32,
) -> Result<RowIdentity, PgError> {
    state.registry.row_identity(tab_id, table_oid).await
}

#[tauri::command]
async fn plan_delete(
    state: State<'_, AppState>,
    tab_id: u64,
    request: DeleteRequest,
) -> Result<DeletePlan, PgError> {
    state.registry.plan_delete(tab_id, &request).await
}

#[tauri::command]
async fn delete_rows(
    state: State<'_, AppState>,
    tab_id: u64,
    request: DeleteRequest,
) -> Result<DeleteOutcome, PgError> {
    state.registry.delete_rows(tab_id, &request).await
}

#[tauri::command]
async fn update_cell(
    state: State<'_, AppState>,
    tab_id: u64,
    request: UpdateRequest,
) -> Result<UpdateOutcome, PgError> {
    state.registry.update_cell(tab_id, &request).await
}

#[tauri::command]
fn history_add(state: State<'_, AppState>, input: HistoryInput) -> Result<bool, PgError> {
    state.history.add(input)
}

#[tauri::command]
fn history_list(
    state: State<'_, AppState>,
    search: Option<String>,
    server: Option<String>,
    limit: Option<usize>,
) -> Vec<HistoryEntry> {
    state.history.list(
        search.as_deref(),
        server.as_deref(),
        limit.unwrap_or(200).min(1000),
    )
}

#[tauri::command]
fn history_delete(state: State<'_, AppState>, id: u64) -> Result<(), PgError> {
    state.history.delete(id)
}

#[tauri::command]
fn history_clear(state: State<'_, AppState>, server: Option<String>) -> Result<(), PgError> {
    state.history.clear(server.as_deref())
}

#[tauri::command]
fn workspace_load(state: State<'_, AppState>, server: String) -> Option<Workspace> {
    state.workspaces.load(&server)
}

#[tauri::command]
fn workspace_save(
    state: State<'_, AppState>,
    server: String,
    workspace: Workspace,
) -> Result<(), PgError> {
    state.workspaces.save(&server, workspace)
}

#[tauri::command]
async fn cancel_query(state: State<'_, AppState>, tab_id: u64) -> Result<(), PgError> {
    state.registry.cancel_query(tab_id).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "macos")]
    macos::keep_typed_text();

    let mut builder = tauri::Builder::default();
    if cfg!(target_os = "macos") {
        builder = builder.menu(macos::menu);
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .manage(export::Exports::default())
        .setup(|app| {
            let dir = app
                .path()
                .app_config_dir()
                .map_err(|e| format!("no config folder: {e}"))?;
            // Debug builds can keep passwords in memory instead of the real credential
            // store (used by the end-to-end test so it never touches the user's vault).
            let secrets: Box<dyn SecretStore> =
                if cfg!(debug_assertions) && std::env::var_os("SLON_MEMORY_SECRETS").is_some() {
                    Box::new(MemorySecrets::new())
                } else {
                    Box::new(KeyringSecrets::new(CREDENTIAL_SERVICE))
                };
            app.manage(AppState {
                registry: Registry::default(),
                profiles: ProfileStore::new(dir.join("profiles.json"), secrets),
                history: HistoryStore::new(dir.join("history.json")),
                workspaces: WorkspaceStore::new(dir.join("workspaces.json")),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_profiles,
            save_profile,
            delete_profile,
            connect,
            disconnect,
            list_databases,
            list_schemas,
            list_relations,
            table_details,
            completion_schema,
            open_tab,
            close_tab,
            run_query,
            explain,
            cancel_query,
            row_identity,
            plan_delete,
            delete_rows,
            update_cell,
            build_info,
            set_window_title,
            history_add,
            history_list,
            history_delete,
            history_clear,
            workspace_load,
            workspace_save,
            export::choose_export_path,
            export::write_export_rows,
        ])
        .run(tauri::generate_context!())
        .expect("error while running slon");
}
