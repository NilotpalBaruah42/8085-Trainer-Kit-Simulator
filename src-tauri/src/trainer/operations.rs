//! Trainer-kit monitor and operating logic.
//!
//! This module is deliberately separate from the CPU. It implements the
//! keypad-driven monitor (EXMEM, GO, SI, EXREG, FILL and the block commands)
//! on top of the Rust 8085 emulator.

use std::collections::BTreeMap;
use std::time::Instant;

use serde_json::{json, Map, Value};

use crate::assembler::assemble;
use crate::cpu::decoder::disassemble_one;
use crate::cpu::memory::Memory;
use crate::cpu::{IllegalInstruction, CPU};

use super::display::TrainerDisplay;
use super::keypad::{is_hex_digit, is_key, operation_for};

const PROMPT_CHARS: &str = "   C08";
const MEMORY_ROWS: usize = 32;
const ROW_BYTES: usize = 8;
const MAX_VIEW_BASE: u16 = 0xFF00;
const RUN_STEP_LIMIT: u64 = 1_000_000;
const RUN_TIME_LIMIT: f64 = 2.0;

const REG_ORDER: [&str; 11] = [
    "A", "B", "C", "D", "E", "H", "L", "F", "PC", "SP", "I",
];
const REG_ORDER_LEN: usize = 11;

// Shift + register identifier printed on the hex keys, valid in EXREG mode.
fn exreg_alias(digit: &str) -> Option<&'static str> {
    Some(match digit {
        "8" => "H",
        "9" => "L",
        "4" => "PC",
        "5" => "PC",
        "6" => "SP",
        "7" => "SP",
        "3" => "I",
        _ => return None,
    })
}

/// Fixed-field monitor commands. Each field is (name, number of hex digits).
fn cmd_specs(cmd: &str) -> &'static [(&'static str, usize)] {
    match cmd {
        "fill" => &[("start", 4), ("end", 4), ("value", 2)],
        "rel" | "bm" | "memc" => &[("start", 4), ("end", 4), ("dest", 4)],
        "ins" | "insd" => &[("start", 4), ("end", 4), ("at", 4), ("count", 2)],
        "del" | "deld" => &[("start", 4), ("end", 4), ("del_start", 4), ("del_end", 4)],
        "strng" => &[("start", 4), ("end", 4), ("count", 2)],
        _ => &[],
    }
}

fn is_byte_command(cmd: &str) -> bool {
    matches!(cmd, "ins" | "insd" | "strng")
}

fn state_label(state: &str) -> &'static str {
    match state {
        "ready" => "Monitor",
        "exmem_addr" | "exmem" => "Examine Memory",
        "go_addr" | "go_ready" => "GO",
        "si_addr" | "step" => "Single Step",
        "exreg" => "Examine Registers",
        "cmd" => "Monitor Command",
        "bytes" => "Data Entry",
        "halted" => "Halted",
        "stopped" => "Monitor",
        _ => "Monitor",
    }
}

fn reg_width(name: &str) -> usize {
    if name == "PC" || name == "SP" {
        4
    } else {
        2
    }
}

fn format_g(value: f64) -> String {
    // Rust's Display for f64 prints the shortest representation (like %g).
    format!("{value}")
}

/// The physical trainer kit monitor plus its hardware state.
pub struct Trainer {
    pub cpu: CPU,
    pub display: TrainerDisplay,
    pub clock_hz: i64,
    pub state: String,
    pub status: String,
    pub entry: String,
    pub current_addr: u16,
    pub reg_index: usize,
    pub go_addr: Option<u16>,
    pub fresh_addr: bool,
    pub cmd_name: Option<String>,
    pub cmd_stage: usize,
    pub cmd_values: Vec<u16>,
    pub data_bytes: Vec<u8>,
    pub view_base: u16,
    pub shift_held: bool,
    pub shift_latched: bool,
    pub exam_active: bool,
    pub revision: u64,
    pub last_run: Option<Value>,
}

impl Default for Trainer {
    fn default() -> Self {
        Self::new()
    }
}

impl Trainer {
    pub fn new() -> Self {
        let mut trainer = Self {
            cpu: CPU::new(Memory::new()),
            display: TrainerDisplay::new(),
            clock_hz: 2_000_000,
            state: String::new(),
            status: String::new(),
            entry: String::new(),
            current_addr: 0,
            reg_index: 0,
            go_addr: None,
            fresh_addr: false,
            cmd_name: None,
            cmd_stage: 0,
            cmd_values: Vec::new(),
            data_bytes: Vec::new(),
            view_base: 0,
            shift_held: false,
            shift_latched: false,
            exam_active: false,
            revision: 0,
            last_run: None,
        };
        trainer.reset();
        trainer
    }

    // ------------------------------------------------------------------
    // Basic state helpers
    // ------------------------------------------------------------------
    fn clear_entry_state(&mut self) {
        self.entry.clear();
        self.cmd_name = None;
        self.cmd_stage = 0;
        self.cmd_values.clear();
        self.data_bytes.clear();
        self.go_addr = None;
    }

    fn show_prompt(&mut self) {
        self.display.set_raw(PROMPT_CHARS, Some("C 08"));
    }

    /// Front-panel RESET. RAM is preserved, like the real monitor.
    pub fn reset(&mut self) -> Value {
        self.cpu.reset();
        self.state = "ready".to_string();
        self.clear_entry_state();
        self.shift_latched = false;
        self.current_addr = 0;
        self.last_run = None;
        self.show_prompt();
        self.status = "Monitor ready. Press EXMEM to examine memory, GO to run, or SHIFT for upper functions.".to_string();
        self.revision += 1;
        self.state_dict()
    }

