//! Intel 8085 CPU emulator.
//!
//! All instruction execution, register changes, flag calculations, stack
//! operations and memory accesses happen here. The interpreter covers the
//! documented Intel 8085 instruction set (246 valid opcodes).

pub mod decoder;
pub mod flags;
pub mod memory;
pub mod registers;

use std::fmt;
use std::time::Instant;

use serde_json::{json, Value};

use decoder::{format_instruction, OpcodeInfo, OPCODES};
use flags::Flags;
use memory::Memory;
use registers::Registers;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IllegalInstruction {
    pub opcode: u8,
    pub address: u16,
}

impl fmt::Display for IllegalInstruction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Illegal opcode {:02X}H at {:04X}H",
            self.opcode, self.address
        )
    }
}

impl std::error::Error for IllegalInstruction {}

#[derive(Debug, Clone)]
pub struct StepResult {
    pub address: u16,
    pub opcode: u8,
    pub data: Vec<u8>,
    pub mnemonic: String,
    pub cycles: u32,
    pub halted: bool,
}

#[derive(Debug, Clone)]
pub struct RunResult {
    pub reason: &'static str,
    pub steps: u64,
    pub cycles: u64,
    pub last_pc: u16,
    pub message: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PendingInterrupts {
    pub trap: bool,
    pub rst75: bool,
    pub rst65: bool,
    pub rst55: bool,
    pub intr: bool,
}

pub struct CPU {
    pub mem: Memory,
    pub regs: Registers,
    pub halted: bool,
    pub cycles: u64,
    pub instructions: u64,
    pub last_instruction: String,
    pub last_pc: u16,
    pub io_ports: std::collections::HashMap<u8, u8>,
    pub ien: bool,
    pub ei_pending: bool,
    pub interrupt_mask: u8, // SIM bits 0..2: RST7.5, RST6.5, RST5.5
    pub sid: u8,
    pub sod: bool,
    pub pending: PendingInterrupts,
    pub interrupt_count: u64,
    raw: Vec<u8>,
}

impl Default for CPU {
    fn default() -> Self {
        Self::new(Memory::new())
    }
}

impl CPU {
    pub fn new(memory: Memory) -> Self {
        Self {
            mem: memory,
            regs: Registers::default(),
            halted: false,
            cycles: 0,
            instructions: 0,
            last_instruction: "--".to_string(),
            last_pc: 0,
            io_ports: std::collections::HashMap::new(),
            ien: false,
            ei_pending: false,
            interrupt_mask: 0,
            sid: 0,
            sod: false,
            pending: PendingInterrupts::default(),
            interrupt_count: 0,
            raw: Vec::with_capacity(3),
        }
    }

    // ------------------------------------------------------------------
    // Lifecycle and state
    // ------------------------------------------------------------------
    /// Hardware reset: registers return to their reset state.
    pub fn reset(&mut self) {
        self.regs.reset();
        self.halted = false;
        self.cycles = 0;
        self.instructions = 0;
        self.last_instruction = "--".to_string();
        self.last_pc = 0;
        self.ien = false;
        self.ei_pending = false;
        self.interrupt_mask = 0;
        self.sod = false;
        self.pending = PendingInterrupts::default();
        self.interrupt_count = 0;
    }

    pub fn state_json(&self) -> Value {
        json!({
            "registers": self.regs.to_json(),
            "halted": self.halted,
            "cycles": self.cycles,
            "instructions": self.instructions,
            "last_instruction": self.last_instruction,
            "last_pc": self.last_pc,
            "ien": self.ien,
            "interrupt_mask": self.interrupt_mask,
            "sod": self.sod as u8,
            "interrupts": {
                "TRAP": self.pending.trap,
                "RST7.5": self.pending.rst75,
                "RST6.5": self.pending.rst65,
                "RST5.5": self.pending.rst55,
                "INTR": self.pending.intr,
            },
            "interrupt_count": self.interrupt_count,
        })
    }

