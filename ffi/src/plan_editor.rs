//! The shared plan editor for native clients.

use std::sync::{Arc, Mutex};

use thermopro_core::plan_editor::Editor;

use crate::{MonitorError, failed};

#[derive(uniffi::Object)]
pub struct PlanEditor(Mutex<Editor>);

#[uniffi::export]
impl PlanEditor {
    #[uniffi::constructor]
    pub fn open(json: String) -> Result<Arc<Self>, MonitorError> {
        let editor = Editor::open(&json).map_err(failed)?;
        Ok(Arc::new(Self(Mutex::new(editor))))
    }

    pub fn snapshot(&self) -> Result<String, MonitorError> {
        let editor = self.0.lock().map_err(failed)?;
        serde_json::to_string(&editor.snapshot()).map_err(failed)
    }

    pub fn apply_edit(&self, json: String) -> Result<String, MonitorError> {
        let edit = serde_json::from_str(&json).map_err(failed)?;
        let mut editor = self.0.lock().map_err(failed)?;
        editor.apply(edit).map_err(failed)?;
        serde_json::to_string(&editor.snapshot()).map_err(failed)
    }

    pub fn undo(&self) -> Result<String, MonitorError> {
        let mut editor = self.0.lock().map_err(failed)?;
        editor.undo();
        serde_json::to_string(&editor.snapshot()).map_err(failed)
    }

    pub fn redo(&self) -> Result<String, MonitorError> {
        let mut editor = self.0.lock().map_err(failed)?;
        editor.redo();
        serde_json::to_string(&editor.snapshot()).map_err(failed)
    }

    pub fn config(&self) -> Result<String, MonitorError> {
        self.0.lock().map_err(failed)?.config().map_err(failed)
    }
}
