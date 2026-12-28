//! Intel 8085 opcode table and disassembler.
//!
//! The documented 8085 instruction set has 246 valid opcodes. Ten opcodes are
//! undocumented on the 8085 and are intentionally absent from the table.

use std::sync::LazyLock;

use super::memory::Memory;

pub const REGISTERS: [&str; 8] = ["B", "C", "D", "E", "H", "L", "M", "A"];
pub const PAIRS: [&str; 4] = ["BC", "DE", "HL", "SP"];
pub const PUSH_PAIRS: [&str; 4] = ["BC", "DE", "HL", "PSW"];
pub const ALU_NAMES: [&str; 8] = ["ADD", "ADC", "SUB", "SBB", "ANA", "XRA", "ORA", "CMP"];

#[derive(Clone, Copy, Debug)]
pub struct OpcodeInfo {
    pub opcode: u8,
    pub mnemonic: &'static str,
    pub size: u8,
    pub cycles: u8,
    pub cycles_not_taken: Option<u8>,
    pub fmt: Option<&'static str>,
    pub a: Option<u8>,
    pub b: Option<u8>,
}

struct Builder {
    table: [Option<OpcodeInfo>; 256],
}

impl Builder {
    fn new() -> Self {
        Self { table: [None; 256] }
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        opcode: u8,
        mnemonic: &'static str,
        size: u8,
        cycles: u8,
        cycles_not_taken: Option<u8>,
        fmt: Option<&'static str>,
        a: Option<u8>,
        b: Option<u8>,
    ) {
        self.table[opcode as usize] = Some(OpcodeInfo {
            opcode,
            mnemonic,
            size,
            cycles,
            cycles_not_taken,
            fmt,
            a,
            b,
        });
    }

    fn simple(&mut self, opcode: u8, mnemonic: &'static str, cycles: u8) {
        self.add(opcode, mnemonic, 1, cycles, None, None, None, None);
    }

    fn with_fmt(&mut self, opcode: u8, mnemonic: &'static str, cycles: u8, fmt: &'static str, a: u8) {
        self.add(opcode, mnemonic, 1, cycles, None, Some(fmt), Some(a), None);
    }
}