    /// Initialize: clear all 64 KB RAM and reset the trainer.
    pub fn reset_all(&mut self) -> Value {
        self.cpu.mem.clear();
        self.cpu.reset();
        self.view_base = 0;
        self.reset();
        self.status = "Memory cleared (64 KB) and trainer initialized.".to_string();
        self.state_dict()
    }

    fn center_view(&mut self, addr: u16) {
        // Same wrapping mask as the original monitor: negative bases wrap.
        let base = ((addr & 0xFFF8) as i64) - 16;
        let masked = base & 0xFFF8;
        let clamped = masked.clamp(0, MAX_VIEW_BASE as i64);
        self.view_base = clamped as u16;
    }

    pub fn set_memory_base(&mut self, base: i64) -> Value {
        let base = base.max(0) & 0xFFF8;
        self.view_base = base.clamp(0, MAX_VIEW_BASE as i64) as u16;
        self.revision += 1;
        self.state_dict()
    }

    pub fn set_clock(&mut self, hz: i64) -> Result<Value, String> {
        self.require_trainer_control()?;
        if !(1_000..=20_000_000).contains(&hz) {
            return Err("Clock frequency must be between 1 kHz and 20 MHz".to_string());
        }
        self.clock_hz = hz;
        self.status = format!("Simulation clock set to {} MHz.", format_g(hz as f64 / 1_000_000.0));
        self.revision += 1;
        Ok(self.state_dict())
    }

    fn read_register(&self, name: &str) -> u16 {
        if name == "I" {
            return (self.cpu.interrupt_mask & 0x07) as u16 | if self.cpu.ien { 0x08 } else { 0 };
        }
        self.cpu.regs.get_named(name).unwrap_or(0)
    }

    fn write_register(&mut self, name: &str, value: u16) -> Result<(), String> {
        if name == "I" {
            self.cpu.interrupt_mask = (value & 0x07) as u8;
            return Ok(());
        }
        if self.cpu.regs.set_named(name, value) {
            Ok(())
        } else {
            Err(name.to_string())
        }
    }

    fn show_register(&mut self) {
        let name = REG_ORDER[self.reg_index];
        let width = reg_width(name);
        let value = self.read_register(name);
        let (buf, summary) = if !self.entry.is_empty() {
            let dashes = "-".repeat(width.saturating_sub(self.entry.len()));
            let buf = format!("{}{}", self.entry, dashes);
            let summary = format!("{name} {}", self.entry);
            (buf, summary)
        } else {
            let buf = format!("{value:0width$X}", width = width);
            let summary = format!("{name} {buf}");
            (buf, summary)
        };
        let text = if name == "PC" || name == "SP" {
            format!("{name}{buf}")
        } else {
            format!("{name:<2}  {buf}")
        };
        self.display.set_raw(&text, Some(&summary));
    }

    // ------------------------------------------------------------------
    // SHIFT state
    // ------------------------------------------------------------------
    pub fn shift_active(&self) -> bool {
        self.shift_held || self.shift_latched
    }

    /// Physical keyboard SHIFT key down/up.
    pub fn set_shift_held(&mut self, down: bool) -> Value {
        self.shift_held = down;
        self.revision += 1;
        self.state_dict()
    }

    fn toggle_shift_latch(&mut self) {
        self.shift_latched = !self.shift_latched;
        if self.shift_latched {
            self.status = "SHIFT latched: upper functions active. Press a function key, or SHIFT again to cancel.".to_string();
        } else {
            self.status = "SHIFT released: normal functions active.".to_string();
        }
    }

    // ------------------------------------------------------------------
    // Public key entry
    // ------------------------------------------------------------------
    /// Process one physical key press. Keys are handled in arrival order.
    pub fn press_key(&mut self, key_id: &str) -> Value {
        if !is_key(key_id) {
            self.status = format!("Unknown key: {key_id}");
            self.revision += 1;
            return self.state_dict();
        }

        if key_id == "shift" {
            self.toggle_shift_latch();
            self.revision += 1;
            return self.state_dict();
        }

        let shifted = self.shift_active();
        if self.shift_latched {
            self.shift_latched = false; // consumed by this key
        }
        match operation_for(key_id, shifted) {
            None => {
                self.beep("Key has no operation in this monitor configuration.");
            }
            Some("HEX") => self.handle_hex(key_id, shifted),
            Some(op) => self.dispatch_command(op),
        }
        self.revision += 1;
        self.state_dict()
    }

    fn beep(&mut self, message: &str) {
        self.status = message.to_string();
    }

    fn dispatch_command(&mut self, op: &str) {
        match op {
            "RESET" => {
                self.reset();
                // reset already incremented; press_key increments once.
                self.revision = self.revision.saturating_sub(1);
            }
            "EXMEM" => self.start_exmem("EXMEM"),
            "DATA" => self.start_exmem("DATA"),
            "GO" => self.start_go(),
            "SI" => {
                if self.state == "step" {
                    let pc = self.cpu.regs.pc;
                    self.step_at(pc);
                } else {
                    self.start_si();
                }
            }
            "EXREG" => self.start_exreg(),
            "FILL" => {
                if self.state == "go_ready" {
                    self.execute_go();
                } else {
                    self.start_cmd("fill");
                }
            }
            "NEXT" => self.handle_nav(true),
            "PRE" => self.handle_nav(false),
            "BM" | "REL" | "MEMC" | "DEL" | "DELD" | "INS" | "INSD" | "STRNG" => {
                self.start_cmd(&op.to_ascii_lowercase())
            }
            "VCT" => {
                let _ = self.cpu.request_interrupt("RST7.5", true);
                self.status = "VCT: RST 7.5 interrupt requested. It is serviced after EI when the program runs.".to_string();
            }
            "INT" => {
                let _ = self.cpu.request_interrupt("INTR", true);
                self.status = "INT: INTR (RST 5.5) interrupt requested. It is serviced after EI when the program runs.".to_string();
            }
            _ => self.beep(&format!("Operation {op} is not implemented.")),
        }
    }

