//! Examination evaluator.
//!
//! Marks are awarded only from the resulting CPU register and memory state.
//! Key sequences are never inspected, so a student cannot earn marks just by
//! pressing a particular sequence of buttons.

use serde_json::{json, Value};

use crate::cpu::CPU;

use super::question_bank::{Check, ExamQuestion, Target};

fn actual_value(check: &Check, cpu: &CPU) -> i64 {
    match check.target {
        Target::Memory(address) => cpu.mem.read(address) as i64,
        Target::Register(name) => {
            let regs = cpu.regs.to_json();
            regs.get(name.to_ascii_uppercase())
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
        }
        Target::Flag(name) => {
            let regs = cpu.regs.to_json();
            regs.get("flags")
                .and_then(|flags| flags.get(name.to_ascii_uppercase()))
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
        }
    }
}

fn target_text(check: &Check) -> String {
    match check.target {
        Target::Memory(address) => format!("Memory[{address:04X}H]"),
        Target::Register(name) => format!("Register {name}"),
        Target::Flag(name) => format!("Flag {name}"),
    }
}

fn format_value(check: &Check, value: i64) -> String {
    match check.target {
        Target::Memory(_) => format!("{value:02X}H"),
        Target::Flag(_) => {
            if value != 0 {
                "1".to_string()
            } else {
                "0".to_string()
            }
        }
        Target::Register(name) => {
            if matches!(name, "PC" | "SP" | "BC" | "DE" | "HL") {
                format!("{value:04X}H")
            } else {
                format!("{value:02X}H")
            }
        }
    }
}

/// Evaluate one question against the live CPU/memory state.
pub fn evaluate_question(question: &ExamQuestion, cpu: &CPU) -> Value {
    let mut results = Vec::new();
    let mut score: u32 = 0;
    let mut total: u32 = 0;
    for check in question.checks {
        let actual = actual_value(check, cpu);
        let passed = actual == check.expected as i64;
        let awarded = if passed { check.marks } else { 0 };
        score += awarded;
        total += check.marks;
        let expected_text = format_value(check, check.expected as i64);
        let actual_text = format_value(check, actual);
        let message = if passed {
            format!("Correct: {actual_text}.")
        } else {
            format!("Not correct. Expected {expected_text}, found {actual_text}.")
        };
        results.push(json!({
            "label": check.label,
            "kind": check.kind,
            "target": target_text(check),
            "passed": passed,
            "marks": check.marks,
            "marks_awarded": awarded,
            "expected": expected_text,
            "actual": actual_text,
            "message": message,
        }));
    }

    let (status, feedback) = if score == total && total > 0 {
        ("correct", format!("Correct. Full marks: {score} of {total}."))
    } else if score > 0 {
        (
            "partial",
            format!("Partially correct: {score} of {total} marks. Review the checks below."),
        )
    } else {
        (
            "incorrect",
            format!("Incorrect: 0 of {total} marks. Check the program and try the next question."),
        )
    };

    json!({
        "question_id": question.id,
        "score": score,
        "total": total,
        "correct": score == total && total > 0,
        "status": status,
        "checks": results,
        "feedback": feedback,
    })
}
