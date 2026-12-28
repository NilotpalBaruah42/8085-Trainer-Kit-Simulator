//! Assembler tests, including running assembled programs on the emulator.

mod common;

use common::make_cpu;
use trainer8085_lib::assembler::{assemble, split_operands};

#[test]
fn assemble_addition_program_and_run_it() {
    let source = r#"
    ; add 49H + 56H -> 2052H
            ORG 2000H
    START:  LXI H, 2050H
            MOV A, M
            INX H
            ADD M
            INX H
            MOV M, A
            HLT
            ORG 2050H
    DATA:   DB 49H, 56H
    "#;
    let result = assemble(source, 0x2000);
    assert!(result.ok(), "{:?}", result.errors);
    assert_eq!(result.start, 0x2000);
    assert_eq!(result.end, 0x2051);
    assert_eq!(result.symbols.get("START"), Some(&0x2000));
    assert_eq!(result.symbols.get("DATA"), Some(&0x2050));
    let bytes: Vec<u8> = (0x2000..=0x2008)
        .map(|a| *result.code.get(&a).unwrap())
        .collect();
    assert_eq!(bytes, vec![0x21, 0x50, 0x20, 0x7E, 0x23, 0x86, 0x23, 0x77, 0x76]);
    // The code is not contiguous (ORG 2050H follows), so load by address.
    let mut cpu = make_cpu(&[], 0);
    for (address, byte) in &result.code {
        cpu.mem.write(*address, *byte);
    }
    cpu.regs.pc = result.start;
    let run = cpu.run(1_000_000, 2.0);
    assert_eq!(run.reason, "halted");
    assert_eq!(cpu.regs.a, 0x9F);
    assert_eq!(cpu.mem.read(0x2052), 0x9F);
    assert_eq!(result.listing.len(), 8); // seven instructions plus the DB line
}

#[test]
fn labels_with_and_without_colon_and_forward_reference() {
    let source = r#"
            LXI H, 0000H
            MVI B, 03H
    LOOP    INX H
            DCR B
            JNZ LOOP
            JMP DONE
            MVI A, FFH
    DONE:   MOV A, H
            HLT
    "#;
    let result = assemble(source, 0x2000);
    assert!(result.ok(), "{:?}", result.errors);
    assert_eq!(result.symbols.get("LOOP"), Some(&0x2005));
    assert_eq!(result.symbols.get("DONE"), Some(&0x200F));
    let mut code: Vec<u8> = result.code.values().copied().collect();
    code.truncate(code.len());
    let mut cpu = make_cpu(&[], result.start);
    for (address, byte) in &result.code {
        cpu.mem.write(*address, *byte);
    }
    cpu.regs.pc = result.start;
    cpu.run(1_000_000, 2.0);
    assert_eq!(cpu.regs.hl(), 0x0003);
    assert_eq!(cpu.regs.a, 0x00);
    assert_eq!(cpu.regs.pc, 0x2011);
}

#[test]
fn directives_equ_org_db_dw_ds_strings() {
    let source = r#"
    COUNT   EQU 3
            ORG 1000H
            DB 1, 0FFH, 'A, B', "xy", -1
            DW 1234H, TABLE
    TABLE:  DS COUNT
            DB 2BH, 1010B, 17Q, 0x0A
    "#;
    let result = assemble(source, 0x2000);
    assert!(result.ok(), "{:?}", result.errors);
    assert_eq!(result.start, 0x1000);
    let table = 0x1000 + 9 + 4;
    assert_eq!(result.symbols.get("TABLE"), Some(&table));
    let data = &result.code;
    let expected_prefix = [0x01, 0xFF, 0x41, 0x2C, 0x20, 0x42, 0x78, 0x79, 0xFF];
    let actual_prefix: Vec<u8> = (0..expected_prefix.len())
        .map(|i| *data.get(&(0x1000 + i as u16)).unwrap())
        .collect();
    assert_eq!(actual_prefix, expected_prefix);
    assert_eq!(data.get(&0x1009), Some(&0x34));
    assert_eq!(data.get(&0x100A), Some(&0x12));
    assert_eq!(data.get(&0x100B), Some(&(table as u8)));
    assert_eq!(data.get(&0x100C), Some(&((table >> 8) as u8)));
    let ds: Vec<u8> = (0..3)
        .map(|i| *data.get(&(table + i as u16)).unwrap())
        .collect();
    assert_eq!(ds, vec![0, 0, 0]);
    let tail: Vec<u8> = (0..4)
        .map(|i| *data.get(&(table + 3 + i as u16)).unwrap())
        .collect();
    assert_eq!(tail, vec![0x2B, 0x0A, 0x0F, 0x0A]);
}