    // ------------------------------------------------------------------
    // Hex digit handling
    // ------------------------------------------------------------------
    fn handle_hex(&mut self, digit: &str, shifted: bool) {
        if !is_hex_digit(digit) {
            return;
        }
        let state = self.state.clone();

        if state == "exreg" && shifted {
            if let Some(alias) = exreg_alias(digit) {
                self.select_exreg_alias(alias);
                return;
            }
        }

        if matches!(state.as_str(), "exmem_addr" | "go_addr" | "si_addr") {
            self.entry.push_str(digit);
            self.show_entry(4);
            if self.entry.len() == 4 {
                let addr = u16::from_str_radix(&self.entry, 16).unwrap_or(0);
                self.entry.clear();
                match state.as_str() {
                    "exmem_addr" => {
                        self.current_addr = addr;
                        self.state = "exmem".to_string();
                        self.fresh_addr = true;
                        self.show_mem(addr);
                        self.center_view(addr);
                        let value = self.cpu.mem.read(addr);
                        self.status = format!(
                            "EXMEM {addr:04X}H = {value:02X}H. Press NEXT to confirm, or type 2 hex digits then NEXT/PRE to write."
                        );
                    }
                    "go_addr" => {
                        self.go_addr = Some(addr);
                        self.state = "go_ready".to_string();
                        self.show_mem(addr);
                        self.center_view(addr);
                        self.status = format!("GO: start address {addr:04X}H. Press FILL to execute.");
                    }
                    _ => {
                        self.state = "step".to_string();
                        self.step_at(addr);
                    }
                }
            }
            return;
        }

        if state == "exmem" {
            if self.entry.len() >= 2 {
                self.beep("Data byte already entered. Press NEXT or PRE.");
                return;
            }
            let current = self.current_addr;
            self.entry.push_str(digit);
            if self.entry.len() == 2 {
                let entry = self.entry.clone();
                self.display.show(&format!("{current:04X}"), &entry, None);
                self.status = format!(
                    "Data {entry}H ready at {current:04X}H. Press NEXT to write and advance, or PRE to write and go back."
                );
            } else {
                let data = format!("{}-", self.entry);
                self.display.show(&format!("{current:04X}"), &data, None);
            }
            return;
        }

        if state == "exreg" {
            let name = REG_ORDER[self.reg_index];
            let width = reg_width(name);
            if self.entry.len() >= width {
                self.beep("Register value is full. Press NEXT or PRE to write.");
                return;
            }
            self.entry.push_str(digit);
            self.show_register();
            if self.entry.len() == width {
                let entry = self.entry.clone();
                self.status = format!("{name}={entry}H ready. Press NEXT or PRE to write it into the register.");
            }
            return;
        }

        if state == "cmd" {
            self.handle_cmd_hex(digit);
            return;
        }

        if state == "bytes" {
            self.handle_byte_hex(digit);
            return;
        }

        if state == "ready" {
            self.beep("Press EXMEM to examine memory, GO to run, SI to step, or SHIFT for upper functions.");
            return;
        }

        if state == "step" {
            self.beep("Single-step mode: press SI to execute the next instruction, or EXMEM to inspect memory.");
            return;
        }

        if state == "halted" {
            self.beep("CPU halted. Press SI to execute from PC, RESET, or EXMEM.");
            return;
        }

        self.beep("Hex entry is not active in this mode.");
    }

    /// Show the partially typed current field with '-' placeholders.
    fn show_entry(&mut self, width: usize) {
        let dashes = "-".repeat(width.saturating_sub(self.entry.len()));
        let buf = format!("{}{}", self.entry, dashes);
        if width == 4 {
            self.display.show(&buf, "--", None);
        } else {
            self.display.show("----", &buf, None);
        }
    }

    // ------------------------------------------------------------------
    // EXMEM / DATA
    // ------------------------------------------------------------------
    fn start_exmem(&mut self, label: &str) {
        self.state = "exmem_addr".to_string();
        self.entry.clear();
        self.fresh_addr = false;
        self.clear_command_only();
        self.display.show("----", "--", None);
        self.status = format!("{label}: enter the 4-digit hex address.");
    }

    fn clear_command_only(&mut self) {
        self.cmd_name = None;
        self.cmd_stage = 0;
        self.cmd_values.clear();
        self.data_bytes.clear();
        self.go_addr = None;
    }

    fn show_mem(&mut self, addr: u16) {
        let value = self.cpu.mem.read(addr);
        self.display.show(&format!("{addr:04X}"), &format!("{value:02X}"), None);
    }