    // ------------------------------------------------------------------
    // Interrupts
    // ------------------------------------------------------------------
    pub fn request_interrupt(&mut self, name: &str, value: bool) -> Result<(), String> {
        match name.to_ascii_uppercase().as_str() {
            "TRAP" => self.pending.trap = value,
            "RST7.5" => self.pending.rst75 = value,
            "RST6.5" => self.pending.rst65 = value,
            "RST5.5" => self.pending.rst55 = value,
            "INTR" => self.pending.intr = value,
            _ => return Err(format!("Unknown interrupt source: {name}")),
        }
        Ok(())
    }

    fn service_pending_interrupt(&mut self) -> Option<&'static str> {
        let p = self.pending;
        let source = if p.trap {
            Some(("TRAP", 0x0024u16))
        } else if self.ien && p.rst75 && (self.interrupt_mask & 0x01) == 0 {
            Some(("RST7.5", 0x003C))
        } else if self.ien && p.rst65 && (self.interrupt_mask & 0x02) == 0 {
            Some(("RST6.5", 0x0034))
        } else if self.ien && p.rst55 && (self.interrupt_mask & 0x04) == 0 {
            Some(("RST5.5", 0x002C))
        } else if self.ien && p.intr {
            // INTR is acknowledged by an externally supplied RST 5.5 opcode.
            Some(("INTR", 0x002C))
        } else {
            None
        };
        let (name, vector) = source?;
        self.push16(self.regs.pc);
        self.regs.pc = vector;
        self.ien = false;
        self.ei_pending = false;
        match name {
            "TRAP" => self.pending.trap = false,
            "RST7.5" => self.pending.rst75 = false,
            "RST6.5" => self.pending.rst65 = false,
            "RST5.5" => self.pending.rst55 = false,
            _ => self.pending.intr = false,
        }
        self.interrupt_count += 1;
        self.last_instruction = format!("INTERRUPT {name}");
        Some(name)
    }

    fn rim(&mut self) {
        let mut a = 0u8;
        if self.pending.intr {
            a |= 0x01;
        }
        if self.ien {
            a |= 0x02;
        }
        if self.pending.rst55 {
            a |= 0x04;
        }
        if self.pending.rst65 {
            a |= 0x08;
        }
        if self.pending.rst75 {
            a |= 0x10;
        }
        if self.sid != 0 {
            a |= 0x20;
        }
        self.regs.a = a;
    }

    fn sim(&mut self) {
        let a = self.regs.a;
        self.interrupt_mask = a & 0x07;
        if a & 0x10 != 0 {
            // reset RST 7.5 pending latch
            self.pending.rst75 = false;
        }
        self.sod = a & 0x40 != 0;
    }

    // ------------------------------------------------------------------
    // Bus and register helpers
    // ------------------------------------------------------------------
    #[inline]
    pub fn fetch(&mut self) -> u8 {
        let value = self.mem.read(self.regs.pc);
        self.regs.pc = self.regs.pc.wrapping_add(1);
        self.raw.push(value);
        value
    }

    #[inline]
    pub fn fetch16(&mut self) -> u16 {
        let low = self.fetch() as u16;
        let high = self.fetch() as u16;
        low | (high << 8)
    }

    #[inline]
    fn read_r(&self, code: u8) -> u8 {
        if code == 6 {
            self.mem.read(self.regs.hl())
        } else {
            self.regs.get8(code)
        }
    }

    #[inline]
    fn write_r(&mut self, code: u8, value: u8) {
        if code == 6 {
            let hl = self.regs.hl();
            self.mem.write(hl, value);
        } else {
            self.regs.set8(code, value);
        }
    }

    #[inline]
    fn push16(&mut self, value: u16) {
        self.regs.sp = self.regs.sp.wrapping_sub(2);
        self.mem.write16(self.regs.sp, value);
    }

    #[inline]
    fn pop16(&mut self) -> u16 {
        let value = self.mem.read16(self.regs.sp);
        self.regs.sp = self.regs.sp.wrapping_add(2);
        value
    }

