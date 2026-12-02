use crate::instance_store;
use crate::models::{CreateInstanceRequest, ImportInstanceRequest, LaunchSettingsUpdate, ServerType};
use crate::runtime_stats::RuntimeStats;
use crate::server_process::{self, ConsoleLine, ProcessManager};
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use include_dir::{include_dir, Dir};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::net::UdpSocket;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::AppHandle;
use uuid::Uuid;

static DIST: Dir = include_dir!("$CARGO_MANIFEST_DIR/../dist");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RemoteSettings {
    pub(crate) enabled: bool,
    pub(crate) port: u16,
    pub(crate) password: String,
    #[serde(default)]
    pub(crate) servers_root: String,
}

impl Default for RemoteSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 8787,
            password: String::new(),
            servers_root: String::new(),
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAccessInfo {
    pub enabled: bool,
    pub port: u16,
    pub password: String,
    pub servers_root: String,
    pub running: bool,
    pub error: Option<String>,
    pub urls: Vec<String>,
}

struct RemoteInner {
    settings: RemoteSettings,
    running: bool,
    error: Option<String>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
}

pub struct RemoteAccess {
    inner: Mutex<RemoteInner>,
}

impl RemoteAccess {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(RemoteInner {
                settings: load_settings(),
                running: false,
                error: None,
                shutdown: None,
            }),
        }
    }

    pub fn info(&self) -> RemoteAccessInfo {
        let inner = self.inner.lock();
        info_from(&inner)
    }

    pub fn apply(
        &self,
        app: AppHandle,
        processes: Arc<ProcessManager>,
        mut settings: RemoteSettings,
    ) -> Result<RemoteAccessInfo, String> {
        if settings.port == 0 {
            return Err("Port must be between 1 and 65535".into());
        }
        settings.servers_root = settings.servers_root.trim().to_string();
        if settings.servers_root.is_empty() {
            return Err("Choose a root folder for servers".into());
        }
        let root = std::path::PathBuf::from(&settings.servers_root);
        std::fs::create_dir_all(&root)
            .map_err(|err| format!("Failed to create root folder: {err}"))?;
        if !root.is_dir() {
            return Err("Server root must be a folder".into());
        }
        instance_store::migrate_instances_into(&root)?;
        if settings.enabled {
            let password = settings.password.trim().to_string();
            if password.chars().count() < 4 {
                return Err("Password must be at least 4 characters".into());
            }
            settings.password = password;
        }
        save_settings(&settings)?;
        self.stop();

        if !settings.enabled {
            let mut inner = self.inner.lock();
            inner.settings = settings;
            inner.running = false;
            inner.error = None;
            return Ok(info_from(&inner));
        }

        let (bound_tx, bound_rx) = std::sync::mpsc::channel();
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
        let port = settings.port;
        let password = settings.password.clone();
        tauri::async_runtime::spawn(async move {
            let mut last_err = "bind failed".to_string();
            let mut listener = None;
            for _ in 0..8 {
                match tokio::net::TcpListener::bind(("0.0.0.0", port)).await {
                    Ok(bound) => {
                        listener = Some(bound);
                        break;
                    }
                    Err(err) => {
                        last_err = err.to_string();
                        tokio::time::sleep(Duration::from_millis(120)).await;
                    }
                }
            }
            let Some(listener) = listener else {
                let _ = bound_tx.send(Err(last_err));
                return;
            };
            let _ = bound_tx.send(Ok(()));
            let state = WebState {
                processes,
                app,
                password,
                sessions: Arc::new(Mutex::new(HashSet::new())),
                attempts: Arc::new(Mutex::new(HashMap::new())),
            };
            let router = Router::new()
                .route("/api/login", post(login))
                .route("/api/logout", post(logout))
                .route("/api/session", get(session))
                .route("/api/instances", get(instances).post(create_instance))
                .route("/api/instances/probe", post(probe_instance))
                .route("/api/instances/import", post(import_instance))
                .route("/api/instances/{id}/delete", post(delete_instance))
                .route("/api/instances/{id}/memory", post(update_memory))
                .route("/api/instances/{id}/launch", post(update_launch))
                .route("/api/instances/{id}/install", post(install_instance))
                .route("/api/instances/{id}/install-progress", get(install_progress))
                .route("/api/instances/{id}/start", post(start_instance))
                .route("/api/instances/{id}/stop", post(stop_instance))
                .route("/api/instances/{id}/command", post(command))
                .route("/api/instances/{id}/stats", get(stats))
                .route("/api/instances/{id}/logs", get(logs))
                .route("/api/instances/{id}/properties", get(read_props).post(write_props))
                .route("/api/instances/{id}/addons", get(list_instance_addons).post(upload_addons))
                .route("/api/instances/{id}/addons/{file_name}/delete", post(delete_addon))
                .route("/api/instances/{id}/addons/{file_name}/enabled", post(set_enabled))
                .route("/api/instances/{id}/addons-folder", get(addon_folder))
                .route("/api/instances/{id}/files", get(list_files))
                .route("/api/instances/{id}/files/content", get(read_file).post(write_file))
                .route("/api/instances/{id}/files/mkdir", post(mkdir_file))
                .route("/api/instances/{id}/files/create", post(create_file))
                .route("/api/instances/{id}/files/delete", post(delete_file))
                .route("/api/instances/{id}/files/rename", post(rename_file))
                .route("/api/instances/{id}/files/upload", post(upload_files))
                .route("/api/jvm-presets", get(jvm_presets))
                .route("/api/versions", get(versions))
                .route("/api/java", get(java_info))
                .route("/api/running", get(running))
                .route("/api/servers-root", get(servers_root))
                .fallback(spa)
                // Default Axum limit is 2 MB; mods / world files need much more.
                .layer(DefaultBodyLimit::max(512 * 1024 * 1024))
                .with_state(state);
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.await;
                })
                .await;
        });

        let bind_result = bound_rx
            .recv_timeout(Duration::from_secs(4))
            .map_err(|_| "Timed out while starting the web server".to_string())?;
        let mut inner = self.inner.lock();
        inner.settings = settings;
        match bind_result {
            Ok(()) => {
                inner.running = true;
                inner.error = None;
                inner.shutdown = Some(shutdown_tx);
            }
            Err(err) => {
                inner.running = false;
                inner.error = Some(err);
                inner.shutdown = None;
            }
        }
        Ok(info_from(&inner))
    }

    pub fn start_saved(&self, app: AppHandle, processes: Arc<ProcessManager>) {
        let settings = {
            let inner = self.inner.lock();
            inner.settings.clone()
        };
        if settings.enabled {
            let _ = self.apply(app, processes, settings);
        }
    }

    fn stop(&self) {
        let mut inner = self.inner.lock();
        if let Some(tx) = inner.shutdown.take() {
            let _ = tx.send(());
        }
        inner.running = false;
    }
}

