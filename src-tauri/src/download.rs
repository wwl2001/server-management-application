use crate::java::detect_java;
use crate::models::{InstallProgress, ServerType, VersionInfo};
use futures_util::StreamExt;
use serde::Deserialize;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Emitter};

#[derive(Deserialize)]
struct MojangManifest {
    versions: Vec<MojangVersion>,
}

#[derive(Deserialize)]
struct MojangVersion {
    id: String,
    #[serde(rename = "type")]
    version_type: String,
    url: String,
}

#[derive(Deserialize)]
struct MojangVersionDetail {
    downloads: MojangDownloads,
}

#[derive(Deserialize)]
struct MojangDownloads {
    server: MojangArtifact,
}

#[derive(Deserialize)]
struct MojangArtifact {
    url: String,
}

#[derive(Deserialize)]
struct PaperProject {
    versions: Vec<String>,
}

#[derive(Deserialize)]
struct PaperVersion {
    builds: Vec<u32>,
}

#[derive(Deserialize)]
struct PaperBuild {
    downloads: PaperDownloads,
}

#[derive(Deserialize)]
struct PaperDownloads {
    application: PaperApplication,
}

#[derive(Deserialize)]
struct PaperApplication {
    name: String,
}

#[derive(Deserialize)]
struct FabricGameVersion {
    version: String,
    stable: bool,
}

#[derive(Deserialize)]
struct FabricLoaderVersion {
    version: String,
    stable: bool,
}

#[derive(Deserialize)]
struct FabricInstallerVersion {
    version: String,
    stable: bool,
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("mc-server-manager/0.1")
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))
}

fn parse_maven_versions(xml: &str) -> Vec<String> {
    xml.split("<version>")
        .skip(1)
        .filter_map(|chunk| chunk.split("</version>").next().map(|v| v.trim().to_string()))
        .filter(|v| !v.is_empty())
        .collect()
}

pub async fn fetch_versions(server_type: ServerType) -> Result<Vec<VersionInfo>, String> {
    match server_type {
        ServerType::Vanilla => fetch_vanilla_versions().await,
        ServerType::Paper => fetch_paper_versions().await,
        ServerType::Fabric => fetch_fabric_game_versions().await,
        ServerType::Quilt => fetch_quilt_game_versions().await,
        ServerType::Forge => fetch_forge_mc_versions().await,
        ServerType::NeoForge => fetch_neoforge_mc_versions().await,
    }
}

async fn fetch_vanilla_versions() -> Result<Vec<VersionInfo>, String> {
    let client = client()?;
    let manifest: MojangManifest = client
        .get("https://launchermeta.mojang.com/mc/game/version_manifest_v2.json")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Mojang manifest: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Mojang manifest HTTP error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse Mojang manifest: {e}"))?;

    Ok(manifest
        .versions
        .into_iter()
        .filter(|v| v.version_type == "release")
        .map(|v| VersionInfo {
            id: v.id,
            release: true,
        })
        .collect())
}

async fn fetch_paper_versions() -> Result<Vec<VersionInfo>, String> {
    let client = client()?;
    let project: PaperProject = client
        .get("https://api.papermc.io/v2/projects/paper")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Paper project: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Paper project HTTP error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse Paper project: {e}"))?;

    Ok(project
        .versions
        .into_iter()
        .rev()
        .map(|id| VersionInfo {
            id,
            release: true,
        })
        .collect())
}

async fn fetch_fabric_game_versions() -> Result<Vec<VersionInfo>, String> {
    let client = client()?;
    let versions: Vec<FabricGameVersion> = client
        .get("https://meta.fabricmc.net/v2/versions/game")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Fabric game versions: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Fabric game versions HTTP error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse Fabric game versions: {e}"))?;

    Ok(versions
        .into_iter()
        .filter(|v| v.stable)
        .map(|v| VersionInfo {
            id: v.version,
            release: true,
        })
        .collect())
}

async fn fetch_quilt_game_versions() -> Result<Vec<VersionInfo>, String> {
    let client = client()?;
    let versions: Vec<FabricGameVersion> = client
        .get("https://meta.quiltmc.org/v3/versions/game")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Quilt game versions: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Quilt game versions HTTP error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse Quilt game versions: {e}"))?;

    Ok(versions
        .into_iter()
        .filter(|v| v.stable)
        .map(|v| VersionInfo {
            id: v.version,
            release: true,
        })
        .collect())
}