    // ------------------------------------------------------------------
    // ALU helpers
    // ------------------------------------------------------------------
    #[inline]
    fn add(&mut self, value: u8, carry_in: u8) {
        let a = self.regs.a;
        let total = a as u16 + value as u16 + carry_in as u16;
        let ac = ((a & 0x0F) as u16 + (value & 0x0F) as u16 + carry_in as u16) > 0x0F;
        self.regs.a = total as u8;
        self.regs.flags.set_arithmetic(self.regs.a, total > 0xFF, ac);
    }

    #[inline]
    fn subtract(&mut self, value: u8, borrow_in: u8, store: bool) {
        let a = self.regs.a;
        let total = a as i16 - value as i16 - borrow_in as i16;
        let ac = (a & 0x0F) < ((value & 0x0F) + borrow_in);
        let result = total as u8;
        self.regs.flags.set_arithmetic(result, total < 0, ac);
        if store {
            self.regs.a = result;
        }
    }

    #[inline]
    fn alu(&mut self, kind: u8, value: u8) {
        match kind & 7 {
            0 => self.add(value, 0),
            1 => {
                let carry = self.regs.flags.cy() as u8;
                self.add(value, carry);
            }
            2 => self.subtract(value, 0, true),
            3 => {
                let carry = self.regs.flags.cy() as u8;
                self.subtract(value, carry, true);
            }
            4 => {
                // ANA
                self.regs.a &= value;
                let a = self.regs.a;
                let flags: &mut Flags = &mut self.regs.flags;
                flags.set_szp(a);
                flags.set_ac(true); // 8085 ANA always sets AC
                flags.set_cy(false);
            }
            5 => {
                // XRA
                self.regs.a ^= value;
                let a = self.regs.a;
                let flags = &mut self.regs.flags;
                flags.set_szp(a);
                flags.set_ac(false);
                flags.set_cy(false);
            }
            6 => {
                // ORA
                self.regs.a |= value;
                let a = self.regs.a;
                let flags = &mut self.regs.flags;
                flags.set_szp(a);
                flags.set_ac(false);
                flags.set_cy(false);
            }
            _ => self.subtract(value, 0, false), // CMP
        }
    }

    #[inline]
    fn inr(&mut self, code: u8) {
        let value = self.read_r(code);
        let result = value.wrapping_add(1);
        self.write_r(code, result);
        self.regs.flags.set_szp_ac(result, (value & 0x0F) == 0x0F);
    }

    #[inline]
    fn dcr(&mut self, code: u8) {
        let value = self.read_r(code);
        let result = value.wrapping_sub(1);
        self.write_r(code, result);
        self.regs.flags.set_szp_ac(result, (value & 0x0F) == 0x00);
    }

    fn daa(&mut self) {
        let a = self.regs.a;
        let mut correction = 0u8;
        let mut carry = self.regs.flags.cy();
        if (a & 0x0F) > 0x09 || self.regs.flags.ac() {
            correction |= 0x06;
        }
        if a > 0x99 || carry {
            correction |= 0x60;
            carry = true;
        }
        let result = a.wrapping_add(correction);
        let new_ac = ((a & 0x0F) as u16 + (correction & 0x0F) as u16) > 0x0F;
        self.regs.a = result;
        let flags = &mut self.regs.flags;
        flags.set_szp(result);
        flags.set_ac(new_ac);
        flags.set_cy(carry);
    }

    #[inline]
    fn condition(&self, code: u8) -> bool {
        let flags = &self.regs.flags;
        match code & 7 {
            0 => !flags.zero(),  // NZ
            1 => flags.zero(),   // Z
            2 => !flags.cy(),    // NC
            3 => flags.cy(),     // C
            4 => !flags.parity(), // PO
            5 => flags.parity(), // PE
            6 => !flags.sign(),  // P
            _ => flags.sign(),   // M
        }
    }

