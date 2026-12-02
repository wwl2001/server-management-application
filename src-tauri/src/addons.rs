use crate::models::{AddonInfo, ServerType};
use std::fs;
use std::path::{Path, PathBuf};

fn addon_root(instance_path: &str, server_type: &ServerType) -> Result<(String, PathBuf), String> {
    let kind = server_type
        .addon_kind_label()
        .ok_or_else(|| "Vanilla servers do not support mods/plugins in this manager".to_string())?;
    let folder = server_type
        .addon_dir_name()
        .ok_or_else(|| "No addon folder for this server type".to_string())?;
    let root = PathBuf::from(instance_path).join(folder);
    fs::create_dir_all(&root).map_err(|e| format!("Failed to create {folder}/: {e}"))?;
    Ok((kind.to_string(), root))
}

fn is_addon_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".jar") || lower.ends_with(".jar.disabled")
}

fn parse_addon(path: &Path, kind: &str, folder: &str) -> Option<AddonInfo> {
    let file_name = path.file_name()?.to_str()?.to_string();
    if !is_addon_file(&file_name) {
        return None;
    }
    let enabled = !file_name.to_ascii_lowercase().ends_with(".jar.disabled");
    let size_bytes = path.metadata().map(|m| m.len()).unwrap_or(0);
    Some(AddonInfo {
        kind: kind.to_string(),
        folder: folder.to_string(),
        file_name,
        enabled,
        size_bytes,
    })
}

pub fn list_addons(instance_path: &str, server_type: &ServerType) -> Result<Vec<AddonInfo>, String> {
    let (kind, root) = addon_root(instance_path, server_type)?;
    let folder = server_type.addon_dir_name().unwrap_or("mods");
    let Ok(entries) = fs::read_dir(&root) else {
        return Ok(Vec::new());
    };

    let mut items: Vec<AddonInfo> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| parse_addon(&e.path(), &kind, folder))
        .collect();
    items.sort_by(|a, b| {
        a.enabled
            .cmp(&b.enabled)
            .reverse()
            .then_with(|| a.file_name.to_ascii_lowercase().cmp(&b.file_name.to_ascii_lowercase()))
    });
    Ok(items)
}

pub fn add_addons(
    instance_path: &str,
    server_type: &ServerType,
    source_paths: Vec<String>,
) -> Result<Vec<AddonInfo>, String> {
    let (_kind, root) = addon_root(instance_path, server_type)?;
    if source_paths.is_empty() {
        return Err("No files selected".into());
    }

    for source in &source_paths {
        let src = PathBuf::from(source);
        if !src.is_file() {
            return Err(format!("Not a file: {source}"));
        }
        let name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("Invalid file name: {source}"))?;
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".jar") {
            return Err(format!("Only .jar files can be added: {name}"));
        }

        let dest = unique_dest(&root, name)?;
        fs::copy(&src, &dest).map_err(|e| format!("Failed to copy {name}: {e}"))?;
    }

    list_addons(instance_path, server_type)
}

pub fn add_addon_bytes(
    instance_path: &str,
    server_type: &ServerType,
    files: Vec<(String, Vec<u8>)>,
) -> Result<Vec<AddonInfo>, String> {
    let (_kind, root) = addon_root(instance_path, server_type)?;
    if files.is_empty() {
        return Err("No files selected".into());
    }

    for (raw_name, bytes) in files {
        let name = Path::new(&raw_name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        if name.is_empty() || name.contains("..") || !name.to_ascii_lowercase().ends_with(".jar")
        {
            return Err(format!("Only .jar files can be added: {raw_name}"));
        }
        if bytes.len() > 200 * 1024 * 1024 {
            return Err(format!("{name} is larger than 200 MB"));
        }
        let dest = unique_dest(&root, &name)?;
        fs::write(&dest, bytes).map_err(|e| format!("Failed to save {name}: {e}"))?;
    }

    list_addons(instance_path, server_type)
}

fn unique_dest(root: &Path, file_name: &str) -> Result<PathBuf, String> {
    let candidate = root.join(file_name);
    if !candidate.exists() {
        return Ok(candidate);
    }
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("addon");
    for i in 1..1000 {
        let alt = root.join(format!("{stem}-{i}.jar"));
        if !alt.exists() {
            return Ok(alt);
        }
    }
    Err(format!("Could not find a free name for {file_name}"))
}

pub fn remove_addon(
    instance_path: &str,
    server_type: &ServerType,
    file_name: &str,
) -> Result<Vec<AddonInfo>, String> {
    let (_kind, root) = addon_root(instance_path, server_type)?;
    let path = safe_child(&root, file_name)?;
    if !path.is_file() {
        return Err(format!("Addon not found: {file_name}"));
    }
    fs::remove_file(&path).map_err(|e| format!("Failed to delete {file_name}: {e}"))?;
    list_addons(instance_path, server_type)
}

pub fn set_addon_enabled(
    instance_path: &str,
    server_type: &ServerType,
    file_name: &str,
    enabled: bool,
) -> Result<Vec<AddonInfo>, String> {
    let (_kind, root) = addon_root(instance_path, server_type)?;
    let path = safe_child(&root, file_name)?;
    if !path.is_file() {
        return Err(format!("Addon not found: {file_name}"));
    }

    let lower = file_name.to_ascii_lowercase();
    let currently_enabled = !lower.ends_with(".jar.disabled");
    if currently_enabled == enabled {
        return list_addons(instance_path, server_type);
    }

    let new_name = if enabled {
        file_name
            .strip_suffix(".disabled")
            .or_else(|| file_name.strip_suffix(".DISABLED"))
            .unwrap_or(file_name)
            .to_string()
    } else if lower.ends_with(".jar") {
        format!("{file_name}.disabled")
    } else {
        return Err("Can only enable/disable .jar / .jar.disabled files".into());
    };

    let dest = root.join(&new_name);
    if dest.exists() {
        return Err(format!("Target already exists: {new_name}"));
    }
    fs::rename(&path, &dest).map_err(|e| format!("Failed to rename addon: {e}"))?;
    list_addons(instance_path, server_type)
}

pub fn open_addons_folder(instance_path: &str, server_type: &ServerType) -> Result<String, String> {
    let (_kind, root) = addon_root(instance_path, server_type)?;
    Ok(root.to_string_lossy().to_string())
}

fn safe_child(root: &Path, file_name: &str) -> Result<PathBuf, String> {
    if file_name.trim().is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
    {
        return Err("Invalid file name".into());
    }
    let path = root.join(file_name);
    let root_canon = root
        .canonicalize()
        .map_err(|e| format!("Invalid addon folder: {e}"))?;
    // File may not exist yet for some ops; parent must stay inside root.
    let parent = path.parent().unwrap_or(root);
    let parent_canon = if parent.exists() {
        parent
            .canonicalize()
            .map_err(|e| format!("Invalid path: {e}"))?
    } else {
        root_canon.clone()
    };
    if !parent_canon.starts_with(&root_canon) {
        return Err("Path escapes addon folder".into());
    }
    Ok(path)
}
