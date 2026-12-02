use crate::java::detect_java;
use crate::models::{ServerExitEvent, ServerLogEvent, ServerType};
use crate::runtime_stats::{process_memory_mb, RuntimeStats, StatsTracker};
use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct ManagedProcess {
    pub child: Child,
    pub memory_limit_mb: u32,
    pub stats: StatsTracker,
    metrics: MetricsProbe,
    quiet_until: Option<Instant>,
    last_metrics: Option<Instant>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleLine {
    pub id: u64,
    pub stream: String,
    pub line: String,
}

struct InstanceLogs {
    next: u64,
    lines: VecDeque<ConsoleLine>,
}

impl InstanceLogs {
    fn new() -> Self {
        Self {
            next: 1,
            lines: VecDeque::new(),
        }
    }
}

#[derive(Debug, Default)]
struct MetricsProbe {
    initialized: bool,
    candidates: Vec<String>,
    index: usize,
    /// Locked command that returned TPS. Empty string means a passive log sample.
    active: Option<String>,
    exhausted: bool,
    awaiting: bool,
    sent_at: Option<Instant>,
}

impl MetricsProbe {
    fn ensure(&mut self, server_type: &ServerType) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        self.candidates = tps_candidates(server_type);
        if self.candidates.is_empty() {
            self.exhausted = true;
        }
    }

    fn expire(&mut self) {
        if self.awaiting && self.sent_at.is_some_and(|t| t.elapsed() > Duration::from_secs(4)) {
            self.fail_current();
        }
    }

    fn command_to_send(&mut self) -> Option<String> {
        self.expire();
        if let Some(cmd) = &self.active {
            if cmd.is_empty() {
                return None;
            }
            return Some(cmd.clone());
        }
        if self.exhausted || self.awaiting {
            return None;
        }
        self.candidates.get(self.index).cloned()
    }

    fn mark_sent(&mut self) {
        if self.active.is_some() {
            return;
        }
        self.awaiting = true;
        self.sent_at = Some(Instant::now());
    }

    fn note_success(&mut self) {
        if self.active.is_none() {
            if self.awaiting {
                if let Some(cmd) = self.candidates.get(self.index) {
                    self.active = Some(cmd.clone());
                }
            } else {
                self.active = Some(String::new());
            }
        }
        self.awaiting = false;
        self.sent_at = None;
    }

    fn note_failure(&mut self) {
        if self.awaiting {
            self.fail_current();
        }
    }

    fn fail_current(&mut self) {
        self.awaiting = false;
        self.sent_at = None;
        if self.active.is_some() {
            return;
        }
        self.index += 1;
        if self.index >= self.candidates.len() {
            self.exhausted = true;
        }
    }
}

fn tps_candidates(server_type: &ServerType) -> Vec<String> {
    match server_type {
        ServerType::Paper => vec!["tps".into()],
        ServerType::NeoForge => vec!["neoforge tps".into(), "forge tps".into(), "spark tps".into()],
        ServerType::Forge => vec!["forge tps".into(), "neoforge tps".into(), "spark tps".into()],
        ServerType::Fabric | ServerType::Quilt => vec!["spark tps".into(), "tps".into()],
        ServerType::Vanilla => Vec::new(),
    }
}

fn is_command_error(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    l.contains("unknown or incomplete command")
        || l.contains("unknown command")
        || (l.contains("incorrect argument") && l.contains("command"))
}

fn is_metrics_noise(line: &str) -> bool {
    if is_command_error(line) {
        return true;
    }
    let l = line.to_ascii_lowercase();
    l.contains("<--[here]")
        || (l.contains("there are ") && l.contains("players online"))
        || l.contains("tps from last")
        || l.contains("mean tick time")
        || l.contains("mean tps")
        || l.contains("mspt")
}

pub struct ProcessManager {
    pub processes: Mutex<HashMap<String, ManagedProcess>>,
    logs: Mutex<HashMap<String, InstanceLogs>>,
}

impl ProcessManager {
    pub fn new() -> Self {
        Self {
            processes: Mutex::new(HashMap::new()),
            logs: Mutex::new(HashMap::new()),
        }
    }

