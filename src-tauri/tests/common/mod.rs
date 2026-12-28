//! Shared test helpers for trainer keypad sequences.
#![allow(dead_code)]

use serde_json::Value;
use trainer8085_lib::cpu::memory::Memory;
use trainer8085_lib::cpu::{RunResult, StepResult, CPU};
use trainer8085_lib::trainer::operations::Trainer;

pub fn press(trainer: &mut Trainer, keys: &[&str]) -> Value {
    let mut state = Value::Null;
    for key in keys {
        state = trainer.press_key(key);
    }
    state
}

pub fn type_hex(trainer: &mut Trainer, text: &str) {
    for ch in text.to_uppercase().chars() {
        trainer.press_key(&ch.to_string());
    }
}

/// EXMEM -> address -> NEXT, leaving the monitor at the address.
pub fn exmem_confirm(trainer: &mut Trainer, address: u16) {
    press(trainer, &["rel"]);
    type_hex(trainer, &format!("{address:04X}"));
    press(trainer, &["memc"]);
}

/// Enter bytes through EXMEM, NEXT in the documented way.
pub fn enter_bytes(trainer: &mut Trainer, address: u16, values: &[u8]) {
    exmem_confirm(trainer, address);
    for value in values {
        type_hex(trainer, &format!("{value:02X}"));
        press(trainer, &["memc"]);
    }
}

pub fn enter_program_and_go(trainer: &mut Trainer, start: u16, code: &[u8]) {
    enter_bytes(trainer, start, code);
    press(trainer, &["del"]);
    type_hex(trainer, &format!("{start:04X}"));
    press(trainer, &["fill"]);
}

pub fn make_cpu(code: &[u8], origin: u16) -> CPU {
    let mut cpu = CPU::new(Memory::new());
    cpu.mem.load(origin, code);
    cpu.regs.pc = origin;
    cpu
}

pub fn run_code(code: &[u8], origin: u16) -> (CPU, RunResult) {
    let mut cpu = make_cpu(code, origin);
    let result = cpu.run(1_000_000, 2.0);
    (cpu, result)
}

pub fn step(cpu: &mut CPU) -> StepResult {
    cpu.step().expect("instruction must be valid")
}

pub fn s<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

pub fn n(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(|v| v.as_i64()).unwrap_or(-1)
}
