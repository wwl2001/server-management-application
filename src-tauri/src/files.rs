use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAX_TEXT_BYTES: u64 = 2 * 1024 * 1024;
const MAX_UPLOAD_BYTES: usize = 100 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileList {
    pub path: String,
    pub entries: Vec<FileEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub path: String,
    pub editable: bool,
    pub content: Option<String>,
    pub size_bytes: u64,
}

fn normalize_relative(relative: &str) -> Result<String, String> {
    let relative = relative.replace('\\', "/");
    let mut parts = Vec::new();
    for part in relative.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains('\0') || part.contains(':') {
            return Err("Invalid path".into());
        }
        parts.push(part);
    }
    Ok(parts.join("/"))
}

fn instance_root(instance_path: &str) -> Result<PathBuf, String> {
    let root = PathBuf::from(instance_path);
    if !root.is_dir() {
        return Err("Instance folder does not exist".into());
    }
    fs::canonicalize(&root).map_err(|e| format!("Failed to resolve instance folder: {e}"))
}

fn join_under_root(root: &Path, relative: &str) -> Result<(String, PathBuf), String> {
    let normalized = normalize_relative(relative)?;
    let target = if normalized.is_empty() {
        root.to_path_buf()
    } else {
        root.join(Path::new(&normalized.replace('/', std::path::MAIN_SEPARATOR_STR)))
    };
    Ok((normalized, target))
}

fn ensure_inside(root: &Path, target: &Path) -> Result<PathBuf, String> {
    let canon = fs::canonicalize(target).map_err(|e| format!("Path not found: {e}"))?;
    if !canon.starts_with(root) {
        return Err("Path escapes instance folder".into());
    }
    Ok(canon)
}

fn ensure_parent_inside(root: &Path, target: &Path) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "Invalid target path".to_string())?;
    if parent == root {
        return Ok(());
    }
    let _ = ensure_inside(root, parent)?;
    Ok(())
}

fn to_relative(root: &Path, absolute: &Path) -> String {
    absolute
        .strip_prefix(root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

fn modified_ms(meta: &fs::Metadata) -> Option<u64> {
    meta.modified().ok().and_then(|time| {
        time.duration_since(SystemTime::UNIX_EPOCH)
            .ok()
            .map(|d| d.as_millis() as u64)
    })
}

pub fn list_files(instance_path: &str, relative: &str) -> Result<FileList, String> {
    let root = instance_root(instance_path)?;
    let (normalized, target) = join_under_root(&root, relative)?;
    let dir = ensure_inside(&root, &target)?;
    if !dir.is_dir() {
        return Err("Not a folder".into());
    }

    let mut entries = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| format!("Failed to read folder: {e}"))? {
        let entry = entry.map_err(|e| format!("Failed to read entry: {e}"))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "." || name == ".." {
            continue;
        }
        let meta = entry.metadata().map_err(|e| format!("Failed to read metadata: {e}"))?;
        let rel = to_relative(&root, &path);
        entries.push(FileEntry {
            name,
            path: rel,
            is_dir: meta.is_dir(),
            size_bytes: if meta.is_file() { meta.len() } else { 0 },
            modified_ms: modified_ms(&meta),
        });
    }

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    Ok(FileList {
        path: normalized,
        entries,
    })
}

pub fn read_file(instance_path: &str, relative: &str) -> Result<FileContent, String> {
    let root = instance_root(instance_path)?;
    let (normalized, target) = join_under_root(&root, relative)?;
    if normalized.is_empty() {
        return Err("Choose a file".into());
    }
    let file = ensure_inside(&root, &target)?;
    if !file.is_file() {
        return Err("Not a file".into());
    }
    let meta = fs::metadata(&file).map_err(|e| format!("Failed to read file: {e}"))?;
    let size_bytes = meta.len();
    if size_bytes > MAX_TEXT_BYTES {
        return Ok(FileContent {
            path: normalized,
            editable: false,
            content: None,
            size_bytes,
        });
    }
    let bytes = fs::read(&file).map_err(|e| format!("Failed to read file: {e}"))?;
    if bytes.contains(&0) {
        return Ok(FileContent {
            path: normalized,
            editable: false,
            content: None,
            size_bytes,
        });
    }
    match String::from_utf8(bytes) {
        Ok(content) => Ok(FileContent {
            path: normalized,
            editable: true,
            content: Some(content),
            size_bytes,
        }),
        Err(_) => Ok(FileContent {
            path: normalized,
            editable: false,
            content: None,
            size_bytes,
        }),
    }
}

pub fn write_file(instance_path: &str, relative: &str, content: &str) -> Result<FileContent, String> {
    let root = instance_root(instance_path)?;
    let (normalized, target) = join_under_root(&root, relative)?;
    if normalized.is_empty() {
        return Err("Choose a file".into());
    }
    if content.len() as u64 > MAX_TEXT_BYTES {
        return Err("File is too large to save here (max 2 MB)".into());
    }
    if target.exists() {
        let file = ensure_inside(&root, &target)?;
        if !file.is_file() {
            return Err("Not a file".into());
        }
        fs::write(&file, content).map_err(|e| format!("Failed to save file: {e}"))?;
    } else {
        ensure_parent_inside(&root, &target)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed to create folders: {e}"))?;
        }
        fs::write(&target, content).map_err(|e| format!("Failed to save file: {e}"))?;
        let _ = ensure_inside(&root, &target)?;
    }
    read_file(instance_path, &normalized)
}