fn build_opcodes() -> [Option<OpcodeInfo>; 256] {
    let mut b = Builder::new();

    // 0x00 - 0x3F (except RIM/SIM and undocumented opcodes).
    b.simple(0x00, "NOP", 4);
    let rows: [(&str, &str, &str, &str); 4] = [
        ("B", "C", "B", "BC"),
        ("D", "E", "D", "DE"),
        ("H", "L", "H", "HL"),
        ("SP", "A", "SP", "SP"),
    ];
    for (row, &(_high_name, _low_name, _middle_name, _rp_mid)) in rows.iter().enumerate() {
        let row = row as u8;
        let base = row * 0x10;
        b.add(base + 0x01, "LXI", 3, 10, None, Some("{rp0},{d16}H"), Some(row), None);
        match row {
            0 => b.with_fmt(base + 0x02, "STAX", 7, "{rpb}", 0),
            1 => b.with_fmt(base + 0x02, "STAX", 7, "{rpb}", 1),
            2 => b.add(base + 0x02, "SHLD", 3, 16, None, Some("{a16}H"), None, None),
            _ => b.add(base + 0x02, "STA", 3, 13, None, Some("{a16}H"), None, None),
        }
        b.with_fmt(base + 0x03, "INX", 6, "{rp0}", row);
        // 0x04-0x06: INR/DCR/MVI for B, D, H and M (row 3).
        let low_reg: u8 = match row {
            0 => 0,
            1 => 2,
            2 => 4,
            _ => 6,
        };
        let low_cycles = if row == 3 { 10 } else { 4 };
        let low_mvi_cycles = if row == 3 { 10 } else { 7 };
        b.with_fmt(base + 0x04, "INR", low_cycles, "{r0}", low_reg);
        b.with_fmt(base + 0x05, "DCR", low_cycles, "{r0}", low_reg);
        b.add(base + 0x06, "MVI", 2, low_mvi_cycles, None, Some("{r0},{d8}H"), Some(low_reg), None);
        match row {
            0 => {
                b.simple(base + 0x07, "RLC", 4);
                b.with_fmt(base + 0x09, "DAD", 10, "{rp0}", 0);
                b.with_fmt(base + 0x0A, "LDAX", 7, "{rpb}", 0);
                b.with_fmt(base + 0x0B, "DCX", 6, "{rp0}", 0);
                b.with_fmt(base + 0x0C, "INR", 4, "{r0}", 1);
                b.with_fmt(base + 0x0D, "DCR", 4, "{r0}", 1);
                b.add(base + 0x0E, "MVI", 2, 7, None, Some("{r0},{d8}H"), Some(1), None);
                b.simple(base + 0x0F, "RRC", 4);
            }
            1 => {
                b.simple(base + 0x07, "RAL", 4);
                b.with_fmt(base + 0x09, "DAD", 10, "{rp0}", 1);
                b.with_fmt(base + 0x0A, "LDAX", 7, "{rpb}", 1);
                b.with_fmt(base + 0x0B, "DCX", 6, "{rp0}", 1);
                b.with_fmt(base + 0x0C, "INR", 4, "{r0}", 3);
                b.with_fmt(base + 0x0D, "DCR", 4, "{r0}", 3);
                b.add(base + 0x0E, "MVI", 2, 7, None, Some("{r0},{d8}H"), Some(3), None);
                b.simple(base + 0x0F, "RAR", 4);
            }
            2 => {
                b.simple(base + 0x00, "RIM", 4);
                b.simple(base + 0x07, "DAA", 4);
                b.with_fmt(base + 0x09, "DAD", 10, "{rp0}", 2);
                b.add(base + 0x0A, "LHLD", 3, 16, None, Some("{a16}H"), None, None);
                b.with_fmt(base + 0x0B, "DCX", 6, "{rp0}", 2);
                b.with_fmt(base + 0x0C, "INR", 4, "{r0}", 5);
                b.with_fmt(base + 0x0D, "DCR", 4, "{r0}", 5);
                b.add(base + 0x0E, "MVI", 2, 7, None, Some("{r0},{d8}H"), Some(5), None);
                b.simple(base + 0x0F, "CMA", 4);
            }
            _ => {
                b.simple(base + 0x00, "SIM", 4);
                b.simple(base + 0x07, "STC", 4);
                b.with_fmt(base + 0x09, "DAD", 10, "{rp0}", 3);
                b.add(base + 0x0A, "LDA", 3, 13, None, Some("{a16}H"), None, None);
                b.with_fmt(base + 0x0B, "DCX", 6, "{rp0}", 3);
                b.with_fmt(base + 0x0C, "INR", 4, "{r0}", 7);
                b.with_fmt(base + 0x0D, "DCR", 4, "{r0}", 7);
                b.add(base + 0x0E, "MVI", 2, 7, None, Some("{r0},{d8}H"), Some(7), None);
                b.simple(base + 0x0F, "CMC", 4);
            }
        }
    }

    // 0x40 - 0x7F: MOV dst, src and HLT.
    for op in 0x40u8..0x80 {
        if op == 0x76 {
            b.simple(op, "HLT", 5);
            continue;
        }
        let dst = (op >> 3) & 0x07;
        let src = op & 0x07;
        let cycles = if dst == 6 || src == 6 { 7 } else { 4 };
        b.add(op, "MOV", 1, cycles, None, Some("{r0},{r1}"), Some(dst), Some(src));
    }

    // 0x80 - 0xBF: ALU operations with register or memory operand.
    for op in 0x80u8..0xC0 {
        let name = ALU_NAMES[((op - 0x80) >> 3) as usize];
        let reg = op & 0x07;
        let cycles = if reg == 6 { 7 } else { 4 };
        b.add(op, name, 1, cycles, None, Some("{r0}"), Some(reg), None);
    }

    // 0xC0 - 0xFF.
    let c = |b: &mut Builder, op, mn, size, cyc, nt, fmt, a| {
        b.add(op, mn, size, cyc, nt, fmt, a, None);
    };
    c(&mut b, 0xC0, "RNZ", 1, 12, Some(6), None, None);
    c(&mut b, 0xC1, "POP", 1, 10, None, Some("{rp0}"), Some(0));
    c(&mut b, 0xC2, "JNZ", 3, 10, None, Some("{a16}H"), None);
    c(&mut b, 0xC3, "JMP", 3, 10, None, Some("{a16}H"), None);
    c(&mut b, 0xC4, "CNZ", 3, 18, Some(12), Some("{a16}H"), None);
    c(&mut b, 0xC5, "PUSH", 1, 12, None, Some("{rp0}"), Some(0));
    c(&mut b, 0xC6, "ADI", 2, 7, None, Some("{d8}H"), None);
    c(&mut b, 0xC7, "RST", 1, 12, None, Some("{rst}"), Some(0));
    c(&mut b, 0xC8, "RZ", 1, 12, Some(6), None, None);
    c(&mut b, 0xC9, "RET", 1, 10, None, None, None);
    c(&mut b, 0xCA, "JZ", 3, 10, None, Some("{a16}H"), None);
    c(&mut b, 0xCC, "CZ", 3, 18, Some(12), Some("{a16}H"), None);
    c(&mut b, 0xCD, "CALL", 3, 18, None, Some("{a16}H"), None);
    c(&mut b, 0xCE, "ACI", 2, 7, None, Some("{d8}H"), None);
    c(&mut b, 0xCF, "RST", 1, 12, None, Some("{rst}"), Some(1));

    c(&mut b, 0xD0, "RNC", 1, 12, Some(6), None, None);
    c(&mut b, 0xD1, "POP", 1, 10, None, Some("{rp0}"), Some(1));
    c(&mut b, 0xD2, "JNC", 3, 10, None, Some("{a16}H"), None);
    c(&mut b, 0xD3, "OUT", 2, 10, None, Some("{port}H"), None);
    c(&mut b, 0xD4, "CNC", 3, 18, Some(12), Some("{a16}H"), None);
    c(&mut b, 0xD5, "PUSH", 1, 12, None, Some("{rp0}"), Some(1));
    c(&mut b, 0xD6, "SUI", 2, 7, None, Some("{d8}H"), None);
    c(&mut b, 0xD7, "RST", 1, 12, None, Some("{rst}"), Some(2));
    c(&mut b, 0xD8, "RC", 1, 12, Some(6), None, None);
    c(&mut b, 0xDA, "JC", 3, 10, None, Some("{a16}H"), None);
    c(&mut b, 0xDB, "IN", 2, 10, None, Some("{port}H"), None);
    c(&mut b, 0xDC, "CC", 3, 18, Some(12), Some("{a16}H"), None);
    c(&mut b, 0xDE, "SBI", 2, 7, None, Some("{d8}H"), None);
    c(&mut b, 0xDF, "RST", 1, 12, None, Some("{rst}"), Some(3));

    c(&mut b, 0xE0, "RPO", 1, 12, Some(6), None, None);
    c(&mut b, 0xE1, "POP", 1, 10, None, Some("{rp0}"), Some(2));
    c(&mut b, 0xE2, "JPO", 3, 10, None, Some("{a16}H"), None);
    c(&mut b, 0xE3, "XTHL", 1, 16, None, None, None);
    c(&mut b, 0xE4, "CPO", 3, 18, Some(12), Some("{a16}H"), None);
    c(&mut b, 0xE5, "PUSH", 1, 12, None, Some("{rp0}"), Some(2));
    c(&mut b, 0xE6, "ANI", 2, 7, None, Some("{d8}H"), None);
    c(&mut b, 0xE7, "RST", 1, 12, None, Some("{rst}"), Some(4));
    c(&mut b, 0xE8, "RPE", 1, 12, Some(6), None, None);
    c(&mut b, 0xE9, "PCHL", 1, 6, None, None, None);
    c(&mut b, 0xEA, "JPE", 3, 10, None, Some("{a16}H"), None);
    c(&mut b, 0xEB, "XCHG", 1, 4, None, None, None);
    c(&mut b, 0xEC, "CPE", 3, 18, Some(12), Some("{a16}H"), None);
    c(&mut b, 0xEE, "XRI", 2, 7, None, Some("{d8}H"), None);
    c(&mut b, 0xEF, "RST", 1, 12, None, Some("{rst}"), Some(5));

    c(&mut b, 0xF0, "RP", 1, 12, Some(6), None, None);
    c(&mut b, 0xF1, "POP", 1, 10, None, Some("{rp0}"), Some(3));
    c(&mut b, 0xF2, "JP", 3, 10, None, Some("{a16}H"), None);
    c(&mut b, 0xF3, "DI", 1, 4, None, None, None);
    c(&mut b, 0xF4, "CP", 3, 18, Some(12), Some("{a16}H"), None);
    c(&mut b, 0xF5, "PUSH", 1, 12, None, Some("{rp0}"), Some(3));
    c(&mut b, 0xF6, "ORI", 2, 7, None, Some("{d8}H"), None);
    c(&mut b, 0xF7, "RST", 1, 12, None, Some("{rst}"), Some(6));
    c(&mut b, 0xF8, "RM", 1, 12, Some(6), None, None);
    c(&mut b, 0xF9, "SPHL", 1, 6, None, None, None);
    c(&mut b, 0xFA, "JM", 3, 10, None, Some("{a16}H"), None);
    c(&mut b, 0xFB, "EI", 1, 4, None, None, None);
    c(&mut b, 0xFC, "CM", 3, 18, Some(12), Some("{a16}H"), None);
    c(&mut b, 0xFE, "CPI", 2, 7, None, Some("{d8}H"), None);
    c(&mut b, 0xFF, "RST", 1, 12, None, Some("{rst}"), Some(7));

    b.table
}