async fn fetch_forge_mc_versions() -> Result<Vec<VersionInfo>, String> {
    let client = client()?;
    let xml = client
        .get("https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Forge metadata: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Forge metadata HTTP error: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read Forge metadata: {e}"))?;

    let mut mc_versions = Vec::new();
    for full in parse_maven_versions(&xml).into_iter().rev() {
        if let Some((mc, _)) = full.split_once('-') {
            if !mc_versions.iter().any(|v: &String| v == mc) {
                mc_versions.push(mc.to_string());
            }
        }
    }
    Ok(mc_versions
        .into_iter()
        .map(|id| VersionInfo {
            id,
            release: true,
        })
        .collect())
}

fn neoforge_to_mc(version: &str) -> Option<String> {
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    let major = parts[0];
    let minor = parts[1];
    if !major.chars().all(|c| c.is_ascii_digit()) || !minor.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if minor == "0" {
        Some(format!("1.{major}"))
    } else {
        Some(format!("1.{major}.{minor}"))
    }
}

async fn fetch_neoforge_mc_versions() -> Result<Vec<VersionInfo>, String> {
    let client = client()?;
    let xml = client
        .get("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch NeoForge metadata: {e}"))?
        .error_for_status()
        .map_err(|e| format!("NeoForge metadata HTTP error: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read NeoForge metadata: {e}"))?;

    let mut mc_versions = Vec::new();
    for nf in parse_maven_versions(&xml).into_iter().rev() {
        if let Some(mc) = neoforge_to_mc(&nf) {
            if !mc_versions.iter().any(|v: &String| v == &mc) {
                mc_versions.push(mc);
            }
        }
    }
    Ok(mc_versions
        .into_iter()
        .map(|id| VersionInfo {
            id,
            release: true,
        })
        .collect())
}

async fn latest_fabric_loader(client: &reqwest::Client) -> Result<String, String> {
    let loaders: Vec<FabricLoaderVersion> = client
        .get("https://meta.fabricmc.net/v2/versions/loader")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Fabric loaders: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Fabric loaders HTTP error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse Fabric loaders: {e}"))?;
    pick_stable_or_first(loaders, |l| l.stable, |l| l.version.clone())
        .ok_or_else(|| "No Fabric loader versions found".into())
}

async fn latest_fabric_installer(client: &reqwest::Client) -> Result<String, String> {
    let installers: Vec<FabricInstallerVersion> = client
        .get("https://meta.fabricmc.net/v2/versions/installer")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Fabric installers: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Fabric installers HTTP error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse Fabric installers: {e}"))?;
    pick_stable_or_first(installers, |i| i.stable, |i| i.version.clone())
        .ok_or_else(|| "No Fabric installer versions found".into())
}

async fn latest_quilt_loader(client: &reqwest::Client) -> Result<String, String> {
    let loaders: Vec<FabricLoaderVersion> = client
        .get("https://meta.quiltmc.org/v3/versions/loader")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Quilt loaders: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Quilt loaders HTTP error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse Quilt loaders: {e}"))?;
    pick_stable_or_first(loaders, |l| l.stable, |l| l.version.clone())
        .ok_or_else(|| "No Quilt loader versions found".into())
}

async fn latest_quilt_installer(client: &reqwest::Client) -> Result<String, String> {
    let installers: Vec<FabricInstallerVersion> = client
        .get("https://meta.quiltmc.org/v3/versions/installer")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Quilt installers: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Quilt installers HTTP error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse Quilt installers: {e}"))?;
    pick_stable_or_first(installers, |i| i.stable, |i| i.version.clone())
        .ok_or_else(|| "No Quilt installer versions found".into())
}

fn pick_stable_or_first<T, F, G>(items: Vec<T>, is_stable: F, map: G) -> Option<String>
where
    F: Fn(&T) -> bool,
    G: Fn(&T) -> String,
{
    items
        .iter()
        .find(|item| is_stable(item))
        .or_else(|| items.first())
        .map(map)
}

