use crate::models::{
    CreateInstanceRequest, ExistingServerProbe, ImportInstanceRequest, Instance, ServerType,
};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub(crate) fn data_dir() -> Result<PathBuf, String> {
    app_data_dir()
}

fn app_data_dir() -> Result<PathBuf, String> {
    let base = dirs::data_dir().ok_or_else(|| "Could not resolve app data directory".to_string())?;
    let dir = base.join("mc-server-manager");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create data dir: {e}"))?;
    Ok(dir)
}

fn store_path() -> Result<PathBuf, String> {
    Ok(servers_root()?.join("instances.json"))
}

pub fn servers_root() -> Result<PathBuf, String> {
    let path = app_data_dir()?.join("remote.json");
    let raw = fs::read_to_string(&path).map_err(|_| {
        "Set the server root folder in the desktop app".to_string()
    })?;
    let value: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Failed to read server root: {e}"))?;
    let root = value
        .get("serversRoot")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if root.is_empty() {
        return Err("Set the server root folder in the desktop app".into());
    }
    let dir = PathBuf::from(root);
    if !dir.is_dir() {
        return Err("Server root folder does not exist".into());
    }
    Ok(dir)
}

pub fn migrate_instances_into(root: &Path) -> Result<(), String> {
    fs::create_dir_all(root).map_err(|e| format!("Failed to create root folder: {e}"))?;
    let dest = root.join("instances.json");
    if dest.exists() {
        return Ok(());
    }
    let legacy = app_data_dir()?.join("instances.json");
    if legacy.is_file() {
        fs::copy(&legacy, &dest).map_err(|e| format!("Failed to move instances.json: {e}"))?;
    }
    Ok(())
}

fn ensure_inside_root(dir: &Path) -> Result<(), String> {
    let root = servers_root()?.canonicalize().map_err(|e| {
        format!("Failed to resolve server root: {e}")
    })?;
    let chosen = dir.canonicalize().map_err(|e| format!("Failed to resolve folder: {e}"))?;
    if chosen == root {
        return Err("Choose a server folder inside the root, not the root itself".into());
    }
    if !chosen.starts_with(&root) {
        return Err("Server folder must be inside the root folder set in the desktop app".into());
    }
    Ok(())
}