    fn handle_nav(&mut self, forward: bool) {
        if self.state == "exmem" {
            let mut wrote = String::new();
            if !self.entry.is_empty() {
                if self.entry.len() != 2 {
                    self.beep("Enter both hex digits before NEXT/PRE.");
                    return;
                }
                let value = u16::from_str_radix(&self.entry, 16).unwrap_or(0);
                let current = self.current_addr;
                self.cpu.mem.write(current, value as u8);
                wrote = format!("Wrote {value:02X}H at {current:04X}H. ");
                self.entry.clear();
            } else if forward && self.fresh_addr {
                // Documented sequence: address, NEXT (display contents), data, NEXT.
                self.fresh_addr = false;
                let current = self.current_addr;
                self.show_mem(current);
                self.center_view(current);
                let value = self.cpu.mem.read(current);
                self.status = format!(
                    "EXMEM {current:04X}H = {value:02X}H. Type 2 hex digits, then NEXT or PRE to write."
                );
                return;
            }
            self.fresh_addr = false;
            self.current_addr = if forward {
                self.current_addr.wrapping_add(1)
            } else {
                self.current_addr.wrapping_sub(1)
            };
            let current = self.current_addr;
            self.show_mem(current);
            self.center_view(current);
            let value = self.cpu.mem.read(current);
            self.status = format!("{wrote}EXMEM {current:04X}H = {value:02X}H.");
            return;
        }

        if self.state == "exreg" {
            self.exreg_move(if forward { 1 } else { -1 });
            return;
        }

        if self.state == "go_ready" {
            self.beep("GO: press FILL to execute, or GO to enter a different address.");
            return;
        }

        if self.state == "step" {
            self.beep("Single-step mode: press SI to execute the next instruction.");
            return;
        }

        if self.state == "ready" {
            self.beep("EXMEM, EXREG or a command must be active before NEXT/PRE can be used.");
            return;
        }

        self.beep("NEXT/PRE is not used while entering this command.");
    }

    // ------------------------------------------------------------------
    // GO / SI / run
    // ------------------------------------------------------------------
    fn start_go(&mut self) {
        self.state = "go_addr".to_string();
        self.entry.clear();
        self.clear_command_only();
        self.display.show("----", "--", None);
        self.status = "GO: enter the 4-digit start address, then press FILL.".to_string();
    }

    fn execute_go(&mut self) {
        let addr = self.go_addr.unwrap_or(0);
        self.entry.clear();
        self.clear_command_only();
        self.center_view(addr);
        let info = self.run_from(addr);
        self.last_run = Some(info);
    }

    fn start_si(&mut self) {
        self.state = "si_addr".to_string();
        self.entry.clear();
        self.clear_command_only();
        self.display.show("----", "--", None);
        self.status = "SI: enter the 4-digit start address. Each SI press executes one instruction.".to_string();
    }

    fn step_at(&mut self, addr: u16) {
        let addr = addr;
        self.entry.clear();
        self.cpu.halted = false;
        self.cpu.regs.pc = addr;
        let opcode = self.cpu.mem.read(addr);

        // RST 5 is the documented way for a user program to return to the monitor.
        if opcode == 0xEF {
            self.cpu.last_pc = addr;
            self.cpu.last_instruction = "RST 5 (return to monitor)".to_string();
            self.cpu.instructions += 1;
            self.cpu.cycles += 12;
            self.cpu.regs.pc = addr.wrapping_add(1);
            self.state = "step".to_string();
            let pc = self.cpu.regs.pc;
            self.center_view(pc);
            self.show_mem(pc);
            let a = self.cpu.regs.a;
            self.status = format!(
                "RST 5 at {addr:04X}H returned control to the monitor. PC={pc:04X}H, A={a:02X}H."
            );
            return;
        }

        match self.cpu.step() {
            Err(IllegalInstruction {
                opcode, address, ..
            }) => {
                self.state = "step".to_string();
                self.center_view(address);
                self.display.show(&format!("{address:04X}"), &format!("{opcode:02X}"), None);
                self.status = format!(
                    "Illegal opcode {opcode:02X}H at {address:04X}H. Execution stopped."
                );
            }
            Ok(result) => {
                self.state = "step".to_string();
                let next_pc = self.cpu.regs.pc;
                self.center_view(next_pc);
                let a = self.cpu.regs.a;
                if result.halted {
                    self.display.show(&format!("{next_pc:04X}"), &format!("{a:02X}"), None);
                    self.status = format!(
                        "SI: {} at {addr:04X}H. CPU halted; PC={next_pc:04X}H, A={a:02X}H.",
                        result.mnemonic
                    );
                } else {
                    let next_opcode = self.cpu.mem.read(next_pc);
                    self.display
                        .show(&format!("{next_pc:04X}"), &format!("{next_opcode:02X}"), None);
                    self.status = format!(
                        "SI: executed {} at {addr:04X}H ({} T). PC={next_pc:04X}H, A={a:02X}H, next opcode={next_opcode:02X}H.",
                        result.mnemonic, result.cycles
                    );
                }
            }
        }
    }

