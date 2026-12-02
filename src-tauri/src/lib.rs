mod addons;
mod download;
mod files;
mod instance_store;
mod java;
mod jvm_presets;
mod models;
mod progress;
mod properties;
mod remote;
mod runtime_stats;
mod server_process;

use models::{
    AddonInfo, CreateInstanceRequest, ExistingServerProbe, ImportInstanceRequest, Instance,
    JavaInfo, JvmPreset, LaunchSettingsUpdate, ServerStatus, ServerType, VersionInfo,
};
use runtime_stats::RuntimeStats;
use server_process::ProcessManager;
use std::collections::BTreeMap;
use std::sync::Arc;
use tauri::State;

struct AppState {
    processes: Arc<ProcessManager>,
    remote: Arc<remote::RemoteAccess>,
}

#[tauri::command]
fn list_instances() -> Result<Vec<Instance>, String> {
    instance_store::load_instances()
}

#[tauri::command]
fn create_instance(req: CreateInstanceRequest) -> Result<Instance, String> {
    instance_store::create_instance(req)
}

#[tauri::command]
fn probe_existing_server(path: String) -> Result<ExistingServerProbe, String> {
    instance_store::probe_existing_server(&path)
}

#[tauri::command]
fn import_instance(req: ImportInstanceRequest) -> Result<Instance, String> {
    instance_store::import_instance(req)
}

#[tauri::command]
fn delete_instance(id: String, remove_files: Option<bool>) -> Result<(), String> {
    // Default: only remove from the manager list; keep files on disk.
    instance_store::delete_instance(&id, remove_files.unwrap_or(false))
}

#[tauri::command]
fn update_instance_memory(id: String, memory_mb: u32) -> Result<Instance, String> {
    if memory_mb < 512 {
        return Err("Memory must be at least 512 MB".into());
    }
    let mut instance = instance_store::get_instance(&id)?;
    instance.memory_mb = memory_mb;
    instance_store::update_instance(instance)
}

#[tauri::command]
fn update_launch_settings(id: String, settings: LaunchSettingsUpdate) -> Result<Instance, String> {
    if settings.memory_mb < 512 {
        return Err("Memory must be at least 512 MB".into());
    }
    let mut instance = instance_store::get_instance(&id)?;
    instance.memory_mb = settings.memory_mb;
    instance.equal_memory = settings.equal_memory;
    instance.jvm_extra = settings.jvm_extra;
    instance.program_args = settings.program_args;
    instance_store::update_instance(instance)
}

#[tauri::command]
fn list_jvm_presets(server_type: ServerType) -> Result<Vec<JvmPreset>, String> {
    Ok(jvm_presets::presets_for(&server_type))
}

#[tauri::command]
async fn fetch_versions(server_type: ServerType) -> Result<Vec<VersionInfo>, String> {
    download::fetch_versions(server_type).await
}

pub(crate) async fn install_saved_instance(app: tauri::AppHandle, id: &str) -> Result<Instance, String> {
    let instance = instance_store::get_instance(id)?;
    let jar_file = download::install_server(
        app,
        instance.id.clone(),
        instance.server_type.clone(),
        instance.version.clone(),
        instance.path.clone(),
        instance.eula_accepted,
    )
    .await?;

    let mut updated = instance;
    updated.installed = true;
    updated.jar_file = jar_file;
    instance_store::update_instance(updated)
}

#[tauri::command]
async fn install_server(app: tauri::AppHandle, id: String) -> Result<Instance, String> {
    install_saved_instance(app, &id).await
}

#[tauri::command]
fn detect_java() -> JavaInfo {
    java::detect_java()
}

pub(crate) fn launch_saved_instance(
    app: tauri::AppHandle,
    processes: Arc<ProcessManager>,
    id: &str,
) -> Result<(), String> {
    let mut instance = instance_store::get_instance(id)?;
    if !instance.installed {
        return Err("Server is not installed yet".into());
    }

    // Repair mistagged NeoForge/Forge instances that were saved with bootstrap server.jar.
    let dir = std::path::Path::new(&instance.path);
    if let Some(launch) = server_process::resolve_launch_file(dir) {
        if instance.jar_file != launch {
            instance.jar_file = launch;
            instance = instance_store::update_instance(instance)?;
        }
    }

    server_process::start_server(
        app,
        processes,
        instance.id,
        instance.path,
        instance.jar_file,
        instance.memory_mb,
        instance.equal_memory,
        instance.jvm_extra,
        instance.program_args,
    )
}

#[tauri::command]
fn start_server(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    launch_saved_instance(app, state.processes.clone(), &id)
}

