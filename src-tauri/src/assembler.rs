//! Two-pass assembler for the documented Intel 8085 instruction set.
//!
//! Supported syntax:
//!     LABEL:  MNEMONIC operand, operand   ; comment
//!     NAME    EQU 1234H
//!             ORG 2000H
//!             DB 49H, 56H, 'OK'
//!             DW 2050H
//!             DS 4
//!             END
//! Numbers may be written as 12H, 0x12, 1010B, 17O/Q or decimal.

use std::collections::BTreeMap;

use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct AssemblyError(pub String);

type AResult<T> = Result<T, AssemblyError>;

fn err<T>(message: impl Into<String>) -> AResult<T> {
    Err(AssemblyError(message.into()))
}

#[derive(Debug, Clone)]
pub struct ListingRow {
    pub line: usize,
    pub address: u16,
    pub bytes: Vec<u8>,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct AssemblyResult {
    pub code: BTreeMap<u16, u8>,
    pub listing: Vec<ListingRow>,
    pub errors: Vec<String>,
    pub start: u16,
    pub end: u16,
    pub symbols: BTreeMap<String, u16>,
}

impl AssemblyResult {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn to_json(&self) -> Value {
        let listing: Vec<Value> = self
            .listing
            .iter()
            .map(|row| {
                json!({
                    "line": row.line,
                    "address": row.address,
                    "bytes": row.bytes,
                    "text": row.text,
                })
            })
            .collect();
        let symbols: serde_json::Map<String, Value> = self
            .symbols
            .iter()
            .map(|(k, v)| (k.clone(), json!(v)))
            .collect();
        json!({
            "ok": self.ok(),
            "errors": self.errors,
            "start": self.start,
            "end": self.end,
            "size": self.code.len(),
            "listing": listing,
            "symbols": Value::Object(symbols),
        })
    }
}

fn is_hex_digit(c: char) -> bool {
    c.is_ascii_hexdigit()
}

fn is_label(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Split comma-separated operands while respecting quotes.
pub fn split_operands(text: &str) -> Vec<String> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for ch in text.chars() {
        if let Some(q) = quote {
            current.push(ch);
            if ch == q {
                quote = None;
            }
        } else if ch == '\'' || ch == '"' {
            quote = Some(ch);
            current.push(ch);
        } else if ch == ',' {
            parts.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    parts.push(current.trim().to_string());
    parts
}

fn parse_string(token: &str) -> Option<Vec<u8>> {
    let token = token.trim();
    let chars: Vec<char> = token.chars().collect();
    if chars.len() >= 2 && chars[0] == chars[chars.len() - 1] && (chars[0] == '\'' || chars[0] == '"')
    {
        let body = &chars[1..chars.len() - 1];
        let mut out = Vec::new();
        let mut i = 0;
        while i < body.len() {
            if body[i] == '\\' && i + 1 < body.len() {
                i += 1;
                let c = body[i];
                let value = match c {
                    'n' => 10u32,
                    'r' => 13,
                    't' => 9,
                    '0' => 0,
                    _ => c as u32,
                };
                out.push((value & 0xFF) as u8);
            } else {
                out.push((body[i] as u32 & 0xFF) as u8);
            }
            i += 1;
        }
        return Some(out);
    }
    None
}

fn parse_decimal(text: &str) -> Option<i64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    text.parse::<i64>().ok()
}

fn number(token: &str, symbols: &BTreeMap<String, u16>, allow_negative: bool) -> AResult<i64> {
    let text = token.trim();
    if text.is_empty() {
        return err("Missing operand");
    }
    let first = text.chars().next().unwrap();
    if first == '\'' || first == '"' {
        match parse_string(text) {
            Some(chars) if chars.len() == 1 => return Ok(chars[0] as i64),
            _ => return err(format!("Expected one character, got {token}")),
        }
    }
    let key = text.to_ascii_uppercase();
    if let Some(value) = symbols.get(&key) {
        return Ok(*value as i64);
    }
    if !text.is_ascii() {
        return err(format!("Unknown operand or undefined label: {token}"));
    }
    let body = &text[..text.len() - 1];
    let last = text.chars().last().unwrap();
    if text.len() >= 2 && (last == 'H' || last == 'h') && body.chars().all(is_hex_digit) {
        return i64::from_str_radix(body, 16).map_err(|_| AssemblyError(format!("Unknown operand or undefined label: {token}")));
    }
    if text.len() >= 3 && (text.starts_with("0x") || text.starts_with("0X")) {
        let rest = &text[2..];
        if rest.chars().all(is_hex_digit) {
            return i64::from_str_radix(rest, 16).map_err(|_| AssemblyError(format!("Unknown operand or undefined label: {token}")));
        }
    }
    if text.len() >= 2 && (last == 'B' || last == 'b') && body.chars().all(|c| c == '0' || c == '1') {
        return i64::from_str_radix(body, 2).map_err(|_| AssemblyError(format!("Unknown operand or undefined label: {token}")));
    }
    if text.len() >= 2 && matches!(last, 'O' | 'o' | 'Q' | 'q') && body.chars().all(|c| ('0'..='7').contains(&c)) {
        return i64::from_str_radix(body, 8).map_err(|_| AssemblyError(format!("Unknown operand or undefined label: {token}")));
    }
    if let Some(value) = parse_decimal(text) {
        if value < 0 && !allow_negative {
            return err(format!("Negative value not allowed: {token}"));
        }
        return Ok(value);
    }
    err(format!("Unknown operand or undefined label: {token}"))
}

fn strip_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    for (i, ch) in line.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
        } else if ch == '\'' || ch == '"' {
            quote = Some(ch);
        } else if ch == ';' {
            return &line[..i];
        }
    }
    line
}