#[test]
fn full_instruction_encodings() {
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("NOP", vec![0x00]),
        ("RLC", vec![0x07]),
        ("DAA", vec![0x27]),
        ("CMA", vec![0x2F]),
        ("SIM", vec![0x30]),
        ("STC", vec![0x37]),
        ("CMC", vec![0x3F]),
        ("HLT", vec![0x76]),
        ("XCHG", vec![0xEB]),
        ("XTHL", vec![0xE3]),
        ("SPHL", vec![0xF9]),
        ("PCHL", vec![0xE9]),
        ("EI", vec![0xFB]),
        ("DI", vec![0xF3]),
        ("RET", vec![0xC9]),
        ("RNZ", vec![0xC0]),
        ("RZ", vec![0xC8]),
        ("RNC", vec![0xD0]),
        ("RC", vec![0xD8]),
        ("RPO", vec![0xE0]),
        ("RPE", vec![0xE8]),
        ("RP", vec![0xF0]),
        ("RM", vec![0xF8]),
        ("RIM", vec![0x20]),
        ("MOV A, B", vec![0x78]),
        ("MOV M, A", vec![0x77]),
        ("MOV C, M", vec![0x4E]),
        ("MVI A, 49H", vec![0x3E, 0x49]),
        ("MVI M, 12H", vec![0x36, 0x12]),
        ("LXI H, 2050H", vec![0x21, 0x50, 0x20]),
        ("LXI SP, FFFFH", vec![0x31, 0xFF, 0xFF]),
        ("STAX B", vec![0x02]),
        ("STAX D", vec![0x12]),
        ("LDAX B", vec![0x0A]),
        ("LDAX D", vec![0x1A]),
        ("LDA 2050H", vec![0x3A, 0x50, 0x20]),
        ("STA 2052H", vec![0x32, 0x52, 0x20]),
        ("LHLD 2050H", vec![0x2A, 0x50, 0x20]),
        ("SHLD 2070H", vec![0x22, 0x70, 0x20]),
        ("INX H", vec![0x23]),
        ("DCX SP", vec![0x3B]),
        ("DAD D", vec![0x19]),
        ("INR M", vec![0x34]),
        ("DCR C", vec![0x0D]),
        ("ADD B", vec![0x80]),
        ("ADC M", vec![0x8E]),
        ("SUB A", vec![0x97]),
        ("SBB E", vec![0x9B]),
        ("ANA M", vec![0xA6]),
        ("XRA D", vec![0xAA]),
        ("ORA H", vec![0xB4]),
        ("CMP M", vec![0xBE]),
        ("ADI 10H", vec![0xC6, 0x10]),
        ("ACI 01H", vec![0xCE, 0x01]),
        ("SUI 20H", vec![0xD6, 0x20]),
        ("SBI 30H", vec![0xDE, 0x30]),
        ("ANI 0FH", vec![0xE6, 0x0F]),
        ("XRI FFH", vec![0xEE, 0xFF]),
        ("ORI 80H", vec![0xF6, 0x80]),
        ("CPI 7FH", vec![0xFE, 0x7F]),
        ("JMP 2000H", vec![0xC3, 0x00, 0x20]),
        ("JNZ 2000H", vec![0xC2, 0x00, 0x20]),
        ("JZ 2000H", vec![0xCA, 0x00, 0x20]),
        ("JNC 2000H", vec![0xD2, 0x00, 0x20]),
        ("JC 2000H", vec![0xDA, 0x00, 0x20]),
        ("JPO 2000H", vec![0xE2, 0x00, 0x20]),
        ("JPE 2000H", vec![0xEA, 0x00, 0x20]),
        ("JP 2000H", vec![0xF2, 0x00, 0x20]),
        ("JM 2000H", vec![0xFA, 0x00, 0x20]),
        ("CALL 2000H", vec![0xCD, 0x00, 0x20]),
        ("CNZ 2000H", vec![0xC4, 0x00, 0x20]),
        ("CZ 2000H", vec![0xCC, 0x00, 0x20]),
        ("CNC 2000H", vec![0xD4, 0x00, 0x20]),
        ("CC 2000H", vec![0xDC, 0x00, 0x20]),
        ("CPO 2000H", vec![0xE4, 0x00, 0x20]),
        ("CPE 2000H", vec![0xEC, 0x00, 0x20]),
        ("CP 2000H", vec![0xF4, 0x00, 0x20]),
        ("CM 2000H", vec![0xFC, 0x00, 0x20]),
        ("PUSH B", vec![0xC5]),
        ("PUSH D", vec![0xD5]),
        ("PUSH H", vec![0xE5]),
        ("PUSH PSW", vec![0xF5]),
        ("POP B", vec![0xC1]),
        ("POP D", vec![0xD1]),
        ("POP H", vec![0xE1]),
        ("POP PSW", vec![0xF1]),
        ("RST 0", vec![0xC7]),
        ("RST 5", vec![0xEF]),
        ("RST 7", vec![0xFF]),
        ("IN 10H", vec![0xDB, 0x10]),
        ("OUT 20H", vec![0xD3, 0x20]),
    ];
    for (source, expected) in cases {
        let result = assemble(source, 0x2000);
        assert!(result.ok(), "{source}: {:?}", result.errors);
        let actual: Vec<u8> = (0..expected.len())
            .map(|i| *result.code.get(&(0x2000 + i as u16)).unwrap())
            .collect();
        assert_eq!(actual, expected, "{source}");
    }
    // EXREG aliases accepted by the assembler
    assert!(assemble("PUSH B", 0x2000).ok());
    assert!(assemble("PUSH BC", 0x2000).ok());
    assert!(assemble("LXI B, 1234H", 0x2000).ok());
    assert!(assemble("DAD H", 0x2000).ok());
}

