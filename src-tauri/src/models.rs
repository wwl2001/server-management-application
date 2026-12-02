use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ServerType {
    Vanilla,
    Paper,
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

impl ServerType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ServerType::Vanilla => "vanilla",
            ServerType::Paper => "paper",
            ServerType::Fabric => "fabric",
            ServerType::Quilt => "quilt",
            ServerType::Forge => "forge",
            ServerType::NeoForge => "neoforge",
        }
    }

    /// Folder used for addons, if this loader supports them.
    pub fn addon_dir_name(&self) -> Option<&'static str> {
        match self {
            ServerType::Paper => Some("plugins"),
            ServerType::Fabric | ServerType::Quilt | ServerType::Forge | ServerType::NeoForge => {
                Some("mods")
            }
            ServerType::Vanilla => None,
        }
    }

    pub fn addon_kind_label(&self) -> Option<&'static str> {
        match self {
            ServerType::Paper => Some("plugins"),
            ServerType::Fabric | ServerType::Quilt | ServerType::Forge | ServerType::NeoForge => {
                Some("mods")
            }
            ServerType::Vanilla => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonInfo {
    pub kind: String,
    pub folder: String,
    pub file_name: String,
    pub enabled: bool,
    pub size_bytes: u64,
}

fn default_jar_file() -> String {
    "server.jar".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub server_type: ServerType,
    pub version: String,
    pub path: String,
    #[serde(default = "default_jar_file")]
    pub jar_file: String,
    pub memory_mb: u32,
    /// When true, -Xms equals -Xmx (recommended by Aikar's flags).
    #[serde(default)]
    pub equal_memory: bool,
    /// Extra JVM flags (excluding -Xms/-Xmx). One flag per line or space-separated.
    #[serde(default)]
    pub jvm_extra: String,
    /// Extra program args after `nogui`.
    #[serde(default)]
    pub program_args: String,
    pub eula_accepted: bool,
    pub installed: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchSettingsUpdate {
    pub memory_mb: u32,
    pub equal_memory: bool,
    pub jvm_extra: String,
    pub program_args: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JvmPreset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub equal_memory: bool,
    pub jvm_extra: String,
    pub recommended_for: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateInstanceRequest {
    pub name: String,
    pub server_type: ServerType,
    pub version: String,
    pub path: String,
    pub memory_mb: u32,
    pub eula_accepted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportInstanceRequest {
    pub name: String,
    pub server_type: ServerType,
    pub version: String,
    pub path: String,
    pub jar_file: String,
    pub memory_mb: u32,
    pub eula_accepted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExistingServerProbe {
    pub path: String,
    pub jar_file: Option<String>,
    pub has_jar: bool,
    pub eula_accepted: bool,
    pub suggested_name: String,
    pub suggested_type: ServerType,
    pub suggested_version: String,
    pub suggested_memory_mb: u32,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub id: String,
    pub release: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaInfo {
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    pub instance_id: String,
    pub stage: String,
    pub percent: Option<f64>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerLogEvent {
    pub instance_id: String,
    pub stream: String,
    pub line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerExitEvent {
    pub instance_id: String,
    pub code: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    pub instance_id: String,
    pub running: bool,
}
