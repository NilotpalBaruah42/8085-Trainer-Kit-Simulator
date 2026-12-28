//! Session message handling.
//!
//! This is the typed replacement for the old WebSocket message handler. Each
//! message is handled in arrival order and returns the new trainer state (and
//! exam state while an exam is active).

use serde::Deserialize;
use serde_json::{json, Value};

use crate::state::AppSession;
use crate::trainer::keypad::is_key;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Ping,
    Key {
        key: Value,
    },
    Shift {
        #[serde(default)]
        down: bool,
    },
    SetMemoryBase {
        #[serde(default)]
        base: Value,
    },
    Panel {
        #[serde(default)]
        action: String,
        #[serde(default)]
        hz: Value,
        #[serde(default)]
        source: Value,
        #[serde(default)]
        origin: Value,
    },
    ExamStart,
    ExamGoto {
        #[serde(default)]
        index: Value,
    },
    ExamSubmit,
    ExamStatus,
    ExamExit,
}

fn value_to_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                Some(value)
            } else {
                number.as_f64().filter(|v| v.is_finite()).map(|v| v as i64)
            }
        }
        Value::Bool(value) => Some(*value as i64),
        _ => None,
    }
}

fn state_message(session: &mut AppSession) -> Value {
    let exam_active = session.exam.active;
    let state = session.exam.trainer.state_dict();
    if exam_active {
        let exam = session.exam.state();
        json!({"type": "state", "state": state, "exam": exam})
    } else {
        json!({"type": "state", "state": state})
    }
}

fn exam_message(session: &mut AppSession) -> Value {
    let exam = session.exam.state();
    let state = session.exam.trainer.state_dict();
    json!({"type": "exam", "exam": exam, "state": state})
}

/// Process one typed message and return the response payload.
pub fn handle_message(session: &mut AppSession, msg: ClientMessage) -> Result<Value, String> {
    match msg {
        ClientMessage::Ping => Ok(json!({"type": "pong"})),

        // ------------------------------------------------------------- keys
        ClientMessage::Key { key } => {
            let key = match key.as_str() {
                Some(key) => key.to_string(),
                None => return Err("A key id is required.".to_string()),
            };
            if !is_key(&key) {
                return Err(format!("Unknown key: {key}"));
            }
            if session.exam.active && !session.exam.accepts_keypad() {
                let exam_state = session.exam.state();
                let finished = exam_state
                    .get("finished")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let state = session.exam.trainer.state_dict();
                let error = if finished {
                    "The examination is finished."
                } else {
                    "This question is submitted. Move to the next question to continue."
                };
                return Ok(json!({
                    "type": "exam",
                    "exam": exam_state,
                    "state": state,
                    "error": error,
                }));
            }
            session.exam.trainer.press_key(&key);
            Ok(state_message(session))
        }

        ClientMessage::Shift { down } => {
            if session.exam.active && down && !session.exam.accepts_keypad() {
                session.exam.trainer.set_shift_held(false);
                return Ok(state_message(session));
            }
            session.exam.trainer.set_shift_held(down);
            Ok(state_message(session))
        }

        // ---------------------------------------------------- trainer panels
        ClientMessage::SetMemoryBase { base } => {
            if session.exam.trainer.exam_active {
                return Err("Debug panels are disabled during an examination.".to_string());
            }
            let base = match &base {
                Value::Null => 0,
                value => match value_to_i64(value) {
                    Some(base) => base,
                    None => return Err("Memory base must be a number.".to_string()),
                },
            };
            let state = session.exam.trainer.set_memory_base(base);
            Ok(json!({"type": "state", "state": state}))
        }

        ClientMessage::Panel {
            action,
            hz,
            source,
            origin,
        } => {
            if session.exam.trainer.exam_active {
                return Err(
                    "Front-panel controls are disabled during an examination. Use the trainer keypad."
                        .to_string(),
                );
            }
            let action = action.to_ascii_lowercase();
            match action.as_str() {
                "reset" => Ok(json!({"type": "state", "state": session.exam.trainer.reset()})),
                "initialize" => Ok(json!({"type": "state", "state": session.exam.trainer.reset_all()})),
                "run" => {
                    let state = session.exam.trainer.run_from_pc()?;
                    Ok(json!({"type": "state", "state": state}))
                }
                "step" => {
                    let state = session.exam.trainer.step_from_pc()?;
                    Ok(json!({"type": "state", "state": state}))
                }
                "halt" => {
                    let state = session.exam.trainer.halt_cpu()?;
                    Ok(json!({"type": "state", "state": state}))
                }
                "set_clock" => {
                    let hz = value_to_i64(&hz)
                        .ok_or_else(|| "Clock frequency must be a number.".to_string())?;
                    let state = session.exam.trainer.set_clock(hz)?;
                    Ok(json!({"type": "state", "state": state}))
                }
                "load_asm" => {
                    let source = match source.as_str() {
                        Some(source) => source.to_string(),
                        None => return Err("Assembly source must be text.".to_string()),
                    };
                    let origin = value_to_i64(&origin).map(|v| (v & 0xFFFF) as u16).unwrap_or(0x2000);
                    let mut payload = session.exam.trainer.assemble_and_load(&source, origin)?;
                    if let Value::Object(map) = &mut payload {
                        map.insert("type".to_string(), json!("assembled"));
                    }
                    Ok(payload)
                }
                _ => Err(format!("Unknown panel action: {action}")),
            }
        }

        // ------------------------------------------------------------- exam
        ClientMessage::ExamStart => {
            session.exam.start_exam();
            let mut message = exam_message(session);
            if let Value::Object(map) = &mut message {
                map.insert("event".to_string(), json!("start"));
            }
            Ok(message)
        }
        ClientMessage::ExamGoto { index } => {
            let index = value_to_i64(&index).ok_or_else(|| "Invalid question number.".to_string())?;
            session.exam.goto(index)?;
            Ok(exam_message(session))
        }
        ClientMessage::ExamSubmit => {
            session.exam.submit_current()?;
            let mut message = exam_message(session);
            if let Value::Object(map) = &mut message {
                map.insert("event".to_string(), json!("submit"));
            }
            Ok(message)
        }
        ClientMessage::ExamStatus => {
            let _ = session.exam.state();
            Ok(exam_message(session))
        }
        ClientMessage::ExamExit => {
            let result = session.exam.exit_exam();
            let exam = session.exam.state();
            Ok(json!({
                "type": "exam_exit",
                "exam": exam,
                "summary": result["summary"],
                "was_finished": result["was_finished"],
                "state": result["state"],
            }))
        }
    }
}

/// Parse a raw JSON message into a typed message and handle it.
pub fn handle_json(session: &mut AppSession, message: &Value) -> Result<Value, String> {
    if !message.is_object() {
        return Err("Message must be a JSON object.".to_string());
    }
    let parsed: ClientMessage =
        serde_json::from_value(message.clone()).map_err(|_| "Invalid JSON message.".to_string())?;
    handle_message(session, parsed)
}