pub fn load_instances() -> Result<Vec<Instance>, String> {
    let path = store_path()?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("Failed to read instances: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("Failed to parse instances: {e}"))
}

pub fn save_instances(instances: &[Instance]) -> Result<(), String> {
    let path = store_path()?;
    let raw = serde_json::to_string_pretty(instances)
        .map_err(|e| format!("Failed to serialize instances: {e}"))?;
    fs::write(&path, raw).map_err(|e| format!("Failed to write instances: {e}"))
}

pub fn create_instance(req: CreateInstanceRequest) -> Result<Instance, String> {
    if req.name.trim().is_empty() {
        return Err("Instance name is required".into());
    }
    if servers_root().is_err() {
        return Err("Set the server root folder in the desktop app".into());
    }
    if !req.eula_accepted {
        return Err("You must accept the Minecraft EULA".into());
    }
    if req.memory_mb < 512 {
        return Err("Memory must be at least 512 MB".into());
    }

    let mut instances = load_instances()?;
    if instances
        .iter()
        .any(|i| i.name.eq_ignore_ascii_case(req.name.trim()))
    {
        return Err("An instance with that name already exists".into());
    }

    // Every new server is a subfolder of the desktop-configured root.
    let folder_name = sanitize_dir_name(req.name.trim());
    if folder_name.is_empty() {
        return Err("Instance name is invalid for a folder name".into());
    }
    let instance_dir = servers_root()?.join(&folder_name);
    if instance_dir.exists()
        && instance_dir
            .read_dir()
            .map(|mut d| d.next().is_some())
            .unwrap_or(false)
    {
        return Err(format!(
            "Folder already exists and is not empty: {}",
            instance_dir.display()
        ));
    }
    if instances.iter().any(|i| {
        PathBuf::from(&i.path)
            .canonicalize()
            .ok()
            .and_then(|existing| {
                instance_dir
                    .canonicalize()
                    .ok()
                    .map(|chosen| existing == chosen)
            })
            .unwrap_or_else(|| {
                i.path.eq_ignore_ascii_case(instance_dir.to_string_lossy().as_ref())
            })
    }) {
        return Err("Another instance already uses that folder".into());
    }

    fs::create_dir_all(&instance_dir)
        .map_err(|e| format!("Failed to create instance directory: {e}"))?;

    let instance = Instance {
        id: Uuid::new_v4().to_string(),
        name: req.name.trim().to_string(),
        server_type: req.server_type,
        version: req.version,
        path: instance_dir.to_string_lossy().to_string(),
        jar_file: "server.jar".to_string(),
        memory_mb: req.memory_mb,
        equal_memory: false,
        jvm_extra: String::new(),
        program_args: String::new(),
        eula_accepted: true,
        installed: false,
        created_at: chrono_now(),
    };

    instances.push(instance.clone());
    save_instances(&instances)?;
    Ok(instance)
}

pub fn path_already_used(instances: &[Instance], candidate: &Path) -> bool {
    instances.iter().any(|i| {
        PathBuf::from(&i.path)
            .canonicalize()
            .ok()
            .and_then(|existing| {
                candidate
                    .canonicalize()
                    .ok()
                    .map(|chosen| existing == chosen)
            })
            .unwrap_or_else(|| {
                i.path
                    .eq_ignore_ascii_case(candidate.to_string_lossy().as_ref())
            })
    })
}

pub fn probe_existing_server(path: &str) -> Result<ExistingServerProbe, String> {
    let dir = PathBuf::from(path.trim());
    if !dir.is_dir() {
        return Err("Selected path is not a folder".into());
    }
    ensure_inside_root(&dir)?;

    let mut notes = Vec::new();
    notes.push("Scanning server folder…".into());

    let jar_file = find_server_jar(&dir);
    let eula_accepted = read_eula_accepted(&dir);
    let suggested_name = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Server")
        .to_string();
    let suggested_memory_mb = read_memory_hint(&dir).unwrap_or(2048);

    let mut suggested_type = ServerType::Vanilla;
    let mut suggested_version = String::new();

    // Prefer loader metadata under libraries/ over filename guessing.
    if let Some((loader, version)) = detect_mod_loader_from_libraries(&dir) {
        suggested_type = loader;
        suggested_version = version;
        notes.push(format!(
            "Detected {} {} from libraries/.",
            suggested_type.as_str(),
            suggested_version
        ));
    } else if dir.join("libraries").is_dir()
        && (dir.join("run.bat").is_file() || dir.join("run.sh").is_file())
    {
        if dir.join("libraries").join("net").join("neoforged").is_dir() {
            suggested_type = ServerType::NeoForge;
            notes.push("Detected NeoForge-style install (libraries + run script).".into());
        } else if dir.join("libraries").join("net").join("minecraftforge").is_dir() {
            suggested_type = ServerType::Forge;
            notes.push("Detected Forge-style install (libraries + run script).".into());
        }
    }

    if let Some(jar) = &jar_file {
        let lower = jar.to_ascii_lowercase();
        if lower.contains("neoforge") {
            suggested_type = ServerType::NeoForge;
        } else if lower.contains("forge") && !lower.contains("neoforge") {
            suggested_type = ServerType::Forge;
        } else if lower.contains("quilt") {
            suggested_type = ServerType::Quilt;
        } else if lower.contains("fabric") {
            suggested_type = ServerType::Fabric;
        } else if lower.contains("paper")
            || lower.contains("purpur")
            || lower.contains("spigot")
            || lower.contains("bukkit")
        {
            suggested_type = ServerType::Paper;
        }

        notes.push(format!("Launch file: {jar}"));
        if suggested_version.is_empty() {
            if let Some(v) = guess_version_from_jar_name(jar) {
                suggested_version = v;
            }
        }
    } else {
        notes.push(
            "No server jar / run script found (looked for server.jar, run.bat/run.sh, and common names)."
                .into(),
        );
    }

    if let Some(v) = read_version_hint(&dir) {
        suggested_version = v;
        notes.push(format!("Version hint from version files: {suggested_version}"));
    }

    if suggested_version.is_empty() {
        suggested_version = "unknown".into();
    }

    if eula_accepted {
        notes.push("eula.txt already accepted.".into());
    } else {
        notes.push("EULA is not accepted yet — please confirm below.".into());
    }

    notes.push(format!("Suggested memory: {suggested_memory_mb} MB"));

    // Drop the transient scanning line for the UI summary.
    notes.retain(|n| n != "Scanning server folder…");

    Ok(ExistingServerProbe {
        path: dir.to_string_lossy().to_string(),
        jar_file: jar_file.clone(),
        has_jar: jar_file.is_some(),
        eula_accepted,
        suggested_name,
        suggested_type,
        suggested_version,
        suggested_memory_mb,
        notes,
    })
}

fn detect_mod_loader_from_libraries(dir: &Path) -> Option<(ServerType, String)> {
    let neo = dir.join("libraries").join("net").join("neoforged").join("neoforge");
    if let Some(ver) = newest_subdir_name(&neo) {
        // NeoForge 26.2.0.95 → MC/display version 26.2
        let mc = neo_version_to_display(&ver);
        return Some((ServerType::NeoForge, mc));
    }

    let forge = dir.join("libraries").join("net").join("minecraftforge").join("forge");
    if let Some(ver) = newest_subdir_name(&forge) {
        // Forge folder versions are often 1.20.1-47.3.0
        let mc = ver.split_once('-').map(|(m, _)| m.to_string()).unwrap_or(ver);
        return Some((ServerType::Forge, mc));
    }

    None
}

fn newest_subdir_name(dir: &Path) -> Option<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return None;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    names.pop()
}