#[tauri::command]
fn stop_server(state: State<'_, AppState>, id: String) -> Result<(), String> {
    server_process::stop_server(state.processes.clone(), id)
}

#[tauri::command]
fn server_status(state: State<'_, AppState>, id: String) -> Result<ServerStatus, String> {
    Ok(ServerStatus {
        running: state.processes.is_running(&id),
        instance_id: id,
    })
}

#[tauri::command]
fn running_servers(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let map = state.processes.processes.lock();
    Ok(map.keys().cloned().collect())
}

#[tauri::command]
fn send_console_command(
    state: State<'_, AppState>,
    id: String,
    command: String,
) -> Result<(), String> {
    let cmd = command.trim();
    if cmd.is_empty() {
        return Err("Command is empty".into());
    }
    server_process::send_command(state.processes.clone(), id, cmd.to_string())
}

#[tauri::command]
fn get_runtime_stats(state: State<'_, AppState>, id: String) -> Result<RuntimeStats, String> {
    Ok(state.processes.runtime_stats(&id))
}

#[tauri::command]
fn refresh_runtime_stats(state: State<'_, AppState>, id: String) -> Result<RuntimeStats, String> {
    let instance = instance_store::get_instance(&id)?;
    if state.processes.is_running(&id) {
        let _ = server_process::request_metrics_refresh(
            state.processes.clone(),
            id.clone(),
            instance.server_type,
        );
    }
    Ok(state.processes.runtime_stats(&id))
}

#[tauri::command]
fn read_properties(id: String) -> Result<BTreeMap<String, String>, String> {
    let instance = instance_store::get_instance(&id)?;
    properties::read_properties(&instance.path)
}

#[tauri::command]
fn write_properties(id: String, props: BTreeMap<String, String>) -> Result<(), String> {
    let instance = instance_store::get_instance(&id)?;
    properties::write_properties(&instance.path, props)
}

#[tauri::command]
fn default_servers_root() -> Result<String, String> {
    Ok(instance_store::servers_root()?.to_string_lossy().to_string())
}

#[tauri::command]
fn list_addons(id: String) -> Result<Vec<AddonInfo>, String> {
    let instance = instance_store::get_instance(&id)?;
    addons::list_addons(&instance.path, &instance.server_type)
}

#[tauri::command]
fn add_addons(id: String, source_paths: Vec<String>) -> Result<Vec<AddonInfo>, String> {
    let instance = instance_store::get_instance(&id)?;
    addons::add_addons(&instance.path, &instance.server_type, source_paths)
}

#[tauri::command]
fn remove_addon(id: String, file_name: String) -> Result<Vec<AddonInfo>, String> {
    let instance = instance_store::get_instance(&id)?;
    addons::remove_addon(&instance.path, &instance.server_type, &file_name)
}

#[tauri::command]
fn set_addon_enabled(
    id: String,
    file_name: String,
    enabled: bool,
) -> Result<Vec<AddonInfo>, String> {
    let instance = instance_store::get_instance(&id)?;
    addons::set_addon_enabled(&instance.path, &instance.server_type, &file_name, enabled)
}

#[tauri::command]
fn addons_folder(id: String) -> Result<String, String> {
    let instance = instance_store::get_instance(&id)?;
    addons::open_addons_folder(&instance.path, &instance.server_type)
}

#[tauri::command]
fn get_remote_access(state: State<'_, AppState>) -> Result<remote::RemoteAccessInfo, String> {
    Ok(state.remote.info())
}

#[tauri::command]
fn set_remote_access(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
    port: u16,
    password: String,
    servers_root: String,
) -> Result<remote::RemoteAccessInfo, String> {
    state.remote.apply(
        app,
        state.processes.clone(),
        remote::RemoteSettings {
            enabled,
            port,
            password,
            servers_root,
        },
    )
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let processes = Arc::new(ProcessManager::new());
    let remote_access = Arc::new(remote::RemoteAccess::new());

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            processes: processes.clone(),
            remote: remote_access.clone(),
        })
        .setup(move |app| {
            remote_access.start_saved(app.handle().clone(), processes.clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_instances,
            create_instance,
            probe_existing_server,
            import_instance,
            delete_instance,
            update_instance_memory,
            update_launch_settings,
            list_jvm_presets,
            fetch_versions,
            install_server,
            detect_java,
            start_server,
            stop_server,
            server_status,
            running_servers,
            send_console_command,
            get_runtime_stats,
            refresh_runtime_stats,
            read_properties,
            write_properties,
            default_servers_root,
            list_addons,
            add_addons,
            remove_addon,
            set_addon_enabled,
            addons_folder,
            get_remote_access,
            set_remote_access
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
