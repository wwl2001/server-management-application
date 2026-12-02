use crate::models::JavaInfo;
use std::process::Command;
use which::which;

pub fn detect_java() -> JavaInfo {
    let path = which("java")
        .ok()
        .map(|p| p.to_string_lossy().to_string())
        .or_else(find_common_java);

    let Some(java_path) = path else {
        return JavaInfo {
            found: false,
            path: None,
            version: None,
        };
    };

    let version = Command::new(&java_path)
        .arg("-version")
        .output()
        .ok()
        .and_then(|out| {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let stdout = String::from_utf8_lossy(&out.stdout);
            let text = if stderr.trim().is_empty() {
                stdout.to_string()
            } else {
                stderr.to_string()
            };
            text.lines().next().map(|l| l.trim().to_string())
        });

    JavaInfo {
        found: true,
        path: Some(java_path),
        version,
    }
}

fn find_common_java() -> Option<String> {
    #[cfg(windows)]
    {
        let candidates = [
            r"C:\Program Files\Java",
            r"C:\Program Files\Eclipse Adoptium",
            r"C:\Program Files\Microsoft",
            r"C:\Program Files\Amazon Corretto",
        ];
        for root in candidates {
            if let Ok(entries) = std::fs::read_dir(root) {
                for entry in entries.flatten() {
                    let java = entry.path().join("bin").join("java.exe");
                    if java.exists() {
                        return Some(java.to_string_lossy().to_string());
                    }
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = Command::new("/usr/libexec/java_home").output() {
            if out.status.success() {
                let home = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let java = format!("{home}/bin/java");
                if std::path::Path::new(&java).exists() {
                    return Some(java);
                }
            }
        }
        for root in [
            "/Library/Java/JavaVirtualMachines",
            "/Users/Shared/Java/JavaVirtualMachines",
        ] {
            if let Ok(entries) = std::fs::read_dir(root) {
                for entry in entries.flatten() {
                    let java = entry
                        .path()
                        .join("Contents")
                        .join("Home")
                        .join("bin")
                        .join("java");
                    if java.exists() {
                        return Some(java.to_string_lossy().to_string());
                    }
                }
            }
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for candidate in [
            "/usr/lib/jvm/default-java/bin/java",
            "/usr/lib/jvm/java-21-openjdk/bin/java",
            "/usr/lib/jvm/java-17-openjdk/bin/java",
        ] {
            if std::path::Path::new(candidate).exists() {
                return Some(candidate.to_string());
            }
        }
    }

    None
}