fn info_from(inner: &RemoteInner) -> RemoteAccessInfo {
    let urls = if inner.running {
        listen_urls(inner.settings.port)
    } else {
        Vec::new()
    };
    RemoteAccessInfo {
        enabled: inner.settings.enabled,
        port: inner.settings.port,
        password: inner.settings.password.clone(),
        servers_root: inner.settings.servers_root.clone(),
        running: inner.running,
        error: inner.error.clone(),
        urls,
    }
}

fn settings_path() -> Result<std::path::PathBuf, String> {
    Ok(instance_store::data_dir()?.join("remote.json"))
}

fn load_settings() -> RemoteSettings {
    let Ok(path) = settings_path() else {
        return RemoteSettings::default();
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return RemoteSettings::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_settings(settings: &RemoteSettings) -> Result<(), String> {
    let path = settings_path()?;
    let raw = serde_json::to_string_pretty(settings)
        .map_err(|err| format!("Failed to serialize remote settings: {err}"))?;
    std::fs::write(path, raw).map_err(|err| format!("Failed to write remote settings: {err}"))
}

fn listen_urls(port: u16) -> Vec<String> {
    let mut urls = vec![format!("http://127.0.0.1:{port}")];
    if let Some(ip) = primary_lan_ip() {
        let url = format!("http://{ip}:{port}");
        if !urls.contains(&url) {
            urls.push(url);
        }
    }
    urls
}

fn primary_lan_ip() -> Option<std::net::IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let addr = socket.local_addr().ok()?;
    let ip = addr.ip();
    if ip.is_loopback() {
        None
    } else {
        Some(ip)
    }
}

#[derive(Clone)]
struct WebState {
    processes: Arc<ProcessManager>,
    app: AppHandle,
    password: String,
    sessions: Arc<Mutex<HashSet<String>>>,
    attempts: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
}

#[derive(Deserialize)]
struct LoginBody {
    password: String,
}

#[derive(Deserialize)]
struct CommandBody {
    command: String,
}

#[derive(Deserialize)]
struct LogQuery {
    after: Option<u64>,
}

#[derive(Deserialize)]
struct FilesPathQuery {
    path: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FilePathBody {
    path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileWriteBody {
    path: String,
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileCreateBody {
    path: String,
    #[serde(default)]
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileRenameBody {
    from: String,
    to: String,
}

async fn spa(uri: Uri) -> impl IntoResponse {
    let requested = uri.path().trim_start_matches('/');
    let path = if requested.is_empty() {
        "index.html"
    } else {
        requested
    };
    if path.contains("..") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if let Some(file) = DIST.get_file(path) {
        return (
            [(header::CONTENT_TYPE, content_type(path))],
            file.contents().to_vec(),
        )
            .into_response();
    }
    if !path.starts_with("api/") {
        if let Some(file) = DIST.get_file("index.html") {
            return (
                [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
                file.contents().to_vec(),
            )
                .into_response();
        }
    }
    (StatusCode::NOT_FOUND, "Not found").into_response()
}

fn content_type(path: &str) -> &'static str {
    if path.ends_with(".js") {
        "text/javascript; charset=utf-8"
    } else if path.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if path.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".ico") {
        "image/x-icon"
    } else if path.ends_with(".woff2") {
        "font/woff2"
    } else {
        "application/octet-stream"
    }
}

fn api_error(status: StatusCode, message: String) -> axum::response::Response {
    (status, Json(json!({"error": message}))).into_response()
}

async fn login(
    State(state): State<WebState>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> impl IntoResponse {
    let ip = client_ip(&headers);
    if login_blocked(&state, &ip) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({"error": "Too many attempts. Wait a moment."})),
        )
            .into_response();
    }
    if !constant_eq(&body.password, &state.password) {
        note_failure(&state, &ip);
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "Wrong password"})),
        )
            .into_response();
    }
    clear_failures(&state, &ip);
    let token = Uuid::new_v4().simple().to_string();
    state.sessions.lock().insert(token.clone());
    let cookie = format!(
        "mc_session={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age=604800"
    );
    (
        StatusCode::OK,
        [(header::SET_COOKIE, cookie)],
        Json(json!({"ok": true})),
    )
        .into_response()
}

