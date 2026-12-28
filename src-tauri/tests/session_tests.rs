//! Session message handling tests (replaces the old WebSocket tests).

mod common;

use common::press;
use serde_json::{json, Value};
use trainer8085_lib::session::{handle_json, handle_message, ClientMessage};
use trainer8085_lib::state::AppSession;

fn key(session: &mut AppSession, key: &str) -> Value {
    handle_message(session, ClientMessage::Key { key: json!(key) }).unwrap()
}

fn panel(session: &mut AppSession, action: &str) -> Value {
    handle_message(
        session,
        ClientMessage::Panel {
            action: action.to_string(),
            hz: Value::Null,
            source: Value::Null,
            origin: Value::Null,
        },
    )
    .unwrap()
}

fn panel_set_clock(session: &mut AppSession, hz: i64) -> Result<Value, String> {
    handle_message(
        session,
        ClientMessage::Panel {
            action: "set_clock".to_string(),
            hz: json!(hz),
            source: Value::Null,
            origin: Value::Null,
        },
    )
}

fn panel_load_asm(session: &mut AppSession, source: &str) -> Result<Value, String> {
    handle_message(
        session,
        ClientMessage::Panel {
            action: "load_asm".to_string(),
            hz: Value::Null,
            source: json!(source),
            origin: Value::Null,
        },
    )
}

fn exam_start(session: &mut AppSession) -> Value {
    handle_message(session, ClientMessage::ExamStart).unwrap()
}

fn exam_submit(session: &mut AppSession) -> Value {
    handle_message(session, ClientMessage::ExamSubmit).unwrap()
}

fn exam_goto(session: &mut AppSession, index: Value) -> Result<Value, String> {
    handle_message(session, ClientMessage::ExamGoto { index })
}

fn exam_exit(session: &mut AppSession) -> Value {
    handle_message(session, ClientMessage::ExamExit).unwrap()
}

// ---------------------------------------------------------------------------
// Direct session handler tests
// ---------------------------------------------------------------------------
#[test]
fn session_exam_mode_blocks_every_debug_message_but_allows_keys() {
    let mut session = AppSession::new();
    let response = exam_start(&mut session);
    assert_eq!(response["type"], "exam");
    assert_eq!(response["exam"]["active"], true);
    assert!(response["state"].get("registers").is_none());
    assert!(response["state"].get("memory").is_none());
    assert_eq!(response["state"]["exam_active"], true);

    let blocked: Vec<ClientMessage> = vec![
        ClientMessage::Panel {
            action: "initialize".into(),
            hz: Value::Null,
            source: Value::Null,
            origin: Value::Null,
        },
        ClientMessage::Panel {
            action: "reset".into(),
            hz: Value::Null,
            source: Value::Null,
            origin: Value::Null,
        },
        ClientMessage::Panel {
            action: "run".into(),
            hz: Value::Null,
            source: Value::Null,
            origin: Value::Null,
        },
        ClientMessage::Panel {
            action: "step".into(),
            hz: Value::Null,
            source: Value::Null,
            origin: Value::Null,
        },
        ClientMessage::Panel {
            action: "halt".into(),
            hz: Value::Null,
            source: Value::Null,
            origin: Value::Null,
        },
        ClientMessage::Panel {
            action: "set_clock".into(),
            hz: json!(6_144_000),
            source: Value::Null,
            origin: Value::Null,
        },
        ClientMessage::Panel {
            action: "load_asm".into(),
            hz: Value::Null,
            source: json!("HLT"),
            origin: Value::Null,
        },
        ClientMessage::SetMemoryBase {
            base: json!(0x2000),
        },
    ];
    for message in blocked {
        assert!(handle_message(&mut session, message).is_err());
    }

    // Physical keypad keys are accepted and the exam state comes back with each key.
    let response = key(&mut session, "rel");
    assert_eq!(response["type"], "state");
    assert_eq!(response["state"]["state"], "exmem_addr");
    assert_eq!(response["exam"]["active"], true);
    assert!(response["state"].get("registers").is_none());

    // SHIFT messages work while the question is answerable.
    let response = handle_message(&mut session, ClientMessage::Shift { down: true }).unwrap();
    assert_eq!(response["state"]["shift"], true);
    let response = handle_message(&mut session, ClientMessage::Shift { down: false }).unwrap();
    assert_eq!(response["state"]["shift"], false);
}

#[test]
fn session_rejects_keys_after_submission_until_next_question() {
    let mut session = AppSession::new();
    exam_start(&mut session);
    let response = exam_submit(&mut session);
    assert_eq!(response["exam"]["current"]["status"], "submitted");
    assert_eq!(response["exam"]["keypad_locked"], true);
    // A key now returns an exam message with an error and does not change hardware.
    let response = key(&mut session, "rel");
    assert_eq!(response["type"], "exam");
    assert!(response.get("error").is_some());
    assert_eq!(response["state"]["state"], "ready");
    // Moving to the next question unlocks the keypad.
    let response = exam_goto(&mut session, json!(1)).unwrap();
    assert_eq!(response["exam"]["current"]["number"], 2);
    let response = key(&mut session, "rel");
    assert_eq!(response["type"], "state");
    assert_eq!(response["state"]["state"], "exmem_addr");
}