#[test]
fn number_formats_and_character_literals() {
    let result = assemble(
        "MVI A, 'Z'\nMVI B, 0FFH\nMVI C, 0x1A\nMVI D, 1010B\nMVI E, 17Q\nMVI H, 10\nHLT",
        0x2000,
    );
    assert!(result.ok(), "{:?}", result.errors);
    let bytes: Vec<u8> = result.code.values().copied().collect();
    assert_eq!(
        bytes,
        vec![
            0x3E, b'Z' as u8, 0x06, 0xFF, 0x0E, 0x1A, 0x16, 0x0A, 0x1E, 15, 0x26, 10, 0x76
        ]
    );
}

#[test]
fn assembler_errors() {
    let cases = [
        ("FOO A, B", "Unknown instruction"),
        ("MVI A, 123H", "out of range"),
        ("MVI Z, 01H", "Expected a register"),
        ("MOV M, M", "not a valid"),
        ("LXI Q, 1234H", "register pair"),
        ("JMP 10000H", "out of range"),
        ("RST 8", "0 to 7"),
        ("NOP 1", "expects 0 operand"),
        ("L1: NOP\nL1: NOP", "duplicate label"),
        ("JMP NOWHERE", "undefined label"),
        ("DB 'unterminated", "character"),
        ("MVI A", "expects 2 operand"),
        ("LDAX C", "only B or D"),
        ("ORG 10000H", "out of range"),
    ];
    for (source, fragment) in cases {
        let result = assemble(source, 0x2000);
        assert!(!result.ok(), "{source}");
        assert!(
            result.errors.iter().any(|e| e.contains(fragment)),
            "{source}: {:?}",
            result.errors
        );
    }
}

#[test]
fn split_operands_handles_quotes_and_commas() {
    assert_eq!(split_operands("A, 'x, y', B"), vec!["A", "'x, y'", "B"]);
    assert!(split_operands("").is_empty());
    assert_eq!(split_operands("2050H"), vec!["2050H"]);
}