async fn logout(State(state): State<WebState>, headers: HeaderMap) -> impl IntoResponse {
    if let Some(token) = session_token(&headers) {
        state.sessions.lock().remove(&token);
    }
    let cookie = "mc_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0";
    (
        StatusCode::OK,
        [(header::SET_COOKIE, cookie)],
        Json(json!({"ok": true})),
    )
}

async fn session(State(state): State<WebState>, headers: HeaderMap) -> impl IntoResponse {
    if authorized(&state, &headers) {
        (StatusCode::OK, Json(json!({"ok": true}))).into_response()
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "Login required"})),
        )
            .into_response()
    }
}

async fn instances(State(state): State<WebState>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::load_instances() {
        Ok(list) => Json(list).into_response(),
        Err(err) => api_error(StatusCode::INTERNAL_SERVER_ERROR, err),
    }
}

async fn start_instance(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match crate::launch_saved_instance(state.app.clone(), state.processes.clone(), &id) {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({"error": err}))).into_response(),
    }
}

async fn stop_instance(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match server_process::stop_server(state.processes.clone(), id) {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({"error": err}))).into_response(),
    }
}

async fn command(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<CommandBody>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let command = body.command.trim();
    if command.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "Command is empty"}))).into_response();
    }
    match server_process::send_command(state.processes.clone(), id, command.to_string()) {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({"error": err}))).into_response(),
    }
}

async fn stats(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    if state.processes.is_running(&id) {
        if let Ok(instance) = instance_store::get_instance(&id) {
            let _ = server_process::request_metrics_refresh(
                state.processes.clone(),
                id.clone(),
                instance.server_type,
            );
        }
    }
    let stats: RuntimeStats = state.processes.runtime_stats(&id);
    Json(stats).into_response()
}