#[test]
fn session_unknown_messages_and_bad_keys_return_errors() {
    let mut session = AppSession::new();
    assert!(handle_message(
        &mut session,
        ClientMessage::Key {
            key: json!("not-a-key")
        }
    )
    .is_err());
    assert!(handle_message(&mut session, ClientMessage::Key { key: Value::Null }).is_err());
    assert!(handle_message(
        &mut session,
        ClientMessage::Panel {
            action: "delete_everything".into(),
            hz: Value::Null,
            source: Value::Null,
            origin: Value::Null,
        }
    )
    .is_err());
    assert!(handle_message(
        &mut session,
        ClientMessage::SetMemoryBase {
            base: json!("x")
        }
    )
    .is_err());
    assert!(exam_goto(&mut session, json!(99)).is_err());
    assert!(handle_message(&mut session, ClientMessage::ExamSubmit).is_err());
}

#[test]
fn session_ping_and_exit_flow() {
    let mut session = AppSession::new();
    let pong = handle_message(&mut session, ClientMessage::Ping).unwrap();
    assert_eq!(pong, json!({"type": "pong"}));
    exam_start(&mut session);
    let response = exam_exit(&mut session);
    assert_eq!(response["type"], "exam_exit");
    assert_eq!(response["exam"]["active"], false);
    assert!(response["state"].get("registers").is_some());
    assert!(response["state"].get("memory").is_some());
    // Normal debug controls return after the exam.
    let response = panel_set_clock(&mut session, 1_000_000).unwrap();
    assert_eq!(response["state"]["clock_hz"], 1_000_000);
}