    pub fn push_log(&self, id: &str, stream: &str, line: &str) {
        let mut logs = self.logs.lock();
        let buf = logs.entry(id.to_string()).or_insert_with(InstanceLogs::new);
        let id_num = buf.next;
        buf.next = buf.next.saturating_add(1);
        buf.lines.push_back(ConsoleLine {
            id: id_num,
            stream: stream.to_string(),
            line: line.to_string(),
        });
        while buf.lines.len() > 800 {
            buf.lines.pop_front();
        }
    }

    pub fn logs_since(&self, id: &str, after: u64) -> Vec<ConsoleLine> {
        let logs = self.logs.lock();
        logs.get(id)
            .map(|buf| {
                buf.lines
                    .iter()
                    .filter(|line| line.id > after)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn is_running(&self, id: &str) -> bool {
        let mut map = self.processes.lock();
        if let Some(proc) = map.get_mut(id) {
            match proc.child.try_wait() {
                Ok(Some(_)) => {
                    map.remove(id);
                    false
                }
                Ok(None) => true,
                Err(_) => {
                    map.remove(id);
                    false
                }
            }
        } else {
            false
        }
    }

    /// Returns false when the line is an internal metrics reply and should stay out of the console.
    pub fn ingest_log(&self, id: &str, line: &str) -> bool {
        let mut map = self.processes.lock();
        let Some(proc) = map.get_mut(id) else {
            return true;
        };
        let got_tick = proc.stats.ingest(line);
        if got_tick {
            proc.metrics.note_success();
        } else if is_command_error(line) {
            proc.metrics.note_failure();
        }
        let quiet = proc.quiet_until.is_some_and(|t| Instant::now() < t);
        !(quiet && is_metrics_noise(line))
    }

    pub fn runtime_stats(&self, id: &str) -> RuntimeStats {
        let mut map = self.processes.lock();
        let Some(proc) = map.get_mut(id) else {
            return RuntimeStats {
                running: false,
                ..RuntimeStats::default()
            };
        };
        match proc.child.try_wait() {
            Ok(Some(_)) | Err(_) => {
                map.remove(id);
                return RuntimeStats {
                    running: false,
                    ..RuntimeStats::default()
                };
            }
            Ok(None) => {}
        }
        let pid = proc.child.id();
        let limit = proc.memory_limit_mb;
        let used = process_memory_mb(pid);
        let unsupported = proc.metrics.exhausted && proc.stats.tps_1m.is_none();
        proc.stats.snapshot(true, used, limit, unsupported)
    }
}

/// Resolve the best launch file for an existing server folder.
/// Prefers Forge/NeoForge args scripts over a tiny bootstrap `server.jar`.
pub fn resolve_launch_file(dir: &Path) -> Option<String> {
    if find_loader_args_file(dir).is_some() {
        #[cfg(windows)]
        {
            if dir.join("run.bat").is_file() {
                return Some("run.bat".into());
            }
            return Some("run.bat".into());
        }
        #[cfg(not(windows))]
        {
            if dir.join("run.sh").is_file() {
                return Some("run.sh".into());
            }
            return Some("run.sh".into());
        }
    }

    #[cfg(windows)]
    {
        if dir.join("run.bat").is_file() {
            return Some("run.bat".into());
        }
    }
    #[cfg(not(windows))]
    {
        if dir.join("run.sh").is_file() {
            return Some("run.sh".into());
        }
    }

    if dir.join("server.jar").is_file() {
        return Some("server.jar".into());
    }
    None
}

pub fn find_loader_args_file(dir: &Path) -> Option<PathBuf> {
    let roots = [
        dir.join("libraries").join("net").join("neoforged"),
        dir.join("libraries").join("net").join("minecraftforge"),
    ];

    #[cfg(windows)]
    {
        for root in &roots {
            if let Some(found) = find_named_file(root, "win_args.txt", 6) {
                return Some(found);
            }
        }
        // Folder copied from macOS/Linux: adapt unix args for Windows classpath.
        for root in &roots {
            if let Some(unix) = find_named_file(root, "unix_args.txt", 6) {
                return adapt_loader_args_for_host(dir, &unix, "win").ok();
            }
        }
    }

    #[cfg(not(windows))]
    {
        for root in &roots {
            if let Some(found) = find_named_file(root, "unix_args.txt", 6) {
                return Some(found);
            }
        }
        // Folder copied from Windows: adapt win args for Unix classpath.
        for root in &roots {
            if let Some(win) = find_named_file(root, "win_args.txt", 6) {
                return adapt_loader_args_for_host(dir, &win, "unix").ok();
            }
        }
    }

    None
}

/// Convert Forge/NeoForge arg files when a server folder is moved across OS.
/// Windows uses `;` on the classpath; Unix uses `:`.
fn adapt_loader_args_for_host(
    instance_dir: &Path,
    source: &Path,
    host: &str,
) -> Result<PathBuf, String> {
    let raw = fs::read_to_string(source).map_err(|e| format!("Failed to read {}: {e}", source.display()))?;
    let converted = match host {
        "unix" => convert_win_args_to_unix(&raw),
        "win" => convert_unix_args_to_win(&raw),
        _ => raw,
    };
    let out = instance_dir.join(format!(".mcsm_{host}_args.txt"));
    fs::write(&out, converted).map_err(|e| format!("Failed to write adapted args: {e}"))?;
    Ok(out)
}

fn convert_win_args_to_unix(raw: &str) -> String {
    convert_classpath_separators(raw, ';', ':').replace('\\', "/")
}

fn convert_unix_args_to_win(raw: &str) -> String {
    convert_classpath_separators(raw, ':', ';')
}

fn convert_classpath_separators(raw: &str, from: char, to: char) -> String {
    let mut out = Vec::new();
    let mut convert_next = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if convert_next {
            out.push(trimmed.replace(from, &to.to_string()));
            convert_next = false;
            continue;
        }
        if trimmed == "-cp" || trimmed == "-classpath" {
            convert_next = true;
            out.push(trimmed.to_string());
            continue;
        }
        if let Some(rest) = strip_classpath_prefix(trimmed) {
            if rest.is_empty() {
                convert_next = true;
                out.push(trimmed.to_string());
            } else {
                out.push(format!(
                    "{}{}",
                    &trimmed[..trimmed.len() - rest.len()],
                    rest.replace(from, &to.to_string())
                ));
            }
            continue;
        }
        out.push(line.to_string());
    }
    let mut joined = out.join("\n");
    if raw.ends_with('\n') && !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

fn strip_classpath_prefix(trimmed: &str) -> Option<&str> {
    for prefix in ["-classpath", "-cp"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            if rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with('=') {
                return Some(rest.trim_start_matches('=').trim());
            }
        }
    }
    None
}

fn find_named_file(root: &Path, file_name: &str, max_depth: usize) -> Option<PathBuf> {
    if max_depth == 0 || !root.is_dir() {
        return None;
    }
    let direct = root.join(file_name);
    if direct.is_file() {
        return Some(direct);
    }
    let Ok(entries) = fs::read_dir(root) else {
        return None;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_named_file(&path, file_name, max_depth - 1) {
                return Some(found);
            }
        } else if path.file_name().and_then(|n| n.to_str()) == Some(file_name) {
            return Some(path);
        }
    }
    None
}

pub fn parse_arg_tokens(raw: &str) -> Vec<String> {
    raw.lines()
        .flat_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                Vec::new()
            } else {
                trimmed
                    .split_whitespace()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
            }
        })
        .filter(|t| !t.starts_with("-Xms") && !t.starts_with("-Xmx"))
        .collect()
}