async fn latest_forge_for_mc(client: &reqwest::Client, mc: &str) -> Result<String, String> {
    let xml = client
        .get("https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Forge metadata: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Forge metadata HTTP error: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read Forge metadata: {e}"))?;

    let prefix = format!("{mc}-");
    parse_maven_versions(&xml)
        .into_iter()
        .rev()
        .find(|v| v.starts_with(&prefix))
        .ok_or_else(|| format!("No Forge builds found for Minecraft {mc}"))
}

async fn latest_neoforge_for_mc(client: &reqwest::Client, mc: &str) -> Result<String, String> {
    let xml = client
        .get("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch NeoForge metadata: {e}"))?
        .error_for_status()
        .map_err(|e| format!("NeoForge metadata HTTP error: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read NeoForge metadata: {e}"))?;

    parse_maven_versions(&xml)
        .into_iter()
        .rev()
        .find(|v| neoforge_to_mc(v).as_deref() == Some(mc))
        .ok_or_else(|| format!("No NeoForge builds found for Minecraft {mc}"))
}

fn emit_progress(app: &AppHandle, progress: InstallProgress) {
    crate::progress::record(progress.clone());
    let _ = app.emit("install-progress", progress);
}

pub async fn install_server(
    app: AppHandle,
    instance_id: String,
    server_type: ServerType,
    version: String,
    path: String,
    eula_accepted: bool,
) -> Result<String, String> {
    if !eula_accepted {
        return Err("EULA must be accepted before install".into());
    }

    let dir = PathBuf::from(&path);
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create server directory: {e}"))?;

    emit_progress(
        &app,
        InstallProgress {
            instance_id: instance_id.clone(),
            stage: "resolving".into(),
            percent: Some(0.0),
            message: format!("Resolving {} {} download...", server_type.as_str(), version),
        },
    );

    let jar_file = match server_type {
        ServerType::Vanilla | ServerType::Paper => {
            install_simple_jar(&app, &instance_id, &server_type, &version, &dir).await?
        }
        ServerType::Fabric => install_fabric_family(&app, &instance_id, &version, &dir, false).await?,
        ServerType::Quilt => install_fabric_family(&app, &instance_id, &version, &dir, true).await?,
        ServerType::Forge => install_mod_loader_installer(&app, &instance_id, &version, &dir, false).await?,
        ServerType::NeoForge => {
            install_mod_loader_installer(&app, &instance_id, &version, &dir, true).await?
        }
    };

    emit_progress(
        &app,
        InstallProgress {
            instance_id: instance_id.clone(),
            stage: "eula".into(),
            percent: Some(95.0),
            message: "Writing eula.txt...".into(),
        },
    );

    fs::write(dir.join("eula.txt"), "eula=true\n")
        .map_err(|e| format!("Failed to write eula.txt: {e}"))?;

    let props = dir.join("server.properties");
    if !props.exists() {
        let _ = fs::write(
            &props,
            "motd=Managed by MC Server Manager\nonline-mode=true\nmax-players=20\n",
        );
    }

    emit_progress(
        &app,
        InstallProgress {
            instance_id,
            stage: "done".into(),
            percent: Some(100.0),
            message: "Install complete".into(),
        },
    );

    Ok(jar_file)
}

async fn install_simple_jar(
    app: &AppHandle,
    instance_id: &str,
    server_type: &ServerType,
    version: &str,
    dir: &Path,
) -> Result<String, String> {
    let (url, filename) = resolve_vanilla_or_paper_url(server_type, version).await?;
    let jar_path = dir.join(&filename);
    emit_progress(
        app,
        InstallProgress {
            instance_id: instance_id.to_string(),
            stage: "downloading".into(),
            percent: Some(5.0),
            message: format!("Downloading {filename}..."),
        },
    );
    download_file(app, instance_id, &url, &jar_path).await?;
    Ok(filename)
}