#[test]
fn session_full_trainer_and_exam_flow() {
    let mut session = AppSession::new();
    let init = session.init_payload();
    assert_eq!(init["type"], "init");
    assert_eq!(init["keypad"]["rows"].as_array().unwrap().len(), 4);
    assert!(init["keypad"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|row| row.as_array().unwrap().len() == 7));
    assert_eq!(init["state"]["display_text"], "C 08");
    assert_eq!(init["state"]["registers"]["SP"], 0xFFFF);
    assert_eq!(init["exam"]["active"], false);

    // Trainer: REL = EXMEM, then keys arrive in order.
    let response = key(&mut session, "rel");
    assert_eq!(response["type"], "state");
    assert_eq!(response["state"]["state"], "exmem_addr");
    let display: String = response["state"]["display"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    assert_eq!(display, "------");

    // Load assembly through the panel and run it from the front panel.
    let source = "ORG 2000H\nLXI H, 2050H\nMOV A, M\nHLT\nORG 2050H\nDB 77H\n";
    let response = panel_load_asm(&mut session, source).unwrap();
    assert_eq!(response["type"], "assembled");
    assert_eq!(response["ok"], true);
    assert_eq!(response["state"]["registers"]["PC"], 0x2000);
    assert_eq!(response["state"]["memory"]["rows"][0]["addr"], 0x1FF0);

    let response = panel(&mut session, "run");
    assert_eq!(response["state"]["state"], "halted");
    assert_eq!(response["state"]["registers"]["A"], 0x77);
    assert_eq!(response["state"]["last_instruction"], "HLT");

    let response = panel_set_clock(&mut session, 6_144_000).unwrap();
    assert_eq!(response["state"]["clock_hz"], 6_144_000);

    let response = handle_message(
        &mut session,
        ClientMessage::SetMemoryBase {
            base: json!(0x2048),
        },
    )
    .unwrap();
    assert_eq!(response["state"]["memory"]["base"], 0x2048);

    // Unknown key -> error.
    assert!(handle_message(
        &mut session,
        ClientMessage::Key {
            key: json!("no-such-key")
        }
    )
    .is_err());

    // Start the exam: debug messages must be refused.
    let response = exam_start(&mut session);
    assert_eq!(response["type"], "exam");
    assert_eq!(response["exam"]["active"], true);
    assert!(response["state"].get("registers").is_none());
    assert!(response["state"].get("memory").is_none());
    assert!(response["exam"]["current"].get("expected").is_none());

    assert!(panel_set_clock(&mut session, 500_000).is_err());
    assert!(panel_load_asm(&mut session, "HLT").is_err());
    assert!(handle_message(
        &mut session,
        ClientMessage::SetMemoryBase {
            base: json!(0x2000)
        }
    )
    .is_err());

    // Keys still work in Exam Mode; submit untouched question -> 0 marks.
    let response = key(&mut session, "rel");
    assert_eq!(response["type"], "state");
    assert_eq!(response["state"]["state"], "exmem_addr");
    assert_eq!(response["exam"]["current"]["status"], "unanswered");

    let response = exam_submit(&mut session);
    assert_eq!(response["type"], "exam");
    assert_eq!(response["exam"]["current"]["status"], "submitted");
    assert_eq!(response["exam"]["current"]["result"]["score"], 0);
    assert_eq!(response["exam"]["current"]["result"]["total"], 4);
    assert_eq!(response["exam"]["keypad_locked"], true);

    // Keypad is locked until moving to the next question.
    let locked = key(&mut session, "memc");
    assert_eq!(locked["type"], "exam");
    assert!(locked.get("error").is_some());

    let response = exam_goto(&mut session, json!(1)).unwrap();
    assert_eq!(response["exam"]["current"]["number"], 2);
    let response = key(&mut session, "rel");
    assert_eq!(response["type"], "state");
    assert_eq!(response["state"]["state"], "exmem_addr");

    // Exit exam and confirm the trainer controls are available again.
    let response = exam_exit(&mut session);
    assert_eq!(response["type"], "exam_exit");
    assert_eq!(response["exam"]["active"], false);
    assert_eq!(response["summary"]["score"], 0);
    assert!(response["state"].get("registers").is_some());
    let response = panel_set_clock(&mut session, 1_000_000).unwrap();
    assert_eq!(response["type"], "state");
    assert_eq!(response["state"]["clock_hz"], 1_000_000);

    let pong = handle_message(&mut session, ClientMessage::Ping).unwrap();
    assert_eq!(pong, json!({"type": "pong"}));
}

#[test]
fn session_selection_of_display_states_and_raw_dispatch() {
    let mut session = AppSession::new();
    let response = handle_json(&mut session, &json!({"type": "key", "key": "rel"})).unwrap();
    assert_eq!(response["state"]["state"], "exmem_addr");
    let mut last = Value::Null;
    for digit in ["2", "0", "0"] {
        last = handle_json(&mut session, &json!({"type": "key", "key": digit})).unwrap();
    }
    assert_eq!(last["state"]["display_text"], "200- --");
    // Bad JSON shapes are rejected cleanly.
    assert!(handle_json(&mut session, &json!({"type": "nope"})).is_err());
    assert!(handle_json(&mut session, &json!("not an object")).is_err());
}

#[test]
fn sessions_are_isolated() {
    let mut first = AppSession::new();
    let mut second = AppSession::new();
    let source = "ORG 2000H\nLXI H, 2050H\nMOV A, M\nHLT\nORG 2050H\nDB 77H\n";
    assert_eq!(panel_load_asm(&mut first, source).unwrap()["ok"], true);
    let run_a = panel(&mut first, "run");
    assert_eq!(run_a["state"]["registers"]["A"], 0x77);

    // Second session still has a clean CPU, memory and display.
    let b_state = key(&mut second, "rel");
    assert_eq!(b_state["state"]["state"], "exmem_addr");
    assert_eq!(b_state["state"]["registers"]["A"], 0x00);
    assert_eq!(b_state["state"]["registers"]["PC"], 0x0000);
    assert_eq!(b_state["state"]["registers"]["SP"], 0xFFFF);
    assert_eq!(b_state["state"]["memory"]["rows"][0]["addr"], 0);
    assert_eq!(
        b_state["state"]["memory"]["rows"][0]["bytes"],
        json!([0, 0, 0, 0, 0, 0, 0, 0])
    );
    assert_eq!(b_state["state"]["display_text"], "---- --");

    // Second writes 99H to the same address. First keeps 77H.
    assert_eq!(
        panel_load_asm(&mut second, "ORG 2050H\nDB 99H\n").unwrap()["ok"],
        true
    );
    let a_reset = panel(&mut first, "reset");
    assert_eq!(a_reset["state"]["state"], "ready");
    let b_reset = panel(&mut second, "reset");

    let byte_at = |state: &Value, addr: u16| -> u8 {
        for row in state["memory"]["rows"].as_array().unwrap() {
            let start = row["addr"].as_u64().unwrap() as u16;
            if start <= addr && addr < start + 8 {
                return row["bytes"][(addr - start) as usize].as_u64().unwrap() as u8;
            }
        }
        panic!("address not in window");
    };
    assert_eq!(byte_at(&a_reset["state"], 0x2050), 0x77);
    assert_eq!(byte_at(&b_reset["state"], 0x2050), 0x99);
    assert_eq!(a_reset["state"]["memory"]["base"], 0x1FF0);
    assert_eq!(byte_at(&a_reset["state"], 0x2000), 0x21);
    assert_eq!(b_reset["state"]["memory"]["base"], 0x2040);

    // First session's exam is separate from the second.
    assert_eq!(exam_start(&mut first)["exam"]["active"], true);
    let pong = handle_message(&mut second, ClientMessage::Ping).unwrap();
    assert_eq!(pong, json!({"type": "pong"}));
    let b_reset = panel(&mut second, "initialize");
    assert_eq!(b_reset["type"], "state");
    assert!(b_reset["state"].get("registers").is_some());
    assert_eq!(exam_exit(&mut first)["type"], "exam_exit");
    let _ = press(&mut first.exam.trainer, &["reset"]);
}