pub fn create_directory(instance_path: &str, relative: &str) -> Result<FileList, String> {
    let root = instance_root(instance_path)?;
    let (normalized, target) = join_under_root(&root, relative)?;
    if normalized.is_empty() {
        return Err("Folder name required".into());
    }
    if target.exists() {
        return Err("Already exists".into());
    }
    ensure_parent_inside(&root, &target)?;
    fs::create_dir_all(&target).map_err(|e| format!("Failed to create folder: {e}"))?;
    let _ = ensure_inside(&root, &target)?;
    let parent = parent_relative(&normalized);
    list_files(instance_path, &parent)
}

pub fn create_file(instance_path: &str, relative: &str, content: &str) -> Result<FileList, String> {
    let root = instance_root(instance_path)?;
    let (normalized, target) = join_under_root(&root, relative)?;
    if normalized.is_empty() {
        return Err("File name required".into());
    }
    if target.exists() {
        return Err("Already exists".into());
    }
    if content.len() as u64 > MAX_TEXT_BYTES {
        return Err("File is too large (max 2 MB)".into());
    }
    ensure_parent_inside(&root, &target)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create folders: {e}"))?;
    }
    fs::write(&target, content).map_err(|e| format!("Failed to create file: {e}"))?;
    let _ = ensure_inside(&root, &target)?;
    let parent = parent_relative(&normalized);
    list_files(instance_path, &parent)
}

pub fn delete_path(instance_path: &str, relative: &str) -> Result<FileList, String> {
    let root = instance_root(instance_path)?;
    let (normalized, target) = join_under_root(&root, relative)?;
    if normalized.is_empty() {
        return Err("Cannot delete the instance root folder".into());
    }
    let path = ensure_inside(&root, &target)?;
    if path.is_dir() {
        fs::remove_dir_all(&path).map_err(|e| format!("Failed to delete folder: {e}"))?;
    } else {
        fs::remove_file(&path).map_err(|e| format!("Failed to delete file: {e}"))?;
    }
    let parent = parent_relative(&normalized);
    list_files(instance_path, &parent)
}

pub fn rename_path(instance_path: &str, from: &str, to: &str) -> Result<FileList, String> {
    let root = instance_root(instance_path)?;
    let (from_norm, from_target) = join_under_root(&root, from)?;
    let (to_norm, to_target) = join_under_root(&root, to)?;
    if from_norm.is_empty() || to_norm.is_empty() {
        return Err("Invalid rename path".into());
    }
    let source = ensure_inside(&root, &from_target)?;
    if to_target.exists() {
        return Err("Target already exists".into());
    }
    ensure_parent_inside(&root, &to_target)?;
    if let Some(parent) = to_target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create folders: {e}"))?;
    }
    fs::rename(&source, &to_target).map_err(|e| format!("Failed to rename: {e}"))?;
    let _ = ensure_inside(&root, &to_target)?;
    let parent = parent_relative(&to_norm);
    list_files(instance_path, &parent)
}

pub fn upload_files(
    instance_path: &str,
    relative_dir: &str,
    files: Vec<(String, Vec<u8>)>,
) -> Result<FileList, String> {
    if files.is_empty() {
        return Err("No files selected".into());
    }
    let root = instance_root(instance_path)?;
    let (dir_norm, dir_target) = join_under_root(&root, relative_dir)?;
    let dir = ensure_inside(&root, &dir_target)?;
    if !dir.is_dir() {
        return Err("Not a folder".into());
    }

    for (raw_name, bytes) in files {
        let name = Path::new(&raw_name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        if name.is_empty() || name.contains("..") {
            return Err(format!("Invalid file name: {raw_name}"));
        }
        if bytes.len() > MAX_UPLOAD_BYTES {
            return Err(format!("{name} is larger than 100 MB"));
        }
        let dest = unique_dest(&dir, &name)?;
        fs::write(&dest, bytes).map_err(|e| format!("Failed to save {name}: {e}"))?;
        let _ = ensure_inside(&root, &dest)?;
    }

    list_files(instance_path, &dir_norm)
}

fn unique_dest(root: &Path, file_name: &str) -> Result<PathBuf, String> {
    let mut dest = root.join(file_name);
    if !dest.exists() {
        return Ok(dest);
    }
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = Path::new(file_name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| format!(".{s}"))
        .unwrap_or_default();
    for i in 1..1000 {
        dest = root.join(format!("{stem} ({i}){ext}"));
        if !dest.exists() {
            return Ok(dest);
        }
    }
    Err(format!("Could not find a free name for {file_name}"))
}

fn parent_relative(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    match path.rsplit_once('/') {
        Some((parent, _)) => parent.to_string(),
        None => String::new(),
    }
}