fn split_first_word(text: &str) -> (String, String) {
    let trimmed = text.trim_start();
    match trimmed.find(char::is_whitespace) {
        Some(index) => (
            trimmed[..index].to_string(),
            trimmed[index..].trim().to_string(),
        ),
        None => (trimmed.to_string(), String::new()),
    }
}

/// Return (label or None, rest). Supports LABEL: and LABEL MNEMONIC.
fn extract_label(text: &str) -> (Option<String>, String) {
    if let Some(index) = text.find(':') {
        let candidate = text[..index].trim();
        let rest = text[index + 1..].trim();
        if is_label(candidate) && !candidate.contains(' ') {
            return (Some(candidate.to_string()), rest.to_string());
        }
    }
    let (first, rest) = split_first_word(text);
    if !rest.is_empty() && is_label(&first) {
        let upper = first.to_ascii_uppercase();
        if !is_mnemonic(&upper) && !is_directive(&upper) {
            let (second, _) = split_first_word(&rest);
            let second_upper = second.to_ascii_uppercase();
            if is_mnemonic(&second_upper) || is_directive(&second_upper) {
                return (Some(first), rest);
            }
        }
    }
    (None, text.to_string())
}

fn is_directive(name: &str) -> bool {
    matches!(name, "ORG" | "DB" | "DW" | "DS" | "EQU" | "END")
}

fn fixed_opcode(name: &str) -> Option<u8> {
    Some(match name {
        "NOP" => 0x00,
        "RLC" => 0x07,
        "RRC" => 0x0F,
        "RAL" => 0x17,
        "RAR" => 0x1F,
        "RIM" => 0x20,
        "DAA" => 0x27,
        "CMA" => 0x2F,
        "SIM" => 0x30,
        "STC" => 0x37,
        "CMC" => 0x3F,
        "HLT" => 0x76,
        "XTHL" => 0xE3,
        "PCHL" => 0xE9,
        "XCHG" => 0xEB,
        "DI" => 0xF3,
        "SPHL" => 0xF9,
        "EI" => 0xFB,
        "RET" => 0xC9,
        _ => return None,
    })
}

fn alu_base(name: &str) -> Option<u8> {
    Some(match name {
        "ADD" => 0x80,
        "ADC" => 0x88,
        "SUB" => 0x90,
        "SBB" => 0x98,
        "ANA" => 0xA0,
        "XRA" => 0xA8,
        "ORA" => 0xB0,
        "CMP" => 0xB8,
        _ => return None,
    })
}

