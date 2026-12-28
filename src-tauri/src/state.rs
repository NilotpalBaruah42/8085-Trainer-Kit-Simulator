//! Application state shared by all Tauri commands.

use serde_json::{json, Value};

use crate::exam::exam_manager::ExamManager;
use crate::trainer::keypad::keypad_payload;
use crate::trainer::operations::Trainer;

/// Owns the single trainer kit and its examination session for the app window.
pub struct AppSession {
    pub exam: ExamManager,
}

impl Default for AppSession {
    fn default() -> Self {
        Self::new()
    }
}

impl AppSession {
    pub fn new() -> Self {
        Self {
            exam: ExamManager::new(Trainer::new()),
        }
    }

    pub fn init_payload(&mut self) -> Value {
        let state = self.exam.trainer.state_dict();
        let exam = self.exam.state();
        json!({
            "type": "init",
            "state": state,
            "exam": exam,
            "keypad": keypad_payload(),
        })
    }
}