    /// Run user code from start. RST 5 returns to the monitor.
    fn run_from(&mut self, start: u16) -> Value {
        self.cpu.regs.pc = start;
        self.cpu.halted = false;
        self.entry.clear();
        self.clear_command_only();
        let mut steps: u64 = 0;
        let start_cycles = self.cpu.cycles;
        let started_at = Instant::now();
        let mut reason = "limit";
        let mut error: Option<IllegalInstruction> = None;

        while steps < RUN_STEP_LIMIT {
            let pc = self.cpu.regs.pc;
            if self.cpu.mem.read(pc) == 0xEF {
                self.cpu.last_pc = pc;
                self.cpu.last_instruction = "RST 5 (return to monitor)".to_string();
                self.cpu.instructions += 1;
                self.cpu.cycles += 12;
                self.cpu.regs.pc = pc.wrapping_add(1);
                reason = "monitor";
                break;
            }
            match self.cpu.step() {
                Err(exc) => {
                    error = Some(exc);
                    reason = "illegal";
                    break;
                }
                Ok(result) => {
                    steps += 1;
                    if result.halted {
                        reason = "halted";
                        break;
                    }
                    if (steps & 0x7FF) == 0 && started_at.elapsed().as_secs_f64() > RUN_TIME_LIMIT {
                        reason = "timeout";
                        break;
                    }
                }
            }
        }

        let cycles = self.cpu.cycles - start_cycles;
        let pc = self.cpu.regs.pc;
        let a = self.cpu.regs.a;
        let mut info = json!({
            "reason": reason,
            "steps": steps,
            "cycles": cycles,
            "pc": pc,
            "a": a,
            "error": error.as_ref().map(|e| e.to_string()),
        });
        self.center_view(start);

        match reason {
            "halted" => {
                self.state = "halted".to_string();
                self.display.show(&format!("{pc:04X}"), &format!("{a:02X}"), None);
                self.status = format!(
                    "HALTED after {steps} instructions, {cycles} T-states. PC={pc:04X}H, A={a:02X}H. EXMEM inspects memory; RESET returns to the prompt."
                );
            }
            "monitor" => {
                self.state = "stopped".to_string();
                self.display.show(&format!("{pc:04X}"), &format!("{a:02X}"), None);
                self.status = format!(
                    "Returned to monitor by RST 5 after {steps} instructions, {cycles} T-states. PC={pc:04X}H, A={a:02X}H."
                );
            }
            "illegal" => {
                self.state = "stopped".to_string();
                if let Some(exc) = &error {
                    self.display.show(&format!("{:04X}", exc.address), &format!("{:02X}", exc.opcode), None);
                    self.status = format!(
                        "Illegal opcode {:02X}H at {:04X}H after {steps} instructions.",
                        exc.opcode, exc.address
                    );
                }
            }
            _ => {
                self.state = "stopped".to_string();
                let opcode = self.cpu.mem.read(pc);
                self.display.show(&format!("{pc:04X}"), &format!("{opcode:02X}"), None);
                let why = if reason == "timeout" {
                    "time limit"
                } else {
                    "instruction limit"
                };
                self.status = format!(
                    "Stopped after {steps} instructions, {cycles} T-states ({why}). PC={pc:04X}H. The program may be in an infinite loop."
                );
            }
        }
        if let Value::Object(map) = &mut info {
            map.insert("a".to_string(), json!(a));
            map.insert("pc".to_string(), json!(pc));
        }
        info
    }

    // ------------------------------------------------------------------
    // EXREG
    // ------------------------------------------------------------------
    fn start_exreg(&mut self) {
        self.state = "exreg".to_string();
        self.entry.clear();
        self.reg_index = 0;
        self.clear_command_only();
        self.show_register();
        self.status = "EXREG: NEXT/PRE selects the next register. Type a value, then NEXT/PRE writes it.".to_string();
    }

    fn select_exreg_alias(&mut self, alias: &str) {
        self.entry.clear();
        if let Some(index) = REG_ORDER.iter().position(|name| *name == alias) {
            self.reg_index = index;
        }
        self.show_register();
        self.status = format!(
            "EXREG: selected {alias}. NEXT/PRE moves through registers; type a value to modify it."
        );
    }

    fn exreg_move(&mut self, delta: i32) {
        let name = REG_ORDER[self.reg_index];
        let mut wrote = String::new();
        if !self.entry.is_empty() {
            let width = reg_width(name);
            if self.entry.len() != width {
                self.beep(&format!(
                    "Enter all {width} hex digits of {name}, or press NEXT/PRE with no digits to skip."
                ));
                return;
            }
            let value = u16::from_str_radix(&self.entry, 16).unwrap_or(0);
            let _ = self.write_register(name, value);
            wrote = format!("Wrote {name}={value:0width$X}H. ", width = width);
            self.entry.clear();
        }
        let len = REG_ORDER_LEN as i32;
        self.reg_index = ((self.reg_index as i32 + delta) % len + len) as usize % REG_ORDER_LEN;
        self.show_register();
        let new_name = REG_ORDER[self.reg_index];
        let width = reg_width(new_name);
        let value = self.read_register(new_name);
        self.status = format!(
            "{wrote}EXREG {new_name}={value:0width$X}H. NEXT/PRE moves; type a value to write."
        );
    }

    // ------------------------------------------------------------------
    // Front-panel controls and program loading (Trainer Kit mode only)
    // ------------------------------------------------------------------
    fn require_trainer_control(&self) -> Result<(), String> {
        if self.exam_active {
            return Err(
                "Front-panel controls are disabled during an examination. Use the trainer keypad."
                    .to_string(),
            );
        }
        Ok(())
    }

    pub fn run_from_pc(&mut self) -> Result<Value, String> {
        self.require_trainer_control()?;
        let start = self.cpu.regs.pc;
        self.cpu.halted = false;
        let info = self.run_from(start);
        self.last_run = Some(info);
        self.revision += 1;
        Ok(self.state_dict())
    }

    pub fn step_from_pc(&mut self) -> Result<Value, String> {
        self.require_trainer_control()?;
        if self.cpu.halted {
            self.cpu.halted = false;
            self.beep("CPU was halted; stepping from PC anyway.");
        }
        let pc = self.cpu.regs.pc;
        self.step_at(pc);
        self.revision += 1;
        Ok(self.state_dict())
    }