fn neo_version_to_display(neo: &str) -> String {
    // 26.2.0.95 → 26.2 ; 21.1.66 → 1.21.1 (legacy scheme still possible)
    let parts: Vec<&str> = neo.split('.').collect();
    if parts.len() >= 2 && parts[0].len() >= 2 {
        // New-style year versions like 26.2.x
        if parts[0].parse::<u32>().ok().is_some_and(|n| n >= 25) {
            return format!("{}.{}", parts[0], parts[1]);
        }
    }
    if parts.len() >= 2 {
        let major = parts[0];
        let minor = parts[1];
        if minor == "0" {
            return format!("1.{major}");
        }
        return format!("1.{major}.{minor}");
    }
    neo.to_string()
}

fn read_memory_hint(dir: &Path) -> Option<u32> {
    let raw = fs::read_to_string(dir.join("user_jvm_args.txt")).ok()?;
    for line in raw.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("-Xmx") {
            let num: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(n) = num.parse::<u32>() {
                let unit = rest.chars().skip(num.len()).next().unwrap_or('M');
                return Some(match unit.to_ascii_uppercase() {
                    'G' => n.saturating_mul(1024),
                    _ => n,
                });
            }
        }
    }
    None
}

pub fn import_instance(req: ImportInstanceRequest) -> Result<Instance, String> {
    if req.name.trim().is_empty() {
        return Err("Instance name is required".into());
    }
    if req.path.trim().is_empty() {
        return Err("Server folder is required".into());
    }
    if req.jar_file.trim().is_empty() {
        return Err("Server jar file is required".into());
    }
    if !req.eula_accepted {
        return Err("You must accept the Minecraft EULA".into());
    }
    if req.memory_mb < 512 {
        return Err("Memory must be at least 512 MB".into());
    }

    let instance_dir = PathBuf::from(req.path.trim());
    if !instance_dir.is_dir() {
        return Err("Selected path is not a folder".into());
    }
    ensure_inside_root(&instance_dir)?;

    let jar_path = instance_dir.join(req.jar_file.trim());
    if !jar_path.is_file() {
        return Err(format!("Jar not found: {}", jar_path.display()));
    }

    let mut instances = load_instances()?;
    if instances
        .iter()
        .any(|i| i.name.eq_ignore_ascii_case(req.name.trim()))
    {
        return Err("An instance with that name already exists".into());
    }
    if path_already_used(&instances, &instance_dir) {
        return Err("Another instance already uses that folder".into());
    }

    // Ensure eula.txt is accepted on disk.
    fs::write(instance_dir.join("eula.txt"), "eula=true\n")
        .map_err(|e| format!("Failed to write eula.txt: {e}"))?;

    let instance = Instance {
        id: Uuid::new_v4().to_string(),
        name: req.name.trim().to_string(),
        server_type: req.server_type,
        version: if req.version.trim().is_empty() {
            "unknown".into()
        } else {
            req.version.trim().to_string()
        },
        path: instance_dir.to_string_lossy().to_string(),
        jar_file: req.jar_file.trim().to_string(),
        memory_mb: req.memory_mb,
        equal_memory: false,
        jvm_extra: String::new(),
        program_args: String::new(),
        eula_accepted: true,
        installed: true,
        created_at: chrono_now(),
    };

    instances.push(instance.clone());
    save_instances(&instances)?;
    Ok(instance)
}

