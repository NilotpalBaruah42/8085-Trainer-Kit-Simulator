//! Tauri command layer.
//!
//! The frontend calls these typed commands instead of the old WebSocket.
//! Every command returns the full structured state, so one call per user
//! action is enough.

use std::sync::Mutex;

use serde_json::{json, Value};
use tauri::State;

use crate::session::{handle_message, handle_json, ClientMessage};
use crate::state::AppSession;
use crate::trainer::examples::examples_json;

type SharedState<'a> = State<'a, Mutex<AppSession>>;

fn with_session<F>(state: &SharedState<'_>, handler: F) -> Result<Value, String>
where
    F: FnOnce(&mut AppSession) -> Result<Value, String>,
{
    let mut guard = state
        .lock()
        .map_err(|_| "Simulator state is unavailable.".to_string())?;
    handler(&mut guard)
}

/// Initialize the trainer and return the first state, exam and keypad layout.
#[tauri::command]
pub fn init_app(state: SharedState<'_>) -> Result<Value, String> {
    with_session(&state, |session| Ok(session.init_payload()))
}

/// Read the current display, register, memory and exam state.
#[tauri::command]
pub fn get_state(state: SharedState<'_>) -> Result<Value, String> {
    with_session(&state, |session| {
        let state_value = session.exam.trainer.state_dict();
        let exam = session.exam.state();
        Ok(json!({"type": "state", "state": state_value, "exam": exam}))
    })
}

/// Liveness check.
#[tauri::command]
pub fn ping() -> Value {
    json!({"type": "pong"})
}

/// Press one key on the physical keypad.
#[tauri::command]
pub fn press_key(key: String, state: SharedState<'_>) -> Result<Value, String> {
    with_session(&state, |session| {
        handle_message(session, ClientMessage::Key { key: json!(key) })
    })
}

/// Physical keyboard SHIFT key down/up.
#[tauri::command]
pub fn set_shift(down: bool, state: SharedState<'_>) -> Result<Value, String> {
    with_session(&state, |session| handle_message(session, ClientMessage::Shift { down }))
}

/// Scroll the memory window to a new base address.
#[tauri::command]
pub fn set_memory_base(base: Value, state: SharedState<'_>) -> Result<Value, String> {
    with_session(&state, |session| {
        handle_message(session, ClientMessage::SetMemoryBase { base })
    })
}

/// Trainer Kit front-panel action: reset, initialize, run, step, halt,
/// set_clock or load_asm.
#[tauri::command]
pub fn panel_action(
    action: String,
    hz: Option<Value>,
    source: Option<Value>,
    origin: Option<Value>,
    state: SharedState<'_>,
) -> Result<Value, String> {
    with_session(&state, |session| {
        handle_message(
            session,
            ClientMessage::Panel {
                action,
                hz: hz.unwrap_or(Value::Null),
                source: source.unwrap_or(Value::Null),
                origin: origin.unwrap_or(Value::Null),
            },
        )
    })
}

/// Start an examination (silently, from the UI point of view).
#[tauri::command]
pub fn exam_start(state: SharedState<'_>) -> Result<Value, String> {
    with_session(&state, |session| handle_message(session, ClientMessage::ExamStart))
}

/// Load a question by index.
#[tauri::command]
pub fn exam_goto(index: Value, state: SharedState<'_>) -> Result<Value, String> {
    with_session(&state, |session| handle_message(session, ClientMessage::ExamGoto { index }))
}

/// Submit the current question and mark it from the live CPU/memory state.
#[tauri::command]
pub fn exam_submit(state: SharedState<'_>) -> Result<Value, String> {
    with_session(&state, |session| handle_message(session, ClientMessage::ExamSubmit))
}

/// Refresh exam state (used when the hidden timer expires).
#[tauri::command]
pub fn exam_status(state: SharedState<'_>) -> Result<Value, String> {
    with_session(&state, |session| handle_message(session, ClientMessage::ExamStatus))
}

/// Leave Exam Mode and return to the Trainer Kit.
#[tauri::command]
pub fn exam_exit(state: SharedState<'_>) -> Result<Value, String> {
    with_session(&state, |session| handle_message(session, ClientMessage::ExamExit))
}

/// Raw typed dispatch for any client message (single-call alternative).
#[tauri::command]
pub fn dispatch(message: Value, state: SharedState<'_>) -> Result<Value, String> {
    with_session(&state, |session| handle_json(session, &message))
}

/// Ready-to-run assembly examples (same data as the old /api/examples route).
#[tauri::command]
pub fn get_examples() -> Value {
    examples_json()
}