fn memory_flags(memory_mb: u32, equal_memory: bool) -> (String, String) {
    let max = memory_mb.max(512);
    let min = if equal_memory { max } else { (max / 2).max(512) };
    (format!("-Xms{min}M"), format!("-Xmx{max}M"))
}

fn write_jvm_args_file(
    dir: &Path,
    memory_mb: u32,
    equal_memory: bool,
    jvm_extra: &str,
) -> Result<(), String> {
    let path = dir.join("user_jvm_args.txt");
    let (xms, xmx) = memory_flags(memory_mb, equal_memory);
    let mut lines = vec![
        "# Managed by MC Server Manager".to_string(),
        xms,
        xmx,
    ];
    for token in parse_arg_tokens(jvm_extra) {
        lines.push(token);
    }
    lines.push(String::new());
    fs::write(&path, lines.join("\n")).map_err(|e| format!("Failed to write user_jvm_args.txt: {e}"))
}

fn path_relative_to(dir: &Path, file: &Path) -> String {
    file.strip_prefix(dir)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| file.to_string_lossy().replace('\\', "/"))
}

fn spawn_java_command(cmd: &mut Command) -> std::io::Result<Child> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
}

pub fn start_server(
    app: AppHandle,
    manager: Arc<ProcessManager>,
    instance_id: String,
    path: String,
    jar_file: String,
    memory_mb: u32,
    equal_memory: bool,
    jvm_extra: String,
    program_args: String,
) -> Result<(), String> {
    if manager.is_running(&instance_id) {
        return Err("Server is already running".into());
    }

    let java = detect_java();
    let java_bin = java
        .path
        .ok_or_else(|| "Java was not found. Install a JDK (e.g. Adoptium) and try again.".to_string())?;

    let dir = Path::new(&path);
    let jar_name = if jar_file.trim().is_empty() {
        "server.jar".to_string()
    } else {
        jar_file.trim().to_string()
    };

    let (xms, xmx) = memory_flags(memory_mb, equal_memory);
    let extra_jvm = parse_arg_tokens(&jvm_extra);
    let extra_program = parse_arg_tokens(&program_args);
    let launch_label: String;

    // Prefer Forge/NeoForge arg files. Never use run.bat (it often has `pause`
    // and opens an external console). Also overrides a mistaken tiny server.jar.
    let mut child = if let Some(args_file) = find_loader_args_file(dir) {
        write_jvm_args_file(dir, memory_mb, equal_memory, &jvm_extra)?;
        let rel = path_relative_to(dir, &args_file);
        launch_label = format!(
            "{java_bin} @user_jvm_args.txt @{rel} nogui{}",
            if extra_program.is_empty() {
                String::new()
            } else {
                format!(" {}", extra_program.join(" "))
            }
        );

        let mut cmd = Command::new(&java_bin);
        cmd.current_dir(dir)
            .arg("@user_jvm_args.txt")
            .arg(format!("@{rel}"))
            .arg("nogui");
        for arg in &extra_program {
            cmd.arg(arg);
        }
        spawn_java_command(&mut cmd).map_err(|e| format!("Failed to start Forge/NeoForge server: {e}"))?
    } else {
        let jar = dir.join(&jar_name);
        if !jar.exists() {
            return Err(format!("{jar_name} not found. Install or import the server first."));
        }
        if jar_name.eq_ignore_ascii_case("run.bat") || jar_name.eq_ignore_ascii_case("run.sh") {
            return Err(
                "Forge/NeoForge launch args were not found under libraries/. Re-install or re-import the server."
                    .into(),
            );
        }

        let mut label_parts = vec![java_bin.clone(), xms.clone(), xmx.clone()];
        label_parts.extend(extra_jvm.iter().cloned());
        label_parts.push("-jar".into());
        label_parts.push(jar_name.clone());
        label_parts.push("nogui".into());
        label_parts.extend(extra_program.iter().cloned());
        launch_label = label_parts.join(" ");

        let mut cmd = Command::new(&java_bin);
        cmd.current_dir(dir).arg(&xms).arg(&xmx);
        for arg in &extra_jvm {
            cmd.arg(arg);
        }
        cmd.arg("-jar").arg(&jar_name).arg("nogui");
        for arg in &extra_program {
            cmd.arg(arg);
        }
        spawn_java_command(&mut cmd).map_err(|e| format!("Failed to start Java process: {e}"))?
    };

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to capture stdout".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Failed to capture stderr".to_string())?;

    let app_out = app.clone();
    let id_out = instance_id.clone();
    let mgr_out = manager.clone();
    thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines().flatten() {
            if !mgr_out.ingest_log(&id_out, &line) {
                continue;
            }
            mgr_out.push_log(&id_out, "stdout", &line);
            let _ = app_out.emit(
                "server-log",
                ServerLogEvent {
                    instance_id: id_out.clone(),
                    stream: "stdout".into(),
                    line,
                },
            );
        }
    });

    let app_err = app.clone();
    let id_err = instance_id.clone();
    let mgr_err = manager.clone();
    thread::spawn(move || {
        let reader = BufReader::new(stderr);
        for line in reader.lines().flatten() {
            if !mgr_err.ingest_log(&id_err, &line) {
                continue;
            }
            mgr_err.push_log(&id_err, "stderr", &line);
            let _ = app_err.emit(
                "server-log",
                ServerLogEvent {
                    instance_id: id_err.clone(),
                    stream: "stderr".into(),
                    line,
                },
            );
        }
    });

    {
        let mut map = manager.processes.lock();
        map.insert(
            instance_id.clone(),
            ManagedProcess {
                child,
                memory_limit_mb: memory_mb.max(512),
                stats: StatsTracker::default(),
                metrics: MetricsProbe::default(),
                quiet_until: None,
                last_metrics: None,
            },
        );
    }

    let app_exit = app.clone();
    let mgr = manager.clone();
    let id_exit = instance_id.clone();
    thread::spawn(move || loop {
        thread::sleep(std::time::Duration::from_millis(400));
        let mut map = mgr.processes.lock();
        let Some(proc) = map.get_mut(&id_exit) else {
            break;
        };
        match proc.child.try_wait() {
            Ok(Some(status)) => {
                map.remove(&id_exit);
                drop(map);
                let code = status.code();
                let line = match code {
                    Some(code) => format!("Server exited with code {code}"),
                    None => "Server exited".to_string(),
                };
                mgr.push_log(&id_exit, "system", &line);
                let _ = app_exit.emit(
                    "server-exit",
                    ServerExitEvent {
                        instance_id: id_exit,
                        code,
                    },
                );
                break;
            }
            Ok(None) => {}
            Err(_) => {
                map.remove(&id_exit);
                break;
            }
        }
    });

    let started = format!("Started with {launch_label}");
    manager.push_log(&instance_id, "system", &started);
    let _ = app.emit(
        "server-log",
        ServerLogEvent {
            instance_id,
            stream: "system".into(),
            line: started,
        },
    );

    Ok(())
}