    // ------------------------------------------------------------------
    // Execution
    // ------------------------------------------------------------------
    /// Execute one instruction (or accept one pending interrupt).
    pub fn step(&mut self) -> Result<StepResult, IllegalInstruction> {
        if self.halted {
            return Ok(StepResult {
                address: self.regs.pc,
                opcode: 0x76,
                data: vec![0x76],
                mnemonic: "HLT (halted)".to_string(),
                cycles: 0,
                halted: true,
            });
        }

        let enable_after = self.ei_pending;
        self.ei_pending = false;

        let start_pc = self.regs.pc;
        if let Some(source) = self.service_pending_interrupt() {
            if enable_after {
                self.ien = true;
            }
            let mnemonic = format!("INTERRUPT {source}");
            return Ok(StepResult {
                address: start_pc,
                opcode: 0,
                data: Vec::new(),
                mnemonic,
                cycles: 12,
                halted: false,
            });
        }

        self.raw.clear();
        let opcode = self.fetch();
        let info: OpcodeInfo = match &OPCODES[opcode as usize] {
            Some(info) => *info,
            None => {
                self.regs.pc = start_pc; // leave PC on the offending opcode
                return Err(IllegalInstruction {
                    opcode,
                    address: start_pc,
                });
            }
        };

        self.last_pc = start_pc;
        let not_taken = self.execute(opcode, &info);
        let cycles = if not_taken {
            info.cycles_not_taken.unwrap_or(info.cycles)
        } else {
            info.cycles
        };
        self.cycles += cycles as u64;
        self.instructions += 1;
        let data = self.raw[..(info.size as usize).min(self.raw.len())].to_vec();
        self.last_instruction = format_instruction(&info, &data);
        let result = StepResult {
            address: start_pc,
            opcode,
            data,
            mnemonic: self.last_instruction.clone(),
            cycles: cycles as u32,
            halted: self.halted,
        };

        if enable_after {
            self.ien = true;
        }
        Ok(result)
    }

    /// Run until HLT, an error, or a safety limit.
    pub fn run(&mut self, max_steps: u64, max_seconds: f64) -> RunResult {
        if self.halted {
            return RunResult {
                reason: "halted",
                steps: 0,
                cycles: 0,
                last_pc: self.regs.pc,
                message: "CPU is already halted".to_string(),
            };
        }
        let started = Instant::now();
        let mut steps = 0u64;
        let start_cycles = self.cycles;
        while steps < max_steps {
            let result = match self.step() {
                Ok(result) => result,
                Err(exc) => {
                    return RunResult {
                        reason: "illegal",
                        steps,
                        cycles: self.cycles - start_cycles,
                        last_pc: exc.address,
                        message: exc.to_string(),
                    }
                }
            };
            steps += 1;
            if result.halted {
                return RunResult {
                    reason: "halted",
                    steps,
                    cycles: self.cycles - start_cycles,
                    last_pc: result.address,
                    message: "Program halted (HLT)".to_string(),
                };
            }
            if (steps & 0x7FF) == 0 && started.elapsed().as_secs_f64() > max_seconds {
                return RunResult {
                    reason: "timeout",
                    steps,
                    cycles: self.cycles - start_cycles,
                    last_pc: self.regs.pc,
                    message: format!("Stopped after {steps} instructions (time limit)"),
                };
            }
        }
        RunResult {
            reason: "limit",
            steps,
            cycles: self.cycles - start_cycles,
            last_pc: self.regs.pc,
            message: format!("Stopped after {steps} instructions (step limit)"),
        }
    }