async fn logs(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<LogQuery>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let lines: Vec<ConsoleLine> = state.processes.logs_since(&id, query.after.unwrap_or(0));
    Json(json!({"lines": lines})).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TypeQuery {
    server_type: ServerType,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PathBody {
    path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteBody {
    remove_files: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MemoryBody {
    memory_mb: u32,
}

#[derive(Deserialize)]
struct EnabledBody {
    enabled: bool,
}

async fn create_instance(
    State(state): State<WebState>,
    headers: HeaderMap,
    Json(req): Json<CreateInstanceRequest>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::create_instance(req) {
        Ok(instance) => Json(instance).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn probe_instance(
    State(state): State<WebState>,
    headers: HeaderMap,
    Json(body): Json<PathBody>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::probe_existing_server(&body.path) {
        Ok(probe) => Json(probe).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn import_instance(
    State(state): State<WebState>,
    headers: HeaderMap,
    Json(req): Json<ImportInstanceRequest>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::import_instance(req) {
        Ok(instance) => Json(instance).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn delete_instance(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<DeleteBody>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    if state.processes.is_running(&id) {
        let _ = server_process::stop_server(state.processes.clone(), id.clone());
    }
    match instance_store::delete_instance(&id, body.remove_files.unwrap_or(false)) {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn update_memory(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<MemoryBody>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    if body.memory_mb < 512 {
        return api_error(StatusCode::BAD_REQUEST, "Memory must be at least 512 MB".into());
    }
    match instance_store::get_instance(&id).and_then(|mut instance| {
        instance.memory_mb = body.memory_mb;
        instance_store::update_instance(instance)
    }) {
        Ok(instance) => Json(instance).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn update_launch(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(settings): Json<LaunchSettingsUpdate>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    if settings.memory_mb < 512 {
        return api_error(StatusCode::BAD_REQUEST, "Memory must be at least 512 MB".into());
    }
    match instance_store::get_instance(&id).and_then(|mut instance| {
        instance.memory_mb = settings.memory_mb;
        instance.equal_memory = settings.equal_memory;
        instance.jvm_extra = settings.jvm_extra;
        instance.program_args = settings.program_args;
        instance_store::update_instance(instance)
    }) {
        Ok(instance) => Json(instance).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn install_instance(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match crate::install_saved_instance(state.app.clone(), &id).await {
        Ok(instance) => Json(instance).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn install_progress(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    Json(crate::progress::get(&id)).into_response()
}

async fn read_props(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::get_instance(&id).and_then(|instance| crate::properties::read_properties(&instance.path))
    {
        Ok(props) => Json(props).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn write_props(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(props): Json<std::collections::BTreeMap<String, String>>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::get_instance(&id)
        .and_then(|instance| crate::properties::write_properties(&instance.path, props))
    {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn list_instance_addons(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::get_instance(&id)
        .and_then(|instance| crate::addons::list_addons(&instance.path, &instance.server_type))
    {
        Ok(items) => Json(items).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn upload_addons(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    mut multipart: Multipart,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let mut files = Vec::new();
    loop {
        match multipart.next_field().await {
            Ok(Some(field)) => {
                let name = field.file_name().unwrap_or("mod.jar").to_string();
                match field.bytes().await {
                    Ok(bytes) => files.push((name, bytes.to_vec())),
                    Err(err) => return api_error(StatusCode::BAD_REQUEST, err.to_string()),
                }
            }
            Ok(None) => break,
            Err(err) => return api_error(StatusCode::BAD_REQUEST, err.to_string()),
        }
    }
    match instance_store::get_instance(&id).and_then(|instance| {
        crate::addons::add_addon_bytes(&instance.path, &instance.server_type, files)
    }) {
        Ok(items) => Json(items).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn delete_addon(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path((id, file_name)): Path<(String, String)>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::get_instance(&id).and_then(|instance| {
        crate::addons::remove_addon(&instance.path, &instance.server_type, &file_name)
    }) {
        Ok(items) => Json(items).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn set_enabled(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path((id, file_name)): Path<(String, String)>,
    Json(body): Json<EnabledBody>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::get_instance(&id).and_then(|instance| {
        crate::addons::set_addon_enabled(
            &instance.path,
            &instance.server_type,
            &file_name,
            body.enabled,
        )
    }) {
        Ok(items) => Json(items).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn addon_folder(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::get_instance(&id).and_then(|instance| {
        crate::addons::open_addons_folder(&instance.path, &instance.server_type)
    }) {
        Ok(folder) => Json(json!({"path": folder})).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn list_files(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<FilesPathQuery>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let relative = query.path.unwrap_or_default();
    match instance_store::get_instance(&id)
        .and_then(|instance| crate::files::list_files(&instance.path, &relative))
    {
        Ok(list) => Json(list).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn read_file(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<FilesPathQuery>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let relative = query.path.unwrap_or_default();
    match instance_store::get_instance(&id)
        .and_then(|instance| crate::files::read_file(&instance.path, &relative))
    {
        Ok(file) => Json(file).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn write_file(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<FileWriteBody>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::get_instance(&id)
        .and_then(|instance| crate::files::write_file(&instance.path, &body.path, &body.content))
    {
        Ok(file) => Json(file).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn mkdir_file(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<FilePathBody>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::get_instance(&id)
        .and_then(|instance| crate::files::create_directory(&instance.path, &body.path))
    {
        Ok(list) => Json(list).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn create_file(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<FileCreateBody>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::get_instance(&id).and_then(|instance| {
        crate::files::create_file(&instance.path, &body.path, &body.content)
    }) {
        Ok(list) => Json(list).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn delete_file(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<FilePathBody>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::get_instance(&id)
        .and_then(|instance| crate::files::delete_path(&instance.path, &body.path))
    {
        Ok(list) => Json(list).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn rename_file(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<FileRenameBody>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::get_instance(&id)
        .and_then(|instance| crate::files::rename_path(&instance.path, &body.from, &body.to))
    {
        Ok(list) => Json(list).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn upload_files(
    State(state): State<WebState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<FilesPathQuery>,
    mut multipart: Multipart,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let relative = query.path.unwrap_or_default();
    let mut files = Vec::new();
    loop {
        match multipart.next_field().await {
            Ok(Some(field)) => {
                let name = field.file_name().unwrap_or("upload.bin").to_string();
                match field.bytes().await {
                    Ok(bytes) => files.push((name, bytes.to_vec())),
                    Err(err) => return api_error(StatusCode::BAD_REQUEST, err.to_string()),
                }
            }
            Ok(None) => break,
            Err(err) => return api_error(StatusCode::BAD_REQUEST, err.to_string()),
        }
    }
    match instance_store::get_instance(&id)
        .and_then(|instance| crate::files::upload_files(&instance.path, &relative, files))
    {
        Ok(list) => Json(list).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn jvm_presets(
    State(state): State<WebState>,
    headers: HeaderMap,
    Query(query): Query<TypeQuery>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    Json(crate::jvm_presets::presets_for(&query.server_type)).into_response()
}

async fn versions(
    State(state): State<WebState>,
    headers: HeaderMap,
    Query(query): Query<TypeQuery>,
) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match crate::download::fetch_versions(query.server_type).await {
        Ok(list) => Json(list).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

async fn java_info(State(state): State<WebState>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    Json(crate::java::detect_java()).into_response()
}

async fn running(State(state): State<WebState>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let ids: Vec<String> = state.processes.processes.lock().keys().cloned().collect();
    Json(ids).into_response()
}

async fn servers_root(State(state): State<WebState>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    match instance_store::servers_root() {
        Ok(root) => Json(json!(root.to_string_lossy().to_string())).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err),
    }
}

fn require_auth(state: &WebState, headers: &HeaderMap) -> Result<(), axum::response::Response> {
    if authorized(state, headers) {
        Ok(())
    } else {
        Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "Login required"})),
        )
            .into_response())
    }
}

fn authorized(state: &WebState, headers: &HeaderMap) -> bool {
    session_token(headers)
        .map(|token| state.sessions.lock().contains(&token))
        .unwrap_or(false)
}

fn session_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let part = part.trim();
        if let Some(value) = part.strip_prefix("mc_session=") {
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn client_ip(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "local".into())
}

fn login_blocked(state: &WebState, ip: &str) -> bool {
    let attempts = state.attempts.lock();
    if let Some((count, at)) = attempts.get(ip) {
        *count >= 8 && at.elapsed() < Duration::from_secs(30)
    } else {
        false
    }
}

fn note_failure(state: &WebState, ip: &str) {
    let mut attempts = state.attempts.lock();
    let entry = attempts.entry(ip.to_string()).or_insert((0, Instant::now()));
    if entry.1.elapsed() > Duration::from_secs(30) {
        *entry = (1, Instant::now());
    } else {
        entry.0 += 1;
        entry.1 = Instant::now();
    }
}

fn clear_failures(state: &WebState, ip: &str) {
    state.attempts.lock().remove(ip);
}

fn constant_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}
