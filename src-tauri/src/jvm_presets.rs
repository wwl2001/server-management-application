use crate::models::{JvmPreset, ServerType};

pub fn presets_for(server_type: &ServerType) -> Vec<JvmPreset> {
    let all = all_presets();
    let key = server_type.as_str();
    all.into_iter()
        .filter(|p| p.recommended_for.iter().any(|t| t == key || t == "all"))
        .collect()
}

fn all_presets() -> Vec<JvmPreset> {
    vec![
        JvmPreset {
            id: "basic".into(),
            name: "Basic".into(),
            description: "Only memory flags (-Xms/-Xmx). Good default for most servers.".into(),
            equal_memory: false,
            jvm_extra: String::new(),
            recommended_for: vec!["all".into()],
        },
        JvmPreset {
            id: "aikar".into(),
            name: "Aikar's Flags".into(),
            description:
                "Popular Paper/Spigot GC tuning. Uses Xms=Xmx. Best with Java 17+ and 4GB+ RAM."
                    .into(),
            equal_memory: true,
            jvm_extra: AIKAR_FLAGS.into(),
            recommended_for: vec!["paper".into(), "vanilla".into()],
        },
        JvmPreset {
            id: "g1-modded".into(),
            name: "G1GC Modded".into(),
            description:
                "Balanced G1 settings for Fabric/Quilt/Forge/NeoForge modpacks."
                    .into(),
            equal_memory: false,
            jvm_extra: G1_MODDED_FLAGS.into(),
            recommended_for: vec![
                "fabric".into(),
                "quilt".into(),
                "forge".into(),
                "neoforge".into(),
                "paper".into(),
            ],
        },
        JvmPreset {
            id: "g1-performance".into(),
            name: "G1GC Performance".into(),
            description: "More aggressive G1 tuning for larger heaps (6GB+ recommended).".into(),
            equal_memory: true,
            jvm_extra: G1_PERF_FLAGS.into(),
            recommended_for: vec!["all".into()],
        },
    ]
}

const AIKAR_FLAGS: &str = "\
-XX:+UseG1GC
-XX:+ParallelRefProcEnabled
-XX:MaxGCPauseMillis=200
-XX:+UnlockExperimentalVMOptions
-XX:+DisableExplicitGC
-XX:+AlwaysPreTouch
-XX:G1NewSizePercent=30
-XX:G1MaxNewSizePercent=40
-XX:G1HeapRegionSize=8M
-XX:G1ReservePercent=20
-XX:G1HeapWastePercent=5
-XX:G1MixedGCCountTarget=4
-XX:InitiatingHeapOccupancyPercent=15
-XX:G1MixedGCLiveThresholdPercent=90
-XX:G1RSetUpdatingPauseTimePercent=5
-XX:SurvivorRatio=32
-XX:+PerfDisableSharedMem
-XX:MaxTenuringThreshold=1
-Dusing.aikars.flags=https://mcflags.emc.gs
-Daikars.new.flags=true";

const G1_MODDED_FLAGS: &str = "\
-XX:+UseG1GC
-XX:+ParallelRefProcEnabled
-XX:MaxGCPauseMillis=200
-XX:+UnlockExperimentalVMOptions
-XX:+DisableExplicitGC
-XX:+AlwaysPreTouch
-XX:G1NewSizePercent=20
-XX:G1MaxNewSizePercent=30
-XX:G1HeapRegionSize=8M
-XX:G1ReservePercent=20
-XX:G1HeapWastePercent=5
-XX:G1MixedGCCountTarget=4
-XX:InitiatingHeapOccupancyPercent=15
-XX:G1MixedGCLiveThresholdPercent=90
-XX:G1RSetUpdatingPauseTimePercent=5
-XX:SurvivorRatio=32
-XX:+PerfDisableSharedMem
-XX:MaxTenuringThreshold=1";

const G1_PERF_FLAGS: &str = "\
-XX:+UseG1GC
-XX:+ParallelRefProcEnabled
-XX:MaxGCPauseMillis=100
-XX:+UnlockExperimentalVMOptions
-XX:+DisableExplicitGC
-XX:+AlwaysPreTouch
-XX:G1NewSizePercent=40
-XX:G1MaxNewSizePercent=50
-XX:G1HeapRegionSize=16M
-XX:G1ReservePercent=15
-XX:G1HeapWastePercent=5
-XX:G1MixedGCCountTarget=4
-XX:InitiatingHeapOccupancyPercent=20
-XX:G1MixedGCLiveThresholdPercent=90
-XX:G1RSetUpdatingPauseTimePercent=5
-XX:SurvivorRatio=32
-XX:+PerfDisableSharedMem
-XX:MaxTenuringThreshold=1";