    pub fn halt_cpu(&mut self) -> Result<Value, String> {
        self.require_trainer_control()?;
        self.cpu.halted = true;
        self.entry.clear();
        self.clear_command_only();
        self.state = "halted".to_string();
        let pc = self.cpu.regs.pc;
        let a = self.cpu.regs.a;
        self.display.show(&format!("{pc:04X}"), &format!("{a:02X}"), None);
        self.status = format!("Halted by the user at PC={pc:04X}H. Registers and memory are unchanged.");
        self.revision += 1;
        Ok(self.state_dict())
    }

    /// Load assembled bytes and point the CPU at the start address.
    pub fn load_program(&mut self, code: &BTreeMap<u16, u8>, start: u16) -> Result<Value, String> {
        self.require_trainer_control()?;
        for (address, byte) in code.iter() {
            self.cpu.mem.write(*address, *byte);
        }
        self.cpu.reset();
        self.cpu.regs.pc = start;
        self.state = "ready".to_string();
        self.entry.clear();
        self.clear_command_only();
        self.shift_latched = false;
        self.last_run = None;
        self.current_addr = start;
        self.center_view(self.current_addr);
        self.show_mem(self.current_addr);
        let end = code.keys().next_back().copied().unwrap_or(start);
        self.status = format!(
            "Program loaded: {} byte(s) at {start:04X}H-{end:04X}H. PC={start:04X}H. Press Run (F9), Step (F8), GO, or SI.",
            code.len()
        );
        self.revision += 1;
        Ok(self.state_dict())
    }

    /// Assemble assembly source and load it into memory (Trainer mode only).
    pub fn assemble_and_load(&mut self, source: &str, default_origin: u16) -> Result<Value, String> {
        self.require_trainer_control()?;
        let result = assemble(source, default_origin);
        let mut payload = result.to_json();
        if !result.ok() {
            if let Value::Object(map) = &mut payload {
                map.insert("state".to_string(), self.state_dict());
            }
            return Ok(payload);
        }
        let state = self.load_program(&result.code, result.start)?;
        if let Value::Object(map) = &mut payload {
            map.insert("state".to_string(), state);
        }
        Ok(payload)
    }

    pub fn memory_rows(&self) -> Vec<Value> {
        self.cpu
            .mem
            .window(self.view_base, MEMORY_ROWS, ROW_BYTES)
            .into_iter()
            .map(|(addr, bytes)| json!({ "addr": addr, "bytes": bytes }))
            .collect()
    }

    // ------------------------------------------------------------------
    // State snapshot
    // ------------------------------------------------------------------
    pub fn state_dict(&self) -> Value {
        let mut minimal = Map::new();
        minimal.insert("display".to_string(), json!(self.display.render()));
        minimal.insert("display_text".to_string(), json!(self.display.summary));
        minimal.insert("shift".to_string(), json!(self.shift_active()));
        minimal.insert("shift_latched".to_string(), json!(self.shift_latched));
        minimal.insert("state".to_string(), json!(self.state));
        minimal.insert(
            "mode_label".to_string(),
            json!(state_label(&self.state)),
        );
        minimal.insert("status".to_string(), json!(self.status));
        minimal.insert("halted".to_string(), json!(self.cpu.halted));
        minimal.insert("exam_active".to_string(), json!(self.exam_active));
        minimal.insert("revision".to_string(), json!(self.revision));
        if self.exam_active {
            // No debug information is sent to the frontend during an exam.
            return Value::Object(minimal);
        }

        if let Value::Object(cpu_state) = self.cpu.state_json() {
            for (key, value) in cpu_state {
                minimal.insert(key, value);
            }
        }
        minimal.insert("registers".to_string(), self.cpu.regs.to_json());
        minimal.insert(
            "memory".to_string(),
            json!({
                "base": self.view_base,
                "rows": self.memory_rows(),
            }),
        );
        minimal.insert("clock_hz".to_string(), json!(self.clock_hz));
        minimal.insert("last_run".to_string(), json!(self.last_run));
        let focus = if self.state == "exmem" || self.state == "exmem_addr" {
            json!(self.current_addr)
        } else {
            Value::Null
        };
        minimal.insert("focus_address".to_string(), focus);
        minimal.insert("memory_size".to_string(), json!(0x10000));
        Value::Object(minimal)
    }

    pub fn instruction_at(&self, addr: u16) -> (String, u8) {
        disassemble_one(&self.cpu.mem, addr)
    }

    // === ADVANCED COMMANDS ===
    fn start_cmd(&mut self, cmd: &str) {
        self.state = "cmd".to_string();
        self.cmd_name = Some(cmd.to_string());
        self.cmd_stage = 0;
        self.cmd_values.clear();
        self.data_bytes.clear();
        self.entry.clear();
        self.go_addr = None;
        self.show_cmd_prompt();
    }

    fn show_cmd_prompt(&mut self) {
        let cmd = self.cmd_name.clone().unwrap_or_default();
        let fields = cmd_specs(&cmd);
        if let Some(&(name, width)) = fields.get(self.cmd_stage) {
            self.display.show("----", "--", None);
            self.status = format!(
                "{} ({name}): enter {width} hex digit(s).",
                cmd.to_ascii_uppercase()
            );
        }
    }

