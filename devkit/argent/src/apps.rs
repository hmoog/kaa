//! The compiled apps of the controllers in use, each read once.

use std::{
    collections::BTreeMap,
    sync::{Mutex, OnceLock, PoisonError},
};

use argent_runtime::Artifact;

use crate::Result;

/// The compiled app of the actor `actor`: read from `json`, the artifact its crate ships, the first
/// time it is asked for, and kept for as long as the program runs.
pub(crate) fn app(actor: &'static str, json: &str) -> Result<&'static Artifact> {
    static APPS: OnceLock<Mutex<BTreeMap<&'static str, &'static Artifact>>> = OnceLock::new();
    let apps = APPS.get_or_init(|| Mutex::new(BTreeMap::new()));
    let mut apps = apps.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(app) = apps.get(actor) {
        return Ok(*app);
    }
    let app: &'static Artifact = Box::leak(Box::new(serde_json::from_str(json)?));
    apps.insert(actor, app);
    Ok(app)
}