fn find_server_jar(dir: &Path) -> Option<String> {
    // Forge/NeoForge: prefer run script when loader args exist. The small
    // bootstrap server.jar is NOT a valid launch target by itself.
    if crate::server_process::find_loader_args_file(dir).is_some()
        || dir.join("libraries").join("net").join("neoforged").is_dir()
        || dir.join("libraries").join("net").join("minecraftforge").is_dir()
    {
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
        return crate::server_process::resolve_launch_file(dir);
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

    let preferred = [
        "server.jar",
        "minecraft_server.jar",
        "paper.jar",
        "purpur.jar",
        "spigot.jar",
        "fabric-server-launch.jar",
        "quilt-server-launch.jar",
    ];
    for name in preferred {
        if dir.join(name).is_file() {
            return Some(name.to_string());
        }
    }

    let Ok(entries) = fs::read_dir(dir) else {
        return None;
    };
    let mut candidates: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let lower = name.to_ascii_lowercase();
            if !lower.ends_with(".jar") || lower.contains("installer") {
                return None;
            }
            if lower.contains("server")
                || lower.contains("forge")
                || lower.contains("fabric")
                || lower.contains("quilt")
                || lower.starts_with("paper-")
                || lower.starts_with("purpur-")
                || lower.starts_with("spigot-")
                || lower.starts_with("minecraft_server")
            {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

fn read_eula_accepted(dir: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(dir.join("eula.txt")) else {
        return false;
    };
    raw.lines().any(|line| {
        let t = line.trim().to_ascii_lowercase();
        t == "eula=true"
    })
}

fn read_version_hint(dir: &Path) -> Option<String> {
    // version.json used by some installs
    for file in ["version.json", "version_history.json"] {
        let path = dir.join(file);
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(value) = serde_json::from_str::<Value>(&raw) {
                if let Some(id) = value.get("id").and_then(|v| v.as_str()) {
                    return Some(id.to_string());
                }
                if let Some(current) = value.get("currentVersion").and_then(|v| v.as_str()) {
                    return Some(current.to_string());
                }
            }
        }
    }
    None
}

fn guess_version_from_jar_name(jar: &str) -> Option<String> {
    // e.g. paper-1.21.1-128.jar / minecraft_server.1.20.4.jar
    let re_parts: Vec<&str> = jar.split(['-', '_', '.']).collect();
    for window in re_parts.windows(3) {
        // look for N.N.N pattern pieces already split by '.'
        let _ = window;
    }
    let name = jar.trim_end_matches(".jar");
    for token in name.split(['-', '_']) {
        let parts: Vec<&str> = token.split('.').collect();
        if parts.len() >= 2
            && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
        {
            return Some(token.to_string());
        }
    }
    // minecraft_server.1.20.4
    if let Some(idx) = name.find("minecraft_server.") {
        let rest = &name[idx + "minecraft_server.".len()..];
        if !rest.is_empty() {
            return Some(rest.to_string());
        }
    }
    None
}

pub fn get_instance(id: &str) -> Result<Instance, String> {
    load_instances()?
        .into_iter()
        .find(|i| i.id == id)
        .ok_or_else(|| format!("Instance not found: {id}"))
}

pub fn update_instance(updated: Instance) -> Result<Instance, String> {
    let mut instances = load_instances()?;
    let Some(slot) = instances.iter_mut().find(|i| i.id == updated.id) else {
        return Err(format!("Instance not found: {}", updated.id));
    };
    *slot = updated.clone();
    save_instances(&instances)?;
    Ok(updated)
}

pub fn delete_instance(id: &str, remove_files: bool) -> Result<(), String> {
    let mut instances = load_instances()?;
    let Some(idx) = instances.iter().position(|i| i.id == id) else {
        return Err(format!("Instance not found: {id}"));
    };
    let removed = instances.remove(idx);
    save_instances(&instances)?;

    if remove_files {
        let path = PathBuf::from(&removed.path);
        if path.exists() {
            fs::remove_dir_all(&path)
                .map_err(|e| format!("Failed to remove instance files: {e}"))?;
        }
    }
    Ok(())
}

fn sanitize_dir_name(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_string()
}

fn chrono_now() -> String {
    // Avoid extra chrono dependency: ISO-ish UTC from system time
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}