    fn handle_cmd_hex(&mut self, digit: &str) {
        let cmd = self.cmd_name.clone().unwrap_or_default();
        let fields = cmd_specs(&cmd);
        let Some(&(_name, width)) = fields.get(self.cmd_stage) else {
            return;
        };
        self.entry.push_str(digit);
        self.show_entry(width);
        if self.entry.len() < width {
            return;
        }
        let value = u16::from_str_radix(&self.entry, 16).unwrap_or(0);
        self.cmd_values.push(value);
        self.cmd_stage += 1;
        self.entry.clear();
        if self.cmd_stage < fields.len() {
            self.show_cmd_prompt();
            return;
        }
        if is_byte_command(&cmd) {
            let count = self.cmd_values.last().copied().unwrap_or(0);
            if count == 0 {
                self.command_error(&format!(
                    "{} needs a count greater than zero.",
                    cmd.to_ascii_uppercase()
                ));
                return;
            }
            self.state = "bytes".to_string();
            self.data_bytes.clear();
            self.display.show("----", "--", None);
            let label = if cmd == "strng" { "pattern" } else { "data" };
            self.status = format!(
                "{}: enter {label} byte 1 of {count} (2 hex digits each).",
                cmd.to_ascii_uppercase()
            );
        } else {
            self.finish_cmd();
        }
    }

    fn handle_byte_hex(&mut self, digit: &str) {
        self.entry.push_str(digit);
        self.show_entry(2);
        if self.entry.len() < 2 {
            return;
        }
        let value = u16::from_str_radix(&self.entry, 16).unwrap_or(0);
        self.data_bytes.push(value as u8);
        self.entry.clear();
        let cmd = self.cmd_name.clone().unwrap_or_default();
        let count = self.cmd_values.last().copied().unwrap_or(0) as usize;
        if self.data_bytes.len() >= count {
            self.finish_cmd();
            return;
        }
        self.display.show("----", "--", None);
        let label = if cmd == "strng" { "pattern" } else { "data" };
        let entered = self.data_bytes.len();
        self.status = format!(
            "{}: {label} byte {entered} = {value:02X}H. Enter byte {} of {count}.",
            cmd.to_ascii_uppercase(),
            entered + 1
        );
    }

    fn command_error(&mut self, message: &str) {
        self.state = "ready".to_string();
        self.entry.clear();
        self.cmd_name = None;
        self.cmd_stage = 0;
        self.cmd_values.clear();
        self.data_bytes.clear();
        self.display.set_raw("Err   ", Some("Error"));
        self.status = format!("Error: {message}");
    }

    fn finish_cmd(&mut self) {
        let cmd = self.cmd_name.take().unwrap_or_default();
        let values = self.cmd_values.clone();
        let data = self.data_bytes.clone();
        self.entry.clear();
        self.cmd_name = None;
        self.cmd_stage = 0;
        self.cmd_values.clear();
        self.data_bytes.clear();
        self.state = "ready".to_string();
        self.execute_cmd(&cmd, &values, &data);
    }