    /// Execute one decoded opcode. Return true if a branch was not taken.
    fn execute(&mut self, op: u8, info: &OpcodeInfo) -> bool {
        match op {
            0x00 => false, // NOP
            0x76 => {
                // HLT
                self.halted = true;
                false
            }

            // LXI rp, d16
            0x01 | 0x11 | 0x21 | 0x31 => {
                let value = self.fetch16();
                self.regs.set_pair(op >> 4, value);
                false
            }
            // STAX B / STAX D
            0x02 => {
                let address = self.regs.bc();
                self.mem.write(address, self.regs.a);
                false
            }
            0x12 => {
                let address = self.regs.de();
                self.mem.write(address, self.regs.a);
                false
            }
            // LDAX B / LDAX D
            0x0A => {
                let address = self.regs.bc();
                self.regs.a = self.mem.read(address);
                false
            }
            0x1A => {
                let address = self.regs.de();
                self.regs.a = self.mem.read(address);
                false
            }
            // SHLD / LHLD / STA / LDA
            0x22 => {
                let address = self.fetch16();
                let hl = self.regs.hl();
                self.mem.write16(address, hl);
                false
            }
            0x2A => {
                let address = self.fetch16();
                let value = self.mem.read16(address);
                self.regs.set_hl(value);
                false
            }
            0x32 => {
                let address = self.fetch16();
                self.mem.write(address, self.regs.a);
                false
            }
            0x3A => {
                let address = self.fetch16();
                self.regs.a = self.mem.read(address);
                false
            }
            // INX rp
            0x03 | 0x13 | 0x23 | 0x33 => {
                let pair = op >> 4;
                let value = self.regs.pair(pair).wrapping_add(1);
                self.regs.set_pair(pair, value);
                false
            }
            // DCX rp
            0x0B | 0x1B | 0x2B | 0x3B => {
                let pair = op >> 4;
                let value = self.regs.pair(pair).wrapping_sub(1);
                self.regs.set_pair(pair, value);
                false
            }
            // DAD rp
            0x09 | 0x19 | 0x29 | 0x39 => {
                let pair = op >> 4;
                let total = self.regs.hl() as u32 + self.regs.pair(pair) as u32;
                self.regs.flags.set_cy(total > 0xFFFF);
                self.regs.set_hl(total as u16);
                false
            }
            // INR r / DCR r (including M)
            0x04 | 0x0C | 0x14 | 0x1C | 0x24 | 0x2C | 0x34 | 0x3C => {
                self.inr((op >> 3) & 7);
                false
            }
            0x05 | 0x0D | 0x15 | 0x1D | 0x25 | 0x2D | 0x35 | 0x3D => {
                self.dcr((op >> 3) & 7);
                false
            }
            // MVI r, d8
            0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x36 | 0x3E => {
                let value = self.fetch();
                self.write_r((op >> 3) & 7, value);
                false
            }
            // Rotate / special accumulator instructions
            0x07 => {
                // RLC
                let bit = (self.regs.a >> 7) & 1;
                self.regs.a = (self.regs.a << 1) | bit;
                self.regs.flags.set_cy(bit != 0);
                false
            }
            0x0F => {
                // RRC
                let bit = self.regs.a & 1;
                self.regs.a = (self.regs.a >> 1) | (bit << 7);
                self.regs.flags.set_cy(bit != 0);
                false
            }
            0x17 => {
                // RAL
                let old_carry = self.regs.flags.cy() as u8;
                self.regs.flags.set_cy(self.regs.a & 0x80 != 0);
                self.regs.a = (self.regs.a << 1) | old_carry;
                false
            }
            0x1F => {
                // RAR
                let old_carry = self.regs.flags.cy() as u8;
                self.regs.flags.set_cy(self.regs.a & 0x01 != 0);
                self.regs.a = (self.regs.a >> 1) | (old_carry << 7);
                false
            }
            0x20 => {
                // RIM
                self.rim();
                false
            }
            0x27 => {
                // DAA
                self.daa();
                false
            }
            0x2F => {
                // CMA
                self.regs.a = !self.regs.a;
                false
            }
            0x30 => {
                // SIM
                self.sim();
                false
            }
            0x37 => {
                // STC
                self.regs.flags.set_cy(true);
                false
            }
            0x3F => {
                // CMC
                let carry = self.regs.flags.cy();
                self.regs.flags.set_cy(!carry);
                false
            }

            // MOV dst, src
            0x40..=0x7F => {
                let dst = (op >> 3) & 7;
                let src = op & 7;
                let value = self.read_r(src);
                self.write_r(dst, value);
                false
            }

            // ALU operations with register or memory operand
            0x80..=0xBF => {
                let kind = (op - 0x80) >> 3;
                let reg = op & 7;
                let value = self.read_r(reg);
                self.alu(kind, value);
                false
            }

            // ALU immediate operations
            0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE => {
                let kind = (op >> 3) & 7;
                let value = self.fetch();
                self.alu(kind, value);
                false
            }

            // JMP / Jcc
            0xC3 => {
                let target = self.fetch16();
                self.regs.pc = target;
                false
            }
            0xC2 | 0xCA | 0xD2 | 0xDA | 0xE2 | 0xEA | 0xF2 | 0xFA => {
                let target = self.fetch16();
                if self.condition((op >> 3) & 7) {
                    self.regs.pc = target;
                    false
                } else {
                    true
                }
            }

            // CALL / Ccc
            0xCD => {
                let target = self.fetch16();
                self.push16(self.regs.pc);
                self.regs.pc = target;
                false
            }
            0xC4 | 0xCC | 0xD4 | 0xDC | 0xE4 | 0xEC | 0xF4 | 0xFC => {
                let target = self.fetch16();
                if self.condition((op >> 3) & 7) {
                    self.push16(self.regs.pc);
                    self.regs.pc = target;
                    false
                } else {
                    true
                }
            }

            // RET / Rcc
            0xC9 => {
                self.regs.pc = self.pop16();
                false
            }
            0xC0 | 0xC8 | 0xD0 | 0xD8 | 0xE0 | 0xE8 | 0xF0 | 0xF8 => {
                if self.condition((op >> 3) & 7) {
                    self.regs.pc = self.pop16();
                    false
                } else {
                    true
                }
            }

            // RST n
            0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => {
                let vector = ((op >> 3) & 7) as u16 * 8;
                self.push16(self.regs.pc);
                self.regs.pc = vector;
                false
            }

            // PUSH / POP
            0xC5 | 0xD5 | 0xE5 | 0xF5 => {
                let value = self.regs.get_push_pair((op >> 4) & 3);
                self.push16(value);
                false
            }
            0xC1 | 0xD1 | 0xE1 | 0xF1 => {
                let value = self.pop16();
                self.regs.set_push_pair((op >> 4) & 3, value);
                false
            }

            // XTHL
            0xE3 => {
                let low = self.mem.read(self.regs.sp);
                let high = self.mem.read(self.regs.sp.wrapping_add(1));
                self.mem.write(self.regs.sp, self.regs.l);
                self.mem
                    .write(self.regs.sp.wrapping_add(1), self.regs.h);
                self.regs.l = low;
                self.regs.h = high;
                false
            }
            // PCHL
            0xE9 => {
                self.regs.pc = self.regs.hl();
                false
            }
            // XCHG
            0xEB => {
                let hl = self.regs.hl();
                let de = self.regs.de();
                self.regs.set_hl(de);
                self.regs.set_de(hl);
                false
            }
            // SPHL
            0xF9 => {
                self.regs.sp = self.regs.hl();
                false
            }

            // IN / OUT
            0xDB => {
                let port = self.fetch();
                self.regs.a = self.io_ports.get(&port).copied().unwrap_or(0xFF);
                false
            }
            0xD3 => {
                let port = self.fetch();
                self.io_ports.insert(port, self.regs.a);
                false
            }

            // EI / DI
            0xFB => {
                self.ei_pending = true;
                false
            }
            0xF3 => {
                self.ien = false;
                self.ei_pending = false;
                false
            }

            _ => {
                // Should be unreachable: undocumented opcodes are rejected in step().
                let _ = info;
                false
            }
        }
    }

    /// Disassemble the instruction at an address in CPU memory.
    pub fn disassemble_at(&self, address: u16) -> (String, u8) {
        decoder::disassemble_one(&self.mem, address)
    }
}
