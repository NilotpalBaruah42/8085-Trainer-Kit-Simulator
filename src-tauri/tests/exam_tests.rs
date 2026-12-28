//! Examination workflow and evaluation tests.

mod common;

use common::{enter_bytes, press, s, type_hex};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use trainer8085_lib::cpu::CPU;
use trainer8085_lib::exam::evaluator::evaluate_question;
use trainer8085_lib::exam::exam_manager::ExamManager;
use trainer8085_lib::exam::question_bank::{self, Check, ExamQuestion, Target};
use trainer8085_lib::trainer::operations::Trainer;

fn find_keys(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                found.push(key.clone());
                find_keys(child, found);
            }
        }
        Value::Array(items) => {
            for item in items {
                find_keys(item, found);
            }
        }
        _ => {}
    }
}

fn apply_expected_state(trainer: &mut Trainer, question: &ExamQuestion) {
    for check in question.checks {
        match check.target {
            Target::Memory(address) => trainer.cpu.mem.write(address, check.expected as u8),
            Target::Register(name) => match name {
                "HL" => trainer.cpu.regs.set_hl(check.expected),
                "BC" | "DE" => {
                    let code = if name == "BC" { 0 } else { 1 };
                    trainer.cpu.regs.set_pair(code, check.expected);
                }
                other => {
                    trainer.cpu.regs.set_named(other, check.expected);
                }
            },
            Target::Flag(name) => set_flag(trainer, name, check.expected != 0),
        }
    }
}

fn set_flag(trainer: &mut Trainer, name: &str, value: bool) {
    let flags = &mut trainer.cpu.regs.flags;
    match name {
        "S" => flags.set_sign(value),
        "Z" => flags.set_zero(value),
        "AC" => flags.set_ac(value),
        "P" => flags.set_parity(value),
        "CY" => flags.set_cy(value),
        _ => panic!("unknown flag {name}"),
    }
}

fn check_target_text(check: &Check) -> String {
    match check.target {
        Target::Memory(address) => format!("Memory[{address:04X}H]"),
        Target::Register(name) => format!("Register {name}"),
        Target::Flag(name) => format!("Flag {name}"),
    }
}

// ---------------------------------------------------------------------------
// Question bank
// ---------------------------------------------------------------------------
#[test]
fn question_bank_marks_and_setup() {
    let questions = question_bank::questions();
    assert_eq!(questions.len(), 6);
    assert_eq!(question_bank::question_count(), 6);
    let marks: Vec<u32> = questions.iter().map(|q| q.marks()).collect();
    assert_eq!(marks, vec![4, 5, 4, 5, 5, 6]);
    assert_eq!(question_bank::total_marks(), 29);
    for question in questions {
        assert_eq!(question.marks(), question.checks.iter().map(|c| c.marks).sum::<u32>());
        assert!(!question.setup.is_empty(), "{}", question.id);
        for check in question.checks {
            if let Target::Memory(address) = check.target {
                for (setup_addr, setup_value) in question.setup {
                    if *setup_addr == address {
                        assert_ne!(*setup_value as u16, check.expected);
                    }
                }
            }
            let _ = check_target_text(check);
        }
        assert!(!question.setup_text().contains(question.id));
    }
}

// ---------------------------------------------------------------------------
// Evaluator
// ---------------------------------------------------------------------------
#[test]
fn evaluator_awards_zero_for_untouched_memory() {
    let mut cpu = CPU::default();
    let q1 = &question_bank::questions()[0];
    cpu.mem.write(0x2050, 0x49);
    cpu.mem.write(0x2051, 0x56);
    let result = evaluate_question(q1, &cpu);
    assert_eq!(result["score"], 0);
    assert_eq!(result["total"], 4);
    assert_eq!(result["status"], "incorrect");
    assert_eq!(result["correct"], false);
    assert_eq!(result["checks"].as_array().unwrap().len(), 2);
    assert!(result["checks"].as_array().unwrap().iter().all(|c| c["passed"] == false));
    assert_eq!(result["checks"][0]["actual"], "00H");
    assert_eq!(result["checks"][0]["expected"], "9FH");
}