    /// Execute a completed monitor command using real memory contents.
    fn execute_cmd(&mut self, cmd: &str, values: &[u16], data: &[u8]) {
        match cmd {
            "fill" => {
                if values.len() < 3 {
                    return;
                }
                let (start, end, value) = (values[0], values[1], values[2] as u8);
                let count = end.wrapping_sub(start) as u32 + 1;
                self.cpu.mem.fill(start, end, value);
                self.center_view(start);
                self.display
                    .show(&format!("{start:04X}"), &format!("{value:02X}"), None);
                self.status = format!(
                    "FILL: wrote {value:02X}H to {count} byte(s), {start:04X}H-{end:04X}H."
                );
            }
            "rel" | "bm" => {
                if values.len() < 3 {
                    return;
                }
                let (start, end, dest) = (values[0], values[1], values[2]);
                let length = end.wrapping_sub(start) as u32 + 1;
                let mut block = Vec::with_capacity(length as usize);
                for i in 0..length {
                    block.push(self.cpu.mem.read(start.wrapping_add(i as u16)));
                }
                for (i, byte) in block.iter().enumerate() {
                    self.cpu.mem.write(dest.wrapping_add(i as u16), *byte);
                }
                self.center_view(dest);
                let value = self.cpu.mem.read(dest);
                self.display.show(&format!("{dest:04X}"), &format!("{value:02X}"), None);
                let label = if cmd == "rel" { "REL" } else { "B.M." };
                let last = dest.wrapping_add((length - 1) as u16);
                self.status = format!(
                    "{label}: moved {length} byte(s) from {start:04X}H-{end:04X}H to {dest:04X}H-{last:04X}H."
                );
            }
            "memc" => {
                if values.len() < 3 {
                    return;
                }
                let (start, end, dest) = (values[0], values[1], values[2]);
                let length = end.wrapping_sub(start) as u32 + 1;
                let mut mismatches = 0u32;
                let mut first: Option<(u32, u8, u8)> = None;
                for i in 0..length {
                    let a = self.cpu.mem.read(start.wrapping_add(i as u16));
                    let b = self.cpu.mem.read(dest.wrapping_add(i as u16));
                    if a != b {
                        mismatches += 1;
                        if first.is_none() {
                            first = Some((i, a, b));
                        }
                    }
                }
                match first {
                    None => {
                        self.display.set_raw("PASS  ", Some("PASS"));
                        self.status = format!(
                            "MEMC: PASS. {length} byte(s) match between {start:04X}H and {dest:04X}H."
                        );
                    }
                    Some((i, a, b)) => {
                        self.display.set_raw("FAIL  ", Some("FAIL"));
                        let source_addr = start as u32 + i;
                        let dest_addr = (dest as u32 + i) & 0xFFFF;
                        self.status = format!(
                            "MEMC: FAIL. First mismatch at {source_addr:04X}H: source {a:02X}H, destination {b:02X}H ({dest_addr:04X}H). {mismatches} of {length} byte(s) differ."
                        );
                    }
                }
            }
            "ins" | "insd" => {
                if values.len() < 4 {
                    return;
                }
                let (start, end, at, count) = (values[0], values[1], values[2], values[3]);
                let length = end.wrapping_sub(start) as u32 + 1;
                let offset = at.wrapping_sub(start) as u32;
                if offset > length {
                    self.command_error(&format!(
                        "Insert address {at:04X}H is outside {start:04X}H-{end:04X}H."
                    ));
                    return;
                }
                if length + count as u32 > 0x10000 {
                    self.command_error("Insert would grow the block beyond 64 KB.");
                    return;
                }
                let mut old = Vec::with_capacity(length as usize);
                for i in 0..length {
                    old.push(self.cpu.mem.read(start.wrapping_add(i as u16)));
                }
                let count = count as usize;
                let mut new_data: Vec<u8> = Vec::with_capacity(length as usize + count);
                new_data.extend_from_slice(&old[..offset as usize]);
                new_data.extend_from_slice(&data[..count.min(data.len())]);
                new_data.extend_from_slice(&old[offset as usize..]);
                for (i, byte) in new_data.iter().enumerate() {
                    self.cpu.mem.write(start.wrapping_add(i as u16), *byte);
                }
                let new_end = start.wrapping_add((new_data.len() - 1) as u16);
                self.center_view(at);
                let value = self.cpu.mem.read(at);
                self.display.show(&format!("{at:04X}"), &format!("{value:02X}"), None);
                let label = if cmd == "ins" { "INS" } else { "INSD" };
                self.status = format!(
                    "{label}: inserted {count} byte(s) at {at:04X}H. Block is now {start:04X}H-{new_end:04X}H ({} bytes).",
                    new_data.len()
                );
            }
            "del" | "deld" => {
                if values.len() < 4 {
                    return;
                }
                let (start, end, del_start, del_end) = (values[0], values[1], values[2], values[3]);
                let length = end.wrapping_sub(start) as u32 + 1;
                let offset = del_start.wrapping_sub(start) as u32;
                let remove = del_end.wrapping_sub(del_start) as u32 + 1;
                if offset + remove > length {
                    self.command_error(&format!(
                        "Delete range {del_start:04X}H-{del_end:04X}H is outside {start:04X}H-{end:04X}H."
                    ));
                    return;
                }
                let mut old = Vec::with_capacity(length as usize);
                for i in 0..length {
                    old.push(self.cpu.mem.read(start.wrapping_add(i as u16)));
                }
                let mut new_data: Vec<u8> = Vec::with_capacity(length as usize);
                new_data.extend_from_slice(&old[..offset as usize]);
                new_data.extend_from_slice(&old[(offset + remove) as usize..]);
                for (i, byte) in new_data.iter().enumerate() {
                    self.cpu.mem.write(start.wrapping_add(i as u16), *byte);
                }
                for i in 0..remove {
                    self.cpu
                        .mem
                        .write(start.wrapping_add((new_data.len() as u32 + i) as u16), 0x00);
                }
                let new_end = if new_data.is_empty() {
                    start.wrapping_sub(1)
                } else {
                    start.wrapping_add((new_data.len() - 1) as u16)
                };
                self.center_view(start);
                let value = self.cpu.mem.read(start);
                self.display.show(&format!("{start:04X}"), &format!("{value:02X}"), None);
                let label = if cmd == "del" { "DEL" } else { "DELD" };
                self.status = format!(
                    "{label}: deleted {remove} byte(s) at {del_start:04X}H-{del_end:04X}H. Block is now {start:04X}H-{new_end:04X}H ({} bytes) with zero fill at the end.",
                    new_data.len()
                );
            }
            "strng" => {
                if values.len() < 3 {
                    return;
                }
                let (start, end, count) = (values[0], values[1], values[2]);
                let count = count as usize;
                let pattern: Vec<u8> = data[..count.min(data.len())].to_vec();
                let length = end.wrapping_sub(start) as u32 + 1;
                if count as u32 > length {
                    self.command_error("Search pattern is longer than the memory block.");
                    return;
                }
                let mut found_offset: Option<u32> = None;
                for offset in 0..=(length - count as u32) {
                    let mut matched = true;
                    for (j, expected) in pattern.iter().enumerate() {
                        let address = start.wrapping_add((offset + j as u32) as u16);
                        if self.cpu.mem.read(address) != *expected {
                            matched = false;
                            break;
                        }
                    }
                    if matched {
                        found_offset = Some(offset);
                        break;
                    }
                }
                let pattern_text = pattern
                    .iter()
                    .map(|b| format!("{b:02X}H"))
                    .collect::<Vec<_>>()
                    .join(" ");
                match found_offset {
                    None => {
                        self.display.set_raw("no    ", Some("Not found"));
                        self.status = format!(
                            "STRNG: pattern [{pattern_text}] not found in {start:04X}H-{end:04X}H."
                        );
                    }
                    Some(offset) => {
                        let addr = start.wrapping_add(offset as u16);
                        self.center_view(addr);
                        let value = self.cpu.mem.read(addr);
                        self.display.show(&format!("{addr:04X}"), &format!("{value:02X}"), None);
                        self.status = format!(
                            "STRNG: pattern [{pattern_text}] found at {addr:04X}H (offset {offset})."
                        );
                    }
                }
            }
            _ => self.command_error(&format!("Unknown command {cmd}.")),
        }
    }
}