pub fn stop_server(manager: Arc<ProcessManager>, instance_id: String) -> Result<(), String> {
    let mut map = manager.processes.lock();
    let Some(proc) = map.get_mut(&instance_id) else {
        return Err("Server is not running".into());
    };

    if let Some(stdin) = proc.child.stdin.as_mut() {
        let _ = writeln!(stdin, "stop");
        let _ = stdin.flush();
    }

    drop(map);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while std::time::Instant::now() < deadline {
        if !manager.is_running(&instance_id) {
            return Ok(());
        }
        thread::sleep(std::time::Duration::from_millis(250));
    }

    let mut map = manager.processes.lock();
    if let Some(mut proc) = map.remove(&instance_id) {
        let _ = proc.child.kill();
        let _ = proc.child.wait();
    }
    Ok(())
}

pub fn send_command(manager: Arc<ProcessManager>, instance_id: String, command: String) -> Result<(), String> {
    let mut map = manager.processes.lock();
    let Some(proc) = map.get_mut(&instance_id) else {
        return Err("Server is not running".into());
    };
    let stdin = proc
        .child
        .stdin
        .as_mut()
        .ok_or_else(|| "Server stdin is unavailable".to_string())?;
    writeln!(stdin, "{command}").map_err(|e| format!("Failed to write command: {e}"))?;
    stdin
        .flush()
        .map_err(|e| format!("Failed to flush command: {e}"))?;
    Ok(())
}

