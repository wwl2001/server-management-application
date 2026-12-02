use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

pub fn properties_path(instance_path: &str) -> PathBuf {
    PathBuf::from(instance_path).join("server.properties")
}

pub fn read_properties(instance_path: &str) -> Result<BTreeMap<String, String>, String> {
    let path = properties_path(instance_path);
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("Failed to read properties: {e}"))?;
    Ok(parse_properties(&raw))
}

pub fn write_properties(
    instance_path: &str,
    props: BTreeMap<String, String>,
) -> Result<(), String> {
    let path = properties_path(instance_path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {e}"))?;
    }
    let body = serialize_properties(&props);
    fs::write(&path, body).map_err(|e| format!("Failed to write properties: {e}"))
}

fn parse_properties(raw: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

fn serialize_properties(props: &BTreeMap<String, String>) -> String {
    let mut out = String::from("# Minecraft server properties\n# Edited by MC Server Manager\n");
    for (k, v) in props {
        out.push_str(k);
        out.push('=');
        out.push_str(v);
        out.push('\n');
    }
    out
}