pub static OPCODES: LazyLock<[Option<OpcodeInfo>; 256]> = LazyLock::new(build_opcodes);

const UNDOCUMENTED: [u8; 10] = [0x08, 0x10, 0x18, 0x28, 0x38, 0xCB, 0xD9, 0xDD, 0xED, 0xFD];

pub fn undocumented_opcodes() -> &'static [u8; 10] {
    &UNDOCUMENTED
}

pub fn is_valid_opcode(opcode: u8) -> bool {
    OPCODES[opcode as usize].is_some()
}

pub fn opcode_count() -> usize {
    OPCODES.iter().filter(|entry| entry.is_some()).count()
}

/// Format one instruction from its raw bytes.
pub fn format_instruction(info: &OpcodeInfo, data: &[u8]) -> String {
    let fmt = match info.fmt {
        None => return info.mnemonic.to_string(),
        Some(fmt) => fmt,
    };
    let b1 = data.get(1).copied().unwrap_or(0);
    let b2 = data.get(2).copied().unwrap_or(0);
    let word = (b1 as u16) | ((b2 as u16) << 8);

    let reg = |value: Option<u8>| -> &'static str {
        value.map(|code| REGISTERS[(code & 7) as usize]).unwrap_or("")
    };
    let mut rp0: &str = match info.a {
        Some(code) if (code as usize) < PUSH_PAIRS.len() => PUSH_PAIRS[code as usize],
        _ => "",
    };
    // LXI / DAD / INX / DCX use the normal pair table, not PSW.
    if matches!(info.mnemonic, "LXI" | "DAD" | "INX" | "DCX") {
        if let Some(code) = info.a {
            rp0 = ["B", "D", "H", "SP"][(code & 3) as usize];
        }
    }
    let values: [(&str, String); 9] = [
        ("{r0}", reg(info.a).to_string()),
        ("{r1}", reg(info.b).to_string()),
        ("{rp0}", rp0.to_string()),
        ("{rpb}", if info.a == Some(0) { "B" } else { "D" }.to_string()),
        ("{d8}", format!("{b1:02X}")),
        ("{d16}", format!("{word:04X}")),
        ("{a16}", format!("{word:04X}")),
        ("{port}", format!("{b1:02X}")),
        ("{rst}", info.a.unwrap_or(0).to_string()),
    ];
    let mut text = fmt.to_string();
    for (token, value) in values {
        text = text.replace(token, &value);
    }
    format!("{} {}", info.mnemonic, text).trim().to_string()
}

/// Return the disassembled text and size for the instruction at an address.
pub fn disassemble_one(memory: &Memory, address: u16) -> (String, u8) {
    let opcode = memory.read(address);
    match &OPCODES[opcode as usize] {
        None => (format!("DB {opcode:02X}H ; undocumented"), 1),
        Some(info) => {
            let size = info.size;
            let mut data = Vec::with_capacity(size as usize);
            for i in 0..size {
                data.push(memory.read(address.wrapping_add(i as u16)));
            }
            (format_instruction(info, &data), size)
        }
    }
}