fn immediate_alu(name: &str) -> Option<u8> {
    Some(match name {
        "ADI" => 0xC6,
        "ACI" => 0xCE,
        "SUI" => 0xD6,
        "SBI" => 0xDE,
        "ANI" => 0xE6,
        "XRI" => 0xEE,
        "ORI" => 0xF6,
        "CPI" => 0xFE,
        _ => return None,
    })
}

fn jump_opcode(name: &str) -> Option<u8> {
    Some(match name {
        "JMP" => 0xC3,
        "JNZ" => 0xC2,
        "JZ" => 0xCA,
        "JNC" => 0xD2,
        "JC" => 0xDA,
        "JPO" => 0xE2,
        "JPE" => 0xEA,
        "JP" => 0xF2,
        "JM" => 0xFA,
        _ => return None,
    })
}

fn call_opcode(name: &str) -> Option<u8> {
    Some(match name {
        "CALL" => 0xCD,
        "CNZ" => 0xC4,
        "CZ" => 0xCC,
        "CNC" => 0xD4,
        "CC" => 0xDC,
        "CPO" => 0xE4,
        "CPE" => 0xEC,
        "CP" => 0xF4,
        "CM" => 0xFC,
        _ => return None,
    })
}

fn return_opcode(name: &str) -> Option<u8> {
    Some(match name {
        "RNZ" => 0xC0,
        "RZ" => 0xC8,
        "RNC" => 0xD0,
        "RC" => 0xD8,
        "RPO" => 0xE0,
        "RPE" => 0xE8,
        "RP" => 0xF0,
        "RM" => 0xF8,
        _ => return None,
    })
}

fn address_opcode(name: &str) -> Option<u8> {
    Some(match name {
        "STA" => 0x32,
        "LDA" => 0x3A,
        "SHLD" => 0x22,
        "LHLD" => 0x2A,
        _ => return None,
    })
}

fn is_mnemonic(name: &str) -> bool {
    fixed_opcode(name).is_some()
        || alu_base(name).is_some()
        || immediate_alu(name).is_some()
        || jump_opcode(name).is_some()
        || call_opcode(name).is_some()
        || return_opcode(name).is_some()
        || address_opcode(name).is_some()
        || matches!(
            name,
            "MOV" | "MVI" | "LXI" | "STAX" | "LDAX" | "INX" | "DCX" | "DAD" | "INR" | "DCR"
                | "PUSH" | "POP" | "RST" | "IN" | "OUT"
        )
}

fn mnemonic_size(mnemonic: &str) -> usize {
    if address_opcode(mnemonic).is_some()
        || jump_opcode(mnemonic).is_some()
        || call_opcode(mnemonic).is_some()
        || matches!(mnemonic, "LXI")
    {
        return 3;
    }
    if immediate_alu(mnemonic).is_some() || matches!(mnemonic, "MVI" | "IN" | "OUT") {
        return 2;
    }
    1
}

fn directive_data_size(name: &str, operand_text: &str) -> usize {
    if name == "DB" {
        let mut total = 0;
        for item in split_operands(operand_text) {
            match parse_string(&item) {
                Some(chars) => total += chars.len(),
                None => total += 1,
            }
        }
        return total;
    }
    if name == "DW" {
        return 2 * split_operands(operand_text).len();
    }
    0
}

// === ENCODER ===
fn reg_code(token: &str, allow_m: bool) -> AResult<u8> {
    let name = token.trim().to_ascii_uppercase();
    let code = match name.as_str() {
        "B" => 0,
        "C" => 1,
        "D" => 2,
        "E" => 3,
        "H" => 4,
        "L" => 5,
        "M" => 6,
        "A" => 7,
        _ => return err(format!("Expected a register, got '{token}'")),
    };
    if !allow_m && code == 6 {
        return err(format!("Expected a register, got '{token}'"));
    }
    Ok(code)
}

fn pair_code(token: &str, push: bool) -> AResult<u8> {
    let name = token.trim().to_ascii_uppercase();
    let code = match name.as_str() {
        "BC" | "B" => 0,
        "DE" | "D" => 1,
        "HL" | "H" => 2,
        "SP" if !push => 3,
        "PSW" if push => 3,
        _ => return err(format!("Expected a register pair, got '{token}'")),
    };
    Ok(code)
}