#[test]
fn evaluator_partial_and_full_marks_from_actual_state() {
    let mut cpu = CPU::default();
    let q1 = &question_bank::questions()[0];
    cpu.mem.write(0x2052, 0x9F);
    cpu.regs.a = 0x00;
    let result = evaluate_question(q1, &cpu);
    assert_eq!(result["score"], 3);
    assert_eq!(result["status"], "partial");
    assert_eq!(result["correct"], false);
    assert_eq!(result["checks"][0]["passed"], true);
    assert_eq!(result["checks"][1]["passed"], false);
    cpu.regs.a = 0x9F;
    let result = evaluate_question(q1, &cpu);
    assert_eq!(result["score"], 4);
    assert_eq!(result["status"], "correct");
    assert_eq!(result["correct"], true);
    assert!(result["feedback"].as_str().unwrap().starts_with("Correct"));
}

#[test]
fn evaluator_register_pair_and_multi_byte_partial_marks() {
    let mut cpu = CPU::default();
    let q6 = &question_bank::questions()[5];
    cpu.mem.write(0x2070, 0x3F);
    cpu.mem.write(0x2071, 0x01);
    cpu.regs.set_hl(0x1234);
    let result = evaluate_question(q6, &cpu);
    assert_eq!(result["score"], 2);
    assert_eq!(result["total"], 6);
    assert_eq!(result["status"], "partial");
    let passed: Vec<bool> = result["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["passed"].as_bool().unwrap())
        .collect();
    assert_eq!(passed, vec![true, false, false]);
    cpu.mem.write(0x2071, 0x00);
    cpu.regs.set_hl(0x003F);
    let result = evaluate_question(q6, &cpu);
    assert_eq!(result["score"], 6);
    assert_eq!(result["correct"], true);
}

#[test]
fn evaluator_flag_check_and_wrong_carry() {
    let mut cpu = CPU::default();
    let q2 = &question_bank::questions()[1];
    cpu.mem.write(0x2052, 0x4D);
    cpu.regs.a = 0x4D;
    cpu.regs.flags.set_cy(true);
    let result = evaluate_question(q2, &cpu);
    assert_eq!(result["score"], 4);
    assert_eq!(result["total"], 5);
    assert_eq!(result["status"], "partial");
    assert_eq!(result["checks"][2]["target"], "Flag CY");
    assert_eq!(result["checks"][2]["actual"], "1");
    assert_eq!(result["checks"][2]["expected"], "0");
    cpu.regs.flags.set_cy(false);
    assert_eq!(evaluate_question(q2, &cpu)["score"], 5);
}

// ---------------------------------------------------------------------------
// Exam manager workflow
// ---------------------------------------------------------------------------
#[test]
fn exam_start_sanitises_state_and_prepares_question() {
    let mut manager = ExamManager::with_duration(Trainer::new(), 600.0);
    assert_eq!(manager.state()["active"], false);
    let state = manager.start_exam();
    assert_eq!(state["active"], true);
    assert_eq!(state["finished"], false);
    assert_eq!(state["current"]["number"], 1);
    assert_eq!(state["current"]["status"], "unanswered");
    assert!(state["current"].get("result").is_none());
    let mut keys = Vec::new();
    find_keys(&state, &mut keys);
    for forbidden in ["expected", "actual", "checks", "result", "feedback"] {
        assert!(!keys.iter().any(|k| k == forbidden), "forbidden key {forbidden}");
    }
    let raw = state.to_string();
    assert!(!raw.replace("49FH", "").contains("9FH"));
    assert!(manager.trainer.exam_active);
    assert_eq!(manager.trainer.cpu.mem.read(0x2050), 0x49);
    assert_eq!(manager.trainer.cpu.mem.read(0x2051), 0x56);
    assert_eq!(manager.trainer.cpu.mem.read(0x2000), 0x00);
    assert_eq!(manager.trainer.cpu.mem.read(0x2052), 0x00);
    assert_eq!(manager.trainer.display.summary, "C 08");
    assert_eq!(manager.trainer.cpu.regs.pc, 0);
    assert_eq!(state["total_marks"], 29);
    assert_eq!(state["score"], 0);
    assert_eq!(state["progress"]["answered"], 0);
    assert_eq!(state["progress"]["total"], 6);
    assert_eq!(state["questions"].as_array().unwrap().len(), 6);
    assert!(state["questions"]
        .as_array()
        .unwrap()
        .iter()
        .all(|q| q["status"] == "unanswered"));
    // Starting again while active does not reset the session.
    let again = manager.start_exam();
    assert_eq!(again["current"]["number"], 1);
    assert!(again["time_remaining"].as_i64().unwrap() <= 600);
}

#[test]
fn exam_q1_solved_through_physical_keypad_flow() {
    let mut manager = ExamManager::new(Trainer::new());
    manager.start_exam();
    let trainer = &mut manager.trainer;
    // MVI A,49H; ADI 56H; STA 2052H; HLT, entered entirely with trainer keys.
    enter_bytes(trainer, 0x2000, &[0x3E, 0x49, 0xC6, 0x56, 0x32, 0x52, 0x20, 0x76]);
    press(trainer, &["del"]);
    type_hex(trainer, "2000");
    press(trainer, &["fill"]);
    assert_eq!(trainer.state, "halted");
    assert_eq!(trainer.cpu.regs.a, 0x9F);
    assert_eq!(trainer.cpu.mem.read(0x2052), 0x9F);
    let state = manager.submit_current().unwrap();
    let current = &state["current"];
    assert_eq!(current["status"], "submitted");
    let result = &current["result"];
    assert_eq!(result["score"], 4);
    assert_eq!(result["total"], 4);
    assert_eq!(result["correct"], true);
    assert_eq!(state["score"], 4);
    assert_eq!(state["progress"]["answered"], 1);
    assert_eq!(state["progress"]["total"], 6);
    assert_eq!(state["finished"], false);
    assert_eq!(state["keypad_locked"], true);
    assert!(!manager.accepts_keypad());
    // Submitted feedback now exposes the check details.
    assert!(result["checks"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c.get("expected").is_some() && c.get("actual").is_some()));
    // A different key sequence cannot change the recorded result.
    manager.trainer.press_key("reset");
    let state = manager.submit_current().unwrap();
    assert_eq!(state["current"]["result"]["score"], 4);
    // Next question loads fresh hardware and new setup data.
    let state = manager.goto(1).unwrap();
    assert_eq!(state["current"]["number"], 2);
    assert_eq!(state["current"]["status"], "unanswered");
    assert_eq!(manager.trainer.cpu.mem.read(0x2050), 0x84);
    assert_eq!(manager.trainer.cpu.mem.read(0x2051), 0x37);
    assert_eq!(manager.trainer.cpu.mem.read(0x2052), 0x00);
    assert_eq!(manager.trainer.cpu.mem.read(0x2000), 0x00);
    assert!(manager.accepts_keypad());
    assert_eq!(state["score"], 4);
}

#[test]
fn exam_q2_solved_through_keypad_and_review_navigation() {
    let mut manager = ExamManager::new(Trainer::new());
    manager.start_exam();
    manager.submit_current().unwrap(); // submit Q1 untouched (0 marks)
    manager.goto(1).unwrap(); // Q2; hardware is reset for Q2.
    let trainer = &mut manager.trainer;
    enter_bytes(trainer, 0x2000, &[0x3E, 0x84, 0xD6, 0x37, 0x32, 0x52, 0x20, 0x76]);
    press(trainer, &["del"]);
    type_hex(trainer, "2000");
    press(trainer, &["fill"]);
    assert_eq!(trainer.state, "halted");
    assert_eq!(trainer.cpu.regs.a, 0x4D);
    assert!(!trainer.cpu.regs.flags.cy());
    let state = manager.submit_current().unwrap();
    assert_eq!(state["current"]["result"]["score"], 5);
    assert_eq!(state["current"]["result"]["correct"], true);
    // Review Q1 (submitted): it is locked and its result is shown for review.
    let state = manager.goto(0).unwrap();
    assert_eq!(state["current"]["number"], 1);
    assert_eq!(state["keypad_locked"], true);
    assert_eq!(state["current"]["result"]["score"], 0);
    assert!(!manager.accepts_keypad());
    // Return to unanswered Q3: it is loaded fresh.
    let state = manager.goto(2).unwrap();
    assert_eq!(state["current"]["number"], 3);
    assert_eq!(state["current"]["status"], "unanswered");
    assert_eq!(manager.trainer.cpu.mem.read(0x2050), 0x6A);
    assert_eq!(manager.trainer.display.summary, "C 08");
    assert!(manager.goto(99).is_err());
    assert!(manager.goto(-1).is_err());
}

#[test]
fn exam_all_questions_correct_summary_and_finish() {
    let mut manager = ExamManager::new(Trainer::new());
    manager.start_exam();
    for (index, question) in question_bank::questions().iter().enumerate() {
        if index > 0 {
            let state = manager.goto(index as i64).unwrap();
            assert_eq!(state["current"]["number"], index + 1);
        }
        apply_expected_state(&mut manager.trainer, question);
        let state = manager.submit_current().unwrap();
        assert_eq!(state["current"]["result"]["score"], question.marks(), "{}", question.id);
        assert_eq!(state["current"]["result"]["correct"], true);
    }
    let state = manager.state();
    assert_eq!(state["finished"], true);
    assert_eq!(state["score"], 29);
    assert_eq!(state["progress"]["answered"], 6);
    assert_eq!(state["progress"]["total"], 6);
    let summary = &state["summary"];
    assert_eq!(summary["score"], 29);
    assert_eq!(summary["total"], 29);
    assert_eq!(summary["percentage"], 100);
    assert_eq!(summary["correct_count"], 6);
    assert_eq!(summary["unanswered_count"], 0);
    let scores: Vec<i64> = summary["questions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["score"].as_i64().unwrap())
        .collect();
    assert_eq!(scores, vec![4, 5, 4, 5, 5, 6]);
    assert!(!manager.accepts_keypad());
    // Navigation and further submissions do not change a finished exam.
    assert!(manager.goto(0).is_err());
    let again = manager.submit_current().unwrap();
    assert_eq!(again["score"], 29);
    assert_eq!(again["finished"], true);
}

#[test]
fn exam_partial_marks_and_unanswered_question_do_not_finish() {
    let mut manager = ExamManager::new(Trainer::new());
    manager.start_exam();
    manager.goto(5).unwrap(); // Q6 partial: low byte correct, high byte and HL wrong
    manager.trainer.cpu.mem.write(0x2070, 0x3F);
    manager.trainer.cpu.mem.write(0x2071, 0x01);
    let state = manager.submit_current().unwrap();
    let result = &state["current"]["result"];
    assert_eq!(result["score"], 2);
    assert_eq!(result["total"], 6);
    assert_eq!(result["status"], "partial");
    assert_eq!(state["finished"], false);
    assert_eq!(state["score"], 2);
    assert_eq!(state["questions"][5]["status"], "submitted");
    assert_eq!(state["questions"][5]["score"], 2);
    assert_eq!(state["questions"][0]["status"], "unanswered");
}

#[test]
fn exam_timer_expiry_auto_submits_current_and_finishes() {
    let clock = Arc::new(Mutex::new(1000.0f64));
    let clock_ref = clock.clone();
    let mut manager = ExamManager::with_clock(
        Trainer::new(),
        10.0,
        Box::new(move || *clock_ref.lock().unwrap()),
    );
    let state = manager.start_exam();
    assert_eq!(state["time_remaining"], 10);
    *clock.lock().unwrap() = 1004.0;
    assert_eq!(manager.state()["time_remaining"], 6);
    assert_eq!(manager.state()["finished"], false);
    *clock.lock().unwrap() = 1011.0;
    let state = manager.state();
    assert_eq!(state["finished"], true);
    assert_eq!(state["time_remaining"], 0);
    assert_eq!(state["current"]["status"], "submitted");
    assert_eq!(state["current"]["result"]["score"], 0);
    let summary = &state["summary"];
    assert_eq!(summary["score"], 0);
    assert_eq!(summary["total"], 29);
    assert_eq!(summary["unanswered_count"], 5);
    assert!(!manager.accepts_keypad());
}

#[test]
fn exam_exit_restores_trainer_mode_and_returns_summary() {
    let mut manager = ExamManager::new(Trainer::new());
    manager.start_exam();
    let q1 = &question_bank::questions()[0];
    apply_expected_state(&mut manager.trainer, q1);
    manager.submit_current().unwrap();
    let result = manager.exit_exam();
    assert_eq!(result["summary"]["score"], 4);
    assert_eq!(result["was_active"], true);
    assert_eq!(result["was_finished"], false);
    assert!(!manager.trainer.exam_active);
    assert_eq!(manager.state()["active"], false);
    assert!(result["state"].get("registers").is_some());
    assert!(result["state"].get("memory").is_some());
    assert_eq!(manager.trainer.cpu.mem.read(0x2000), 0); // fresh trainer state after exit
    // Trainer controls work again and a new exam starts cleanly.
    let base_state = manager.trainer.set_memory_base(0x2000);
    assert_eq!(base_state["memory"]["base"], 0x2000);
    let state = manager.start_exam();
    assert_eq!(state["score"], 0);
    assert_eq!(state["current"]["number"], 1);
    assert_eq!(manager.trainer.cpu.mem.read(0x2000), 0);
    let _ = manager.exit_exam();
    let _ = s(&state, "status");
}