pub fn request_metrics_refresh(
    manager: Arc<ProcessManager>,
    instance_id: String,
    server_type: ServerType,
) -> Result<(), String> {
    let mut map = manager.processes.lock();
    let Some(proc) = map.get_mut(&instance_id) else {
        return Err("Server is not running".into());
    };
    if !proc.stats.server_ready {
        return Ok(());
    }
    if proc
        .last_metrics
        .is_some_and(|t| t.elapsed() < Duration::from_secs(12))
    {
        return Ok(());
    }
    proc.metrics.ensure(&server_type);
    let tps_cmd = proc.metrics.command_to_send();
    let probing = tps_cmd.is_some() && proc.metrics.active.is_none();
    {
        let stdin = proc
            .child
            .stdin
            .as_mut()
            .ok_or_else(|| "Server stdin is unavailable".to_string())?;
        writeln!(stdin, "list").map_err(|e| format!("Failed to write command: {e}"))?;
        if let Some(cmd) = &tps_cmd {
            writeln!(stdin, "{cmd}").map_err(|e| format!("Failed to write command: {e}"))?;
        }
        stdin
            .flush()
            .map_err(|e| format!("Failed to flush command: {e}"))?;
    }
    proc.quiet_until = Some(Instant::now() + Duration::from_secs(3));
    proc.last_metrics = Some(Instant::now());
    if probing {
        proc.metrics.mark_sent();
    }
    Ok(())
}