fn check_ops(mnemonic: &str, ops: &[String], count: usize) -> AResult<()> {
    if ops.len() != count {
        return err(format!(
            "{mnemonic} expects {count} operand(s), got {}",
            ops.len()
        ));
    }
    Ok(())
}

fn imm8(token: &str, symbols: &BTreeMap<String, u16>) -> AResult<u8> {
    let value = number(token, symbols, false)?;
    if !(0..=0xFF).contains(&value) {
        return err(format!("8-bit value out of range: {token}"));
    }
    Ok(value as u8)
}

fn imm16(token: &str, symbols: &BTreeMap<String, u16>) -> AResult<u16> {
    let value = number(token, symbols, false)?;
    if !(0..=0xFFFF).contains(&value) {
        return err(format!("16-bit value out of range: {token}"));
    }
    Ok(value as u16)
}

/// Encode one 8085 instruction into machine-code bytes.
pub fn encode_instruction(
    mnemonic: &str,
    operand_text: &str,
    symbols: &BTreeMap<String, u16>,
) -> AResult<Vec<u8>> {
    let mnemonic = mnemonic.to_ascii_uppercase();
    let ops = split_operands(operand_text);
    let m = mnemonic.as_str();

    if let Some(op) = fixed_opcode(m) {
        check_ops(m, &ops, 0)?;
        return Ok(vec![op]);
    }
    if let Some(op) = return_opcode(m) {
        check_ops(m, &ops, 0)?;
        return Ok(vec![op]);
    }

    match m {
        "MOV" => {
            check_ops(m, &ops, 2)?;
            let dst = reg_code(&ops[0], true)?;
            let src = reg_code(&ops[1], true)?;
            if dst == 6 && src == 6 {
                return err("MOV M,M is not a valid 8085 instruction");
            }
            Ok(vec![0x40 | (dst << 3) | src])
        }
        "MVI" => {
            check_ops(m, &ops, 2)?;
            let reg = reg_code(&ops[0], true)?;
            Ok(vec![0x06 | (reg << 3), imm8(&ops[1], symbols)?])
        }
        "LXI" => {
            check_ops(m, &ops, 2)?;
            let pair = pair_code(&ops[0], false)?;
            let value = imm16(&ops[1], symbols)?;
            Ok(vec![0x01 | (pair << 4), value as u8, (value >> 8) as u8])
        }
        "STAX" | "LDAX" => {
            check_ops(m, &ops, 1)?;
            let name = ops[0].to_ascii_uppercase();
            let offset = match name.as_str() {
                "B" => 0u8,
                "D" => 0x10,
                _ => return err(format!("{m} accepts only B or D")),
            };
            let base = if m == "STAX" { 0x02 } else { 0x0A };
            Ok(vec![base | offset])
        }
        "INX" | "DCX" | "DAD" => {
            check_ops(m, &ops, 1)?;
            let pair = pair_code(&ops[0], false)?;
            let base = match m {
                "INX" => 0x03,
                "DCX" => 0x0B,
                _ => 0x09,
            };
            Ok(vec![base | (pair << 4)])
        }
        "INR" | "DCR" => {
            check_ops(m, &ops, 1)?;
            let reg = reg_code(&ops[0], true)?;
            let base = if m == "INR" { 0x04 } else { 0x05 };
            Ok(vec![base | (reg << 3)])
        }
        "PUSH" | "POP" => {
            check_ops(m, &ops, 1)?;
            let pair = pair_code(&ops[0], true)?;
            let base = if m == "PUSH" { 0xC5 } else { 0xC1 };
            Ok(vec![base | (pair << 4)])
        }
        "RST" => {
            check_ops(m, &ops, 1)?;
            let value = number(&ops[0], symbols, false)?;
            if !(0..=7).contains(&value) {
                return err("RST vector must be 0 to 7");
            }
            Ok(vec![0xC7 | ((value as u8) << 3)])
        }
        "IN" | "OUT" => {
            check_ops(m, &ops, 1)?;
            Ok(vec![
                if m == "IN" { 0xDB } else { 0xD3 },
                imm8(&ops[0], symbols)?,
            ])
        }
        _ => {
            if let Some(base) = alu_base(m) {
                check_ops(m, &ops, 1)?;
                return Ok(vec![base | reg_code(&ops[0], true)?]);
            }
            if let Some(op) = immediate_alu(m) {
                check_ops(m, &ops, 1)?;
                return Ok(vec![op, imm8(&ops[0], symbols)?]);
            }
            if let Some(op) = jump_opcode(m) {
                check_ops(m, &ops, 1)?;
                let value = imm16(&ops[0], symbols)?;
                return Ok(vec![op, value as u8, (value >> 8) as u8]);
            }
            if let Some(op) = call_opcode(m) {
                check_ops(m, &ops, 1)?;
                let value = imm16(&ops[0], symbols)?;
                return Ok(vec![op, value as u8, (value >> 8) as u8]);
            }
            if let Some(op) = address_opcode(m) {
                check_ops(m, &ops, 1)?;
                let value = imm16(&ops[0], symbols)?;
                return Ok(vec![op, value as u8, (value >> 8) as u8]);
            }
            err(format!("Unknown instruction: {mnemonic}"))
        }
    }
}

