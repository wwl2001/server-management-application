use crate::models::InstallProgress;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::OnceLock;

fn store() -> &'static Mutex<HashMap<String, InstallProgress>> {
    static STORE: OnceLock<Mutex<HashMap<String, InstallProgress>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn record(progress: InstallProgress) {
    store()
        .lock()
        .insert(progress.instance_id.clone(), progress);
}

pub fn get(instance_id: &str) -> Option<InstallProgress> {
    store().lock().get(instance_id).cloned()
}