async fn resolve_vanilla_or_paper_url(
    server_type: &ServerType,
    version: &str,
) -> Result<(String, String), String> {
    let client = client()?;
    match server_type {
        ServerType::Vanilla => {
            let manifest: MojangManifest = client
                .get("https://launchermeta.mojang.com/mc/game/version_manifest_v2.json")
                .send()
                .await
                .map_err(|e| format!("Failed to fetch Mojang manifest: {e}"))?
                .error_for_status()
                .map_err(|e| format!("Mojang manifest HTTP error: {e}"))?
                .json()
                .await
                .map_err(|e| format!("Failed to parse Mojang manifest: {e}"))?;

            let entry = manifest
                .versions
                .into_iter()
                .find(|v| v.id == version)
                .ok_or_else(|| format!("Vanilla version not found: {version}"))?;

            let detail: MojangVersionDetail = client
                .get(&entry.url)
                .send()
                .await
                .map_err(|e| format!("Failed to fetch version detail: {e}"))?
                .error_for_status()
                .map_err(|e| format!("Version detail HTTP error: {e}"))?
                .json()
                .await
                .map_err(|e| format!("Failed to parse version detail: {e}"))?;

            Ok((detail.downloads.server.url, "server.jar".to_string()))
        }
        ServerType::Paper => {
            let version_info: PaperVersion = client
                .get(format!(
                    "https://api.papermc.io/v2/projects/paper/versions/{version}"
                ))
                .send()
                .await
                .map_err(|e| format!("Failed to fetch Paper version: {e}"))?
                .error_for_status()
                .map_err(|e| format!("Paper version HTTP error: {e}"))?
                .json()
                .await
                .map_err(|e| format!("Failed to parse Paper version: {e}"))?;

            let build = version_info
                .builds
                .last()
                .copied()
                .ok_or_else(|| format!("No Paper builds for version {version}"))?;

            let build_info: PaperBuild = client
                .get(format!(
                    "https://api.papermc.io/v2/projects/paper/versions/{version}/builds/{build}"
                ))
                .send()
                .await
                .map_err(|e| format!("Failed to fetch Paper build: {e}"))?
                .error_for_status()
                .map_err(|e| format!("Paper build HTTP error: {e}"))?
                .json()
                .await
                .map_err(|e| format!("Failed to parse Paper build: {e}"))?;

            let name = build_info.downloads.application.name;
            let url = format!(
                "https://api.papermc.io/v2/projects/paper/versions/{version}/builds/{build}/downloads/{name}"
            );
            Ok((url, "server.jar".to_string()))
        }
        _ => Err("Not a simple jar server type".into()),
    }
}

async fn install_fabric_family(
    app: &AppHandle,
    instance_id: &str,
    game_version: &str,
    dir: &Path,
    quilt: bool,
) -> Result<String, String> {
    let client = client()?;
    let (loader, installer, url, label) = if quilt {
        let loader = latest_quilt_loader(&client).await?;
        let installer = latest_quilt_installer(&client).await?;
        let url = format!(
            "https://meta.quiltmc.org/v3/versions/loader/{game_version}/{loader}/{installer}/server/jar"
        );
        (loader, installer, url, "Quilt")
    } else {
        let loader = latest_fabric_loader(&client).await?;
        let installer = latest_fabric_installer(&client).await?;
        let url = format!(
            "https://meta.fabricmc.net/v2/versions/loader/{game_version}/{loader}/{installer}/server/jar"
        );
        (loader, installer, url, "Fabric")
    };

    emit_progress(
        app,
        InstallProgress {
            instance_id: instance_id.to_string(),
            stage: "downloading".into(),
            percent: Some(5.0),
            message: format!("Downloading {label} server (loader {loader}, installer {installer})..."),
        },
    );

    let jar_name = "server.jar".to_string();
    download_file(app, instance_id, &url, &dir.join(&jar_name)).await?;
    Ok(jar_name)
}