fn encode_data(name: &str, operand_text: &str, symbols: &BTreeMap<String, u16>) -> AResult<Vec<u8>> {
    let mut result = Vec::new();
    if name == "DB" {
        for item in split_operands(operand_text) {
            match parse_string(&item) {
                Some(chars) => result.extend(chars),
                None => {
                    let value = number(&item, symbols, true)?;
                    if !(-128..=0xFF).contains(&value) {
                        return err(format!("Byte value out of range: {item}"));
                    }
                    result.push((value & 0xFF) as u8);
                }
            }
        }
    } else if name == "DW" {
        for item in split_operands(operand_text) {
            let value = number(&item, symbols, false)?;
            if !(0..=0xFFFF).contains(&value) {
                return err(format!("Word value out of range: {item}"));
            }
            result.push((value & 0xFF) as u8);
            result.push(((value >> 8) & 0xFF) as u8);
        }
    }
    Ok(result)
}

enum ItemKind {
    Instr { mnemonic: String, operands: String },
    Data { name: String, operands: String },
    Ds,
}

struct Item {
    kind: ItemKind,
    addr: u16,
    size: usize,
    text: String,
    line: usize,
}

/// Assemble 8085 source text. Returns code, listing and diagnostics.
pub fn assemble(source: &str, default_origin: u16) -> AssemblyResult {
    let mut errors: Vec<String> = Vec::new();
    let mut symbols: BTreeMap<String, u16> = BTreeMap::new();
    let mut items: Vec<Item> = Vec::new();
    let mut pc: u32 = default_origin as u32;
    let mut start: Option<u16> = None;
    let mut origin_seen = false;

    fn define_label(
        symbols: &mut BTreeMap<String, u16>,
        errors: &mut Vec<String>,
        label: &str,
        value: i64,
        line_no: usize,
    ) {
        let key = label.to_ascii_uppercase();
        if symbols.contains_key(&key) {
            errors.push(format!("Line {line_no}: duplicate label '{label}'"));
        } else {
            symbols.insert(key, (value & 0xFFFF) as u16);
        }
    }

    for (index, raw) in source.lines().enumerate() {
        let line_no = index + 1;
        let text = strip_comment(raw).trim().to_string();
        if text.is_empty() {
            continue;
        }
        let line_result: AResult<()> = (|| {
            let (label, rest) = extract_label(&text);
            if rest.is_empty() {
                if let Some(label) = &label {
                    define_label(&mut symbols, &mut errors, label, pc as i64, line_no);
                }
                return Ok(());
            }
            let (first, operand_text) = split_first_word(&rest);
            let mnemonic = first.to_ascii_uppercase();

            if mnemonic == "EQU" {
                let Some(label) = &label else {
                    return err("EQU needs a label before it");
                };
                let value = number(&operand_text, &symbols, false)?;
                define_label(&mut symbols, &mut errors, label, value, line_no);
                return Ok(());
            }
            if mnemonic == "ORG" {
                let value = number(&operand_text, &symbols, false)?;
                if !(0..=0xFFFF).contains(&value) {
                    return err("ORG address out of range");
                }
                pc = value as u32;
                if !origin_seen {
                    start = Some(value as u16);
                    origin_seen = true;
                }
                if let Some(label) = &label {
                    define_label(&mut symbols, &mut errors, label, pc as i64, line_no);
                }
                return Ok(());
            }
            if let Some(label) = &label {
                define_label(&mut symbols, &mut errors, label, pc as i64, line_no);
            }
            if mnemonic == "END" {
                return Ok(());
            }
            if mnemonic == "DS" {
                let count = number(&operand_text, &symbols, false)?;
                if count < 0 {
                    return err("DS count cannot be negative");
                }
                if pc + count as u32 > 0x10000 {
                    return err("Program crosses the 64 KB address space");
                }
                items.push(Item {
                    kind: ItemKind::Ds,
                    addr: pc as u16,
                    size: count as usize,
                    text: text.clone(),
                    line: line_no,
                });
                pc += count as u32;
                return Ok(());
            }
            if mnemonic == "DB" || mnemonic == "DW" {
                let size = directive_data_size(&mnemonic, &operand_text);
                if pc + size as u32 > 0x10000 {
                    return err("Data crosses the 64 KB address space");
                }
                items.push(Item {
                    kind: ItemKind::Data {
                        name: mnemonic.clone(),
                        operands: operand_text.clone(),
                    },
                    addr: pc as u16,
                    size,
                    text: text.clone(),
                    line: line_no,
                });
                pc += size as u32;
                return Ok(());
            }
            if !is_mnemonic(&mnemonic) {
                return err(format!("Unknown instruction or directive '{first}'"));
            }
            let size = mnemonic_size(&mnemonic);
            if pc + size as u32 > 0x10000 {
                return err("Instruction crosses the 64 KB address space");
            }
            items.push(Item {
                kind: ItemKind::Instr {
                    mnemonic,
                    operands: operand_text,
                },
                addr: pc as u16,
                size,
                text: text.clone(),
                line: line_no,
            });
            pc += size as u32;
            Ok(())
        })();

        if let Err(AssemblyError(message)) = line_result {
            errors.push(format!("Line {line_no}: {message}"));
        }
        // END stops assembly completely.
        let (_label, rest) = extract_label(&text);
        let (first_word, _) = split_first_word(&rest);
        if first_word.eq_ignore_ascii_case("END") {
            break;
        }
    }

    let start = start.unwrap_or(default_origin);
    if !errors.is_empty() {
        return AssemblyResult {
            code: BTreeMap::new(),
            listing: Vec::new(),
            errors,
            start,
            end: start,
            symbols,
        };
    }

    let mut code: BTreeMap<u16, u8> = BTreeMap::new();
    let mut listing: Vec<ListingRow> = Vec::new();
    for item in &items {
        let addr = item.addr;
        let data: AResult<Vec<u8>> = match &item.kind {
            ItemKind::Instr { mnemonic, operands } => {
                encode_instruction(mnemonic, operands, &symbols)
            }
            ItemKind::Data { name, operands } => encode_data(name, operands, &symbols),
            ItemKind::Ds => Ok(vec![0u8; item.size]),
        };
        let data = match data {
            Ok(data) => data,
            Err(AssemblyError(message)) => {
                errors.push(message);
                return AssemblyResult {
                    code: BTreeMap::new(),
                    listing: Vec::new(),
                    errors,
                    start,
                    end: start,
                    symbols,
                };
            }
        };
        if data.len() != item.size {
            errors.push("Internal size mismatch".to_string());
            return AssemblyResult {
                code: BTreeMap::new(),
                listing: Vec::new(),
                errors,
                start,
                end: start,
                symbols,
            };
        }
        if addr as u32 + data.len() as u32 > 0x10000 {
            errors.push("Code crosses the 64 KB address space".to_string());
            return AssemblyResult {
                code: BTreeMap::new(),
                listing: Vec::new(),
                errors,
                start,
                end: start,
                symbols,
            };
        }
        for (offset, byte) in data.iter().enumerate() {
            code.insert(addr.wrapping_add(offset as u16), *byte);
        }
        listing.push(ListingRow {
            line: item.line,
            address: addr,
            bytes: data,
            text: item.text.clone(),
        });
    }
    let end = code.keys().next_back().copied().unwrap_or(start);
    AssemblyResult {
        code,
        listing,
        errors,
        start,
        end,
        symbols,
    }
}