async fn install_mod_loader_installer(
    app: &AppHandle,
    instance_id: &str,
    mc_version: &str,
    dir: &Path,
    neoforge: bool,
) -> Result<String, String> {
    let client = client()?;
    let (installer_url, installer_name, label) = if neoforge {
        let nf = latest_neoforge_for_mc(&client, mc_version).await?;
        let url = format!(
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/{nf}/neoforge-{nf}-installer.jar"
        );
        (url, format!("neoforge-{nf}-installer.jar"), format!("NeoForge {nf}"))
    } else {
        let forge = latest_forge_for_mc(&client, mc_version).await?;
        let url = format!(
            "https://maven.minecraftforge.net/net/minecraftforge/forge/{forge}/forge-{forge}-installer.jar"
        );
        (url, format!("forge-{forge}-installer.jar"), format!("Forge {forge}"))
    };

    let installer_path = dir.join(&installer_name);
    emit_progress(
        app,
        InstallProgress {
            instance_id: instance_id.to_string(),
            stage: "downloading".into(),
            percent: Some(5.0),
            message: format!("Downloading {label} installer..."),
        },
    );
    download_file(app, instance_id, &installer_url, &installer_path).await?;

    emit_progress(
        app,
        InstallProgress {
            instance_id: instance_id.to_string(),
            stage: "installing".into(),
            percent: Some(70.0),
            message: format!("Running {label} installer (this may take a while)..."),
        },
    );

    run_installer(&installer_path, dir).await?;
    let _ = fs::remove_file(&installer_path);
    let _ = fs::remove_file(dir.join(format!("{installer_name}.log")));
    // Forge/NeoForge leave installer logs sometimes named differently
    let _ = fs::remove_file(dir.join("installer.log"));
    ensure_unix_launch_scripts_executable(dir);

    Ok(detect_modloader_launch_file(dir)?)
}

fn ensure_unix_launch_scripts_executable(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for name in ["run.sh", "gradlew"] {
            let script = dir.join(name);
            if !script.is_file() {
                continue;
            }
            if let Ok(meta) = fs::metadata(&script) {
                let mut perms = meta.permissions();
                perms.set_mode(perms.mode() | 0o755);
                let _ = fs::set_permissions(&script, perms);
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
}

async fn run_installer(installer: &Path, dir: &Path) -> Result<(), String> {
    let java = detect_java()
        .path
        .ok_or_else(|| "Java was not found. Install a JDK before installing Forge/NeoForge.".to_string())?;

    let installer = installer.to_path_buf();
    let dir = dir.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let output = Command::new(&java)
            .current_dir(&dir)
            .arg("-jar")
            .arg(&installer)
            .arg("--installServer")
            .output()
            .map_err(|e| format!("Failed to run installer: {e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(format!(
                "Installer failed (code {:?}):\n{stdout}\n{stderr}",
                output.status.code()
            ));
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Installer task failed: {e}"))?
}

pub fn detect_modloader_launch_file(dir: &Path) -> Result<String, String> {
    #[cfg(windows)]
    {
        if dir.join("run.bat").is_file() {
            return Ok("run.bat".into());
        }
    }
    #[cfg(not(windows))]
    {
        if dir.join("run.sh").is_file() {
            return Ok("run.sh".into());
        }
    }

    // Fallback: shim / universal jars
    if let Ok(entries) = fs::read_dir(dir) {
        let mut jars: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                let lower = name.to_ascii_lowercase();
                if lower.ends_with(".jar")
                    && (lower.contains("forge") || lower.contains("neoforge"))
                    && !lower.contains("installer")
                {
                    Some(name)
                } else {
                    None
                }
            })
            .collect();
        jars.sort();
        if let Some(jar) = jars.into_iter().next() {
            return Ok(jar);
        }
    }

    Err("Installer finished but no run script or Forge/NeoForge jar was found".into())
}

async fn download_file(
    app: &AppHandle,
    instance_id: &str,
    url: &str,
    dest: &Path,
) -> Result<(), String> {
    let client = client()?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download request failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Download HTTP error: {e}"))?;

    let total = response.content_length().unwrap_or(0);
    let mut stream = response.bytes_stream();
    let mut file =
        File::create(dest).map_err(|e| format!("Failed to create {}: {e}", dest.display()))?;
    let mut downloaded: u64 = 0;

    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Download stream error: {e}"))?;
        file.write_all(&chunk)
            .map_err(|e| format!("Failed writing download: {e}"))?;
        downloaded += chunk.len() as u64;

        let percent = if total > 0 {
            Some((downloaded as f64 / total as f64) * 65.0 + 5.0)
        } else {
            None
        };

        emit_progress(
            app,
            InstallProgress {
                instance_id: instance_id.to_string(),
                stage: "downloading".into(),
                percent,
                message: if total > 0 {
                    format!(
                        "Downloading... {:.1} / {:.1} MB",
                        downloaded as f64 / 1_048_576.0,
                        total as f64 / 1_048_576.0
                    )
                } else {
                    format!(
                        "Downloading... {:.1} MB",
                        downloaded as f64 / 1_048_576.0
                    )
                },
            },
        );
    }

    Ok(())
}
