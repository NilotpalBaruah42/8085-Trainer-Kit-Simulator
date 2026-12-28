//! Emulator tests against documented Intel 8085 behaviour.

mod common;

use common::{make_cpu, run_code, step};
use trainer8085_lib::cpu::decoder::{
    disassemble_one, opcode_count, undocumented_opcodes, OPCODES,
};
use trainer8085_lib::cpu::flags::Flags;
use trainer8085_lib::cpu::memory::Memory;
use trainer8085_lib::cpu::registers::Registers;
use trainer8085_lib::cpu::CPU;

// ---------------------------------------------------------------------------
// Registers, flags, memory
// ---------------------------------------------------------------------------
#[test]
fn reset_register_state() {
    let mut cpu = CPU::default();
    cpu.regs.pc = 0x1234;
    cpu.reset();
    let r = &cpu.regs;
    assert_eq!([r.a, r.b, r.c, r.d, r.e, r.h, r.l], [0; 7]);
    assert_eq!(r.pc, 0);
    assert_eq!(r.sp, 0xFFFF);
    assert_eq!(r.flags.to_byte(), 0x02);
    assert!(!cpu.halted);
}

#[test]
fn register_pairs_and_psw() {
    let mut regs = Registers::default();
    regs.set_bc(0x1234);
    regs.set_de(0xABCD);
    regs.set_hl(0x2050);
    assert_eq!((regs.b, regs.c), (0x12, 0x34));
    assert_eq!((regs.d, regs.e), (0xAB, 0xCD));
    assert_eq!((regs.h, regs.l), (0x20, 0x50));
    regs.flags.load(0xC5); // S=1, Z=1, AC=0, P=1, CY=1; fixed bits enforced
    regs.a = 0x9A;
    assert_eq!(regs.get_push_pair(3), 0x9AC7);
    regs.set_push_pair(3, 0x123F);
    assert_eq!(regs.a, 0x12);
    assert_eq!(regs.flags.to_byte(), 0x17); // D5, D3 forced low, D1 forced high
}

#[test]
fn flag_helpers_parity_and_fixed_bits() {
    let mut flags = Flags::default();
    flags.set_szp(0x00);
    assert!(flags.zero() && flags.parity() && !flags.sign());
    flags.set_szp(0x80);
    assert!(flags.sign() && !flags.zero() && !flags.parity());
    flags.set_szp(0x03); // two ones: parity even
    assert!(flags.parity());
    flags.load(0xFF);
    assert_eq!(flags.to_byte(), 0xD7);
}

#[test]
fn memory_read_write_wrap_and_little_endian() {
    let mut mem = Memory::new();
    mem.write(0xFFFF, 0xAA);
    mem.write(0x0000, 0xBB);
    assert_eq!(mem.read(0xFFFF), 0xAA);
    assert_eq!(mem.read(0), 0xBB);
    mem.write16(0xFFFF, 0x1234);
    assert_eq!(mem.read(0xFFFF), 0x34);
    assert_eq!(mem.read(0x0000), 0x12);
    assert_eq!(mem.read16(0xFFFF), 0x1234);
    mem.load(0xFFFE, &[1, 2, 3, 4]);
    assert_eq!(mem.read(0xFFFE), 1);
    assert_eq!(mem.read(0x0000), 3);
    mem.fill(0x10, 0x12, 0x5A);
    assert_eq!(mem.dump(0x10, 4), vec![0x5A, 0x5A, 0x5A, 0x00]);
    mem.clear();
    assert_eq!(mem.dump(0, 4), vec![0, 0, 0, 0]);
}

// ---------------------------------------------------------------------------
// Data transfer
// ---------------------------------------------------------------------------
#[test]
fn mvi_mov_and_memory_operands() {
    // MVI A,12H; MVI B,34H; MOV C,A; MOV D,B; MOV A,C; MOV M,A; MOV E,M; HLT
    let (cpu, result) = run_code(
        &[0x3E, 0x12, 0x06, 0x34, 0x4F, 0x50, 0x79, 0x77, 0x5E, 0x76],
        0,
    );
    assert_eq!(result.reason, "halted");
    assert_eq!(cpu.regs.a, 0x12);
    assert_eq!(cpu.regs.b, 0x34);
    assert_eq!(cpu.regs.c, 0x12);
    assert_eq!(cpu.regs.d, 0x34);
    assert_eq!(cpu.regs.e, 0x12);
    assert_eq!(cpu.mem.read(cpu.regs.hl()), 0x12);
}

#[test]
fn lxi_dad_inx_dcx_and_16bit_load_store() {
    // LXI H,2000H; LXI D,0102H; DAD D; SHLD 3000H; LHLD 3000H; INX H; DCX D; HLT
    let (cpu, _) = run_code(
        &[
            0x21, 0x00, 0x20, 0x11, 0x02, 0x01, 0x19, 0x22, 0x00, 0x30, 0x2A, 0x00, 0x30, 0x23,
            0x1B, 0x76,
        ],
        0,
    );
    assert_eq!(cpu.regs.hl(), 0x2103);
    assert_eq!(cpu.regs.de(), 0x0101);
    assert_eq!(cpu.mem.read16(0x3000), 0x2102); // SHLD happened before INX H
}

#[test]
fn lda_sta_ldax_stax_xchg() {
    let program = [
        0x3A, 0x00, 0x20, // LDA 2000H -> 7FH
        0x32, 0x10, 0x20, // STA 2010H
        0x01, 0x00, 0x20, // LXI B,2000H
        0x0A, // LDAX B -> 7FH
        0x3C, // INR A -> 80H
        0x02, // STAX B -> [2000]=80H
        0x11, 0x34, 0x12, // LXI D,1234H
        0x21, 0x00, 0x00, // LXI H,0000H
        0xEB, // XCHG -> HL=1234H, DE=0000H
        0x76,
    ];
    let mut cpu = make_cpu(&program, 0);
    cpu.mem.write(0x2000, 0x7F);
    cpu.run(1_000_000, 2.0);
    assert_eq!(cpu.mem.read(0x2010), 0x7F);
    assert_eq!(cpu.mem.read(0x2000), 0x80);
    assert_eq!(cpu.regs.hl(), 0x1234);
    assert_eq!(cpu.regs.de(), 0x0000);
}

#[test]
fn xthl_sphl_pchl() {
    // LXI SP,2100H; LXI H,1234H; PUSH H; LXI H,ABCDH; XTHL; SPHL; PCHL
    let mut cpu = make_cpu(
        &[
            0x31, 0x00, 0x21, 0x21, 0x34, 0x12, 0xE5, 0x21, 0xCD, 0xAB, 0xE3, 0xF9, 0xE9,
        ],
        0,
    );
    cpu.mem.write(0x1234, 0x76); // HLT at the PCHL target
    let result = cpu.run(20, 2.0);
    assert_eq!(result.reason, "halted");
    // XTHL swaps HL=ABCD with the stack top (1234), so HL=1234 and [SP]=ABCD.
    assert_eq!(cpu.mem.read16(0x20FE), 0xABCD); // old stack top after XTHL
    // SPHL makes SP=HL=1234, then PCHL jumps to HL=1234 and executes HLT.
    assert_eq!(cpu.regs.sp, 0x1234);
    assert_eq!(cpu.regs.pc, 0x1235);
}

#[test]
fn push_pop_psw_and_bc() {
    // LXI SP,2200H; LXI B,1234H; PUSH B; POP D; MVI A,5AH; STC; PUSH PSW; MVI A,00H; POP PSW
    let (cpu, _) = run_code(
        &[
            0x31, 0x00, 0x22, 0x01, 0x34, 0x12, 0xC5, 0xD1, 0x3E, 0x5A, 0x37, 0xF5, 0x3E, 0x00,
            0xF1, 0x76,
        ],
        0,
    );
    assert_eq!(cpu.regs.de(), 0x1234);
    assert_eq!(cpu.regs.a, 0x5A);
    assert!(cpu.regs.flags.cy());
    assert_eq!(cpu.regs.sp, 0x2200);
    // The last push was PSW: F=03H at SP, A=5AH at SP+1
    assert_eq!(cpu.mem.read(0x21FE), 0x03);
    assert_eq!(cpu.mem.read(0x21FF), 0x5A);
}

// ---------------------------------------------------------------------------
// Arithmetic and flags
// ---------------------------------------------------------------------------
#[test]
fn add_and_flags() {
    // MVI A,7FH; ADI 01H -> 80H, S=1, AC=1, P=0, CY=0
    let (cpu, _) = run_code(&[0x3E, 0x7F, 0xC6, 0x01, 0x76], 0);
    assert_eq!(cpu.regs.a, 0x80);
    let f = cpu.regs.flags;
    assert!(f.sign() && !f.zero() && f.ac() && !f.parity() && !f.cy());
}

#[test]
fn add_carry_zero_parity() {
    // MVI A,FFH; ADI 01H -> 00H with CY=1, Z=1, AC=1, P=1
    let (cpu, _) = run_code(&[0x3E, 0xFF, 0xC6, 0x01, 0x76], 0);
    assert_eq!(cpu.regs.a, 0x00);
    let f = cpu.regs.flags;
    assert!(f.zero() && f.cy() && f.ac() && f.parity() && !f.sign());
}

#[test]
fn adc_uses_carry_in() {
    // MVI A,0FH; STC; ACI 00H -> 10H, AC=1, CY=0
    let (cpu, _) = run_code(&[0x3E, 0x0F, 0x37, 0xCE, 0x00, 0x76], 0);
    assert_eq!(cpu.regs.a, 0x10);
    assert!(cpu.regs.flags.ac() && !cpu.regs.flags.cy());
}

#[test]
fn subtract_borrow_flags() {
    // MVI A,10H; SUI 20H -> F0H, CY=1, AC=0, S=1, P=1
    let (cpu, _) = run_code(&[0x3E, 0x10, 0xD6, 0x20, 0x76], 0);
    assert_eq!(cpu.regs.a, 0xF0);
    let f = cpu.regs.flags;
    assert!(f.cy() && f.sign() && f.parity() && !f.zero() && !f.ac());
}

#[test]
fn subtract_without_borrow_and_aux_carry() {
    // MVI A,15H; SUI 05H -> 10H, AC=0, CY=0
    let (cpu, _) = run_code(&[0x3E, 0x15, 0xD6, 0x05, 0x76], 0);
    assert_eq!(cpu.regs.a, 0x10);
    assert!(!cpu.regs.flags.ac() && !cpu.regs.flags.cy());
    // MVI A,10H; SUI 01H -> 0FH, AC=1 (borrow from bit 4), CY=0
    let (cpu, _) = run_code(&[0x3E, 0x10, 0xD6, 0x01, 0x76], 0);
    assert_eq!(cpu.regs.a, 0x0F);
    assert!(cpu.regs.flags.ac() && !cpu.regs.flags.cy());
}

#[test]
fn sbb_and_cmp_do_not_change_accumulator() {
    // MVI A,00H; STC; SUI 00H -> FFH, CY=1; MVI A,05H; SBB B(=02H) with CY=1 -> 02H
    let (cpu, _) = run_code(
        &[0x3E, 0x00, 0x37, 0xDE, 0x00, 0x06, 0x02, 0x3E, 0x05, 0x98, 0x76],
        0,
    );
    assert_eq!(cpu.regs.a, 0x02);
    assert!(!cpu.regs.flags.cy());
    // CMP equal: MVI A,42H; MVI B,42H; CMP B -> A unchanged, Z=1, CY=0
    let (cpu, _) = run_code(&[0x3E, 0x42, 0x06, 0x42, 0xB8, 0x76], 0);
    assert_eq!(cpu.regs.a, 0x42);
    assert!(cpu.regs.flags.zero() && !cpu.regs.flags.cy());
}

#[test]
fn inr_dcr_preserve_carry() {
    // MVI A,FFH; STC; INR A -> 00H, Z=1, CY remains 1, AC=1
    let (cpu, _) = run_code(&[0x3E, 0xFF, 0x37, 0x3C, 0x76], 0);
    assert_eq!(cpu.regs.a, 0x00);
    let f = cpu.regs.flags;
    assert!(f.zero() && f.cy() && f.ac());
    // MVI B,00H; STC; DCR B -> FFH, S=1, CY stays 1, AC=1
    let (cpu, _) = run_code(&[0x06, 0x00, 0x37, 0x05, 0x76], 0);
    assert_eq!(cpu.regs.b, 0xFF);
    assert!(cpu.regs.flags.cy() && cpu.regs.flags.sign() && cpu.regs.flags.ac());
}

#[test]
fn inr_dcr_memory_operands() {
    let mut cpu = make_cpu(&[0x34, 0x35, 0x76], 0); // INR M; DCR M
    cpu.regs.set_hl(0x4000);
    cpu.mem.write(0x4000, 0xFF);
    cpu.run(1_000_000, 2.0);
    assert_eq!(cpu.mem.read(0x4000), 0xFF); // wrapped through 00 to FF
}

#[test]
fn daa_after_addition() {
    let cases = [
        (0x15, 0x27, 0x42, 0),
        (0x99, 0x01, 0x00, 1),
        (0x45, 0x38, 0x83, 0),
        (0x79, 0x35, 0x14, 1),
        (0x24, 0x00, 0x24, 0),
    ];
    for (start, value, expected, cy_out) in cases {
        let mut cpu = make_cpu(&[0x3E, start, 0xC6, value, 0x27, 0x76], 0);
        cpu.run(1_000_000, 2.0);
        assert_eq!(cpu.regs.a, expected);
        assert_eq!(cpu.regs.flags.cy(), cy_out != 0);
    }
}

#[test]
fn dad_carry_and_16bit_wrap() {
    // LXI H,FFFFH; LXI B,0001H; DAD B -> HL=0000, CY=1; INX H -> 0001; DCX H -> 0000
    let (cpu, _) = run_code(&[0x21, 0xFF, 0xFF, 0x01, 0x01, 0x00, 0x09, 0x23, 0x2B, 0x76], 0);
    assert_eq!(cpu.regs.hl(), 0x0000);
    assert!(cpu.regs.flags.cy());
    // DAD does not touch the Z flag (set by XRA A)
    let (cpu, _) = run_code(&[0xAF, 0x21, 0x00, 0x00, 0x09, 0x76], 0);
    assert!(!cpu.regs.flags.cy());
    assert!(cpu.regs.flags.zero());
}

// ---------------------------------------------------------------------------
// Logical, rotate and special instructions
// ---------------------------------------------------------------------------
#[test]
fn logical_register_operations() {
    // MVI A,F0H; MVI B,3CH; ANA B -> 30H, AC=1, CY=0
    let (cpu, _) = run_code(&[0x3E, 0xF0, 0x06, 0x3C, 0xA0, 0x76], 0);
    assert_eq!(cpu.regs.a, 0x30);
    assert!(cpu.regs.flags.ac() && !cpu.regs.flags.cy());
    // XRA B from 30H -> 0CH, AC=0, CY=0
    let (cpu, _) = run_code(&[0x3E, 0xF0, 0x06, 0x3C, 0xA0, 0xA8, 0x76], 0);
    assert_eq!(cpu.regs.a, 0x0C);
    assert!(!cpu.regs.flags.ac() && !cpu.regs.flags.cy());
    // ORA / ORI / ANI / XRI
    let (cpu, _) = run_code(&[0x3E, 0x80, 0xF6, 0x01, 0xE6, 0x0F, 0xEE, 0x03, 0x76], 0);
    assert_eq!(cpu.regs.a, 0x02);
    assert!(!cpu.regs.flags.ac());
}

#[test]
fn cma_stc_cmc_rotates() {
    let (cpu, _) = run_code(&[0x3E, 0x81, 0x2F, 0x76], 0); // CMA
    assert_eq!(cpu.regs.a, 0x7E);
    let (cpu, _) = run_code(&[0x37, 0x3F, 0x3F, 0x76], 0); // STC; CMC; CMC
    assert!(cpu.regs.flags.cy());
    let (cpu, _) = run_code(&[0x3E, 0x81, 0x07, 0x76], 0); // RLC: A=03H, CY=1
    assert_eq!(cpu.regs.a, 0x03);
    assert!(cpu.regs.flags.cy());
    let (cpu, _) = run_code(&[0x3E, 0x81, 0x0F, 0x76], 0); // RRC: A=C0H, CY=1
    assert_eq!(cpu.regs.a, 0xC0);
    assert!(cpu.regs.flags.cy());
    let (cpu, _) = run_code(&[0x3E, 0x80, 0x37, 0x17, 0x76], 0); // RAL: old A=80, CY=1 -> A=01, CY=1
    assert_eq!(cpu.regs.a, 0x01);
    assert!(cpu.regs.flags.cy());
    let (cpu, _) = run_code(&[0x3E, 0x01, 0x37, 0x1F, 0x76], 0); // RAR: old A=01, CY=1 -> A=80, CY=1
    assert_eq!(cpu.regs.a, 0x80);
    assert!(cpu.regs.flags.cy());
}

// ---------------------------------------------------------------------------
// Branching, calls, stack
// ---------------------------------------------------------------------------
#[test]
fn jmp_and_conditional_jumps() {
    // MVI A,00H; JZ 0009H (skips MVI A,FFH); MVI A,11H; JNZ 0010H (skips MVI A,22H); HLT
    let code = [
        0x3E, 0x00, 0xCA, 0x09, 0x00, 0x3E, 0xFF, 0x00, 0x00, 0x3E, 0x11, 0xC2, 0x10, 0x00, 0x3E,
        0x22, 0x76,
    ];
    let (cpu, _) = run_code(&code, 0);
    assert_eq!(cpu.regs.a, 0x11);
    assert_eq!(cpu.regs.pc, 0x0011);
}

#[test]
fn conditional_jump_conditions() {
    let cases: [(&str, u8, bool); 8] = [
        ("Z", 0xCA, true),
        ("Z", 0xC2, false),
        ("CY", 0xDA, true),
        ("CY", 0xD2, false),
        ("P", 0xEA, true),
        ("P", 0xE2, false),
        ("S", 0xFA, true),
        ("S", 0xF2, false),
    ];
    for (flag_setup, opcode, taken) in cases {
        let setup: Vec<u8> = match flag_setup {
            "Z" => vec![0xAF],             // XRA A -> Z=1
            "CY" => vec![0x37],            // STC -> CY=1
            "P" => vec![0x3E, 0x03, 0xB7], // ORA A -> P=1
            _ => vec![0x3E, 0x80, 0xB7],   // ORA A -> S=1
        };
        let target = (setup.len() + 5) as u8; // skip the 2-byte MVI B and jump to HLT
        let mut code = setup;
        code.extend_from_slice(&[opcode, target, 0x00, 0x06, 0x01, 0x76]);
        let (cpu, _) = run_code(&code, 0);
        assert_eq!(cpu.regs.b == 0x00, taken, "opcode {opcode:02X}");
    }
}

#[test]
fn call_ret_nested_and_conditional_call() {
    // CALL SUB; HLT; SUB: MVI A,55H; RET
    let (cpu, result) = run_code(&[0xCD, 0x06, 0x00, 0x76, 0x00, 0x00, 0x3E, 0x55, 0xC9], 0);
    assert_eq!(result.reason, "halted");
    assert_eq!(cpu.regs.a, 0x55);
    assert_eq!(cpu.regs.sp, 0xFFFF);
    // Z=1 (XRA A) -> CZ taken; SUB at 0009H sets A=77H and returns to HLT at 0005H.
    let (cpu, _) = run_code(
        &[0xAF, 0xCC, 0x09, 0x00, 0x76, 0x00, 0x00, 0x00, 0x00, 0x3E, 0x77, 0xC9],
        0,
    );
    assert_eq!(cpu.regs.a, 0x77);
    // Z=0 (reset flags) -> CZ not taken, so HLT stops immediately with A=01H.
    let (cpu, _) = run_code(
        &[0x3E, 0x01, 0xCC, 0x0A, 0x00, 0x76, 0x00, 0x00, 0x00, 0x00, 0x3E, 0x77, 0xC9],
        0,
    );
    assert_eq!(cpu.regs.a, 0x01);
    assert_eq!(cpu.regs.sp, 0xFFFF);
}

#[test]
fn conditional_ret_and_rst() {
    // CALL SUB; HLT; SUB: MVI A,00H; RZ (not taken); MVI A,99H; RET
    let (cpu, _) = run_code(
        &[0xCD, 0x06, 0x00, 0x76, 0x00, 0x00, 0x3E, 0x00, 0xC8, 0x3E, 0x99, 0xC9],
        0,
    );
    assert_eq!(cpu.regs.a, 0x99);
    assert_eq!(cpu.regs.sp, 0xFFFF);
    // RST 5 at 0000: pushes 0001, jumps to 0028H
    let mut cpu = make_cpu(&[0xEF], 0);
    cpu.regs.sp = 0x3000;
    step(&mut cpu);
    assert_eq!(cpu.regs.pc, 0x0028);
    assert_eq!(cpu.regs.sp, 0x2FFE);
    assert_eq!(cpu.mem.read16(0x2FFE), 0x0001);
    assert_eq!(cpu.instructions, 1);
    assert_eq!(cpu.cycles, 12);
}

#[test]
fn pchl_and_stack_layout() {
    // LXI SP,3000H; LXI H,4000H; PUSH H; POP B; HLT
    let (cpu, _) = run_code(&[0x31, 0x00, 0x30, 0x21, 0x00, 0x40, 0xE5, 0xC1, 0x76], 0);
    assert_eq!(cpu.regs.bc(), 0x4000);
    assert_eq!(cpu.regs.sp, 0x3000);
    assert_eq!(cpu.mem.read(0x2FFE), 0x00);
    assert_eq!(cpu.mem.read(0x2FFF), 0x40);
}

// ---------------------------------------------------------------------------
// I/O, interrupts, machine control
// ---------------------------------------------------------------------------
#[test]
fn in_out_ports() {
    let mut cpu = make_cpu(&[0x3E, 0x5A, 0xD3, 0x10, 0x3E, 0x00, 0xDB, 0x10, 0x76], 0);
    cpu.io_ports.insert(0x11, 0xA5);
    cpu.run(1_000_000, 2.0);
    assert_eq!(cpu.io_ports.get(&0x10), Some(&0x5A));
    assert_eq!(cpu.regs.a, 0x5A);
    let mut cpu = make_cpu(&[0xDB, 0x11, 0x76], 0);
    cpu.io_ports.insert(0x11, 0xA5);
    cpu.run(1_000_000, 2.0);
    assert_eq!(cpu.regs.a, 0xA5);
}

#[test]
fn ei_di_delay_and_rst75_service() {
    // EI; MVI A,11H; NOP; HLT. RST 7.5 vector at 003CH: MVI A,99H; RET
    let mut cpu = make_cpu(&[0xFB, 0x3E, 0x11, 0x00, 0x76], 0);
    cpu.mem.load(0x003C, &[0x3E, 0x99, 0xC9]);
    cpu.request_interrupt("RST7.5", true).unwrap();
    cpu.run(20, 2.0);
    assert_eq!(cpu.regs.a, 0x99);
    assert_eq!(cpu.interrupt_count, 1);
    assert!(!cpu.ien);
    assert!(!cpu.pending.rst75);
}

#[test]
fn di_blocks_maskable_interrupts_and_sim_rim() {
    // DI; NOP; HLT with INTR pending: must not service
    let mut cpu = make_cpu(&[0xF3, 0x00, 0x76], 0);
    cpu.request_interrupt("INTR", true).unwrap();
    cpu.run(1_000_000, 2.0);
    assert_eq!(cpu.regs.a, 0);
    assert_eq!(cpu.interrupt_count, 0);
    // RIM reads pending INTR (bit 0) and IEN (bit 1)
    let mut cpu = make_cpu(&[0x20, 0x76], 0);
    cpu.request_interrupt("INTR", true).unwrap();
    cpu.run(1_000_000, 2.0);
    assert_eq!(cpu.regs.a & 0x03, 0x01);
    // SIM masks RST 7.5 (bit0=1), sets SOD (bit6) and resets RST 7.5 pending (bit4=1)
    let mut cpu = make_cpu(&[0x3E, 0x51, 0x30, 0x76], 0);
    cpu.pending.rst75 = true;
    cpu.run(1_000_000, 2.0);
    assert_eq!(cpu.interrupt_mask, 1);
    assert!(cpu.sod);
    assert!(!cpu.pending.rst75);
}

#[test]
fn illegal_opcode_leaves_pc_and_run_reports_it() {
    for &opcode in undocumented_opcodes() {
        let mut cpu = make_cpu(&[opcode], 0);
        let info = cpu.step().expect_err("undocumented opcode must fail");
        assert_eq!(info.opcode, opcode);
        assert_eq!(cpu.regs.pc, 0);
    }
    let mut cpu = make_cpu(&[0x3E, 0x01, 0xCB, 0x76], 0);
    let result = cpu.run(1_000_000, 2.0);
    assert_eq!(result.reason, "illegal");
    assert!(result.message.contains("CB"));
}

#[test]
fn every_documented_opcode_executes() {
    assert_eq!(opcode_count(), 246);
    assert_eq!(undocumented_opcodes().len(), 10);
    for opcode in 0..=255u8 {
        let Some(info) = &OPCODES[opcode as usize] else {
            continue;
        };
        let mut cpu = CPU::default();
        cpu.mem.fill(0, 0xFFFF, 0x00);
        cpu.mem.load(0, &[opcode, 0x00, 0x00]);
        cpu.regs.sp = 0xC000;
        cpu.regs.pc = 0;
        let result = step(&mut cpu);
        assert_eq!(result.opcode, opcode);
        assert_eq!(cpu.instructions, 1);
        let allowed = [Some(info.cycles), info.cycles_not_taken];
        assert!(allowed.contains(&Some(result.cycles as u8)), "{opcode:02X} {}", info.mnemonic);
        assert!(!cpu.last_instruction.is_empty());
    }
}

#[test]
fn disassembler_formats_operands() {
    let cpu = make_cpu(
        &[0x21, 0x50, 0x20, 0x3E, 0x49, 0x86, 0xC3, 0x00, 0x20, 0xEF, 0x76],
        0,
    );
    assert_eq!(disassemble_one(&cpu.mem, 0).0, "LXI H,2050H");
    assert_eq!(disassemble_one(&cpu.mem, 3).0, "MVI A,49H");
    assert_eq!(disassemble_one(&cpu.mem, 5).0, "ADD M");
    assert_eq!(disassemble_one(&cpu.mem, 6).0, "JMP 2000H");
    assert_eq!(disassemble_one(&cpu.mem, 9).0, "RST 5");
    let mut cpu2 = make_cpu(&[], 0);
    cpu2.mem.write(0x0100, 0xCB); // undocumented opcode
    assert!(disassemble_one(&cpu2.mem, 0x0100).0.starts_with("DB CBH"));
}

#[test]
fn cycles_for_small_program_and_timeout_limit() {
    // MVI A,01H (7) ; MVI B,02H (7) ; ADD B (4) ; HLT (5)
    let (cpu, result) = run_code(&[0x3E, 0x01, 0x06, 0x02, 0x80, 0x76], 0);
    assert_eq!(result.reason, "halted");
    assert_eq!(result.steps, 4);
    assert_eq!(result.cycles, 23);
    assert_eq!(cpu.cycles, 23);
    // Tight infinite loop: JMP 0000H
    let mut cpu = make_cpu(&[0xC3, 0x00, 0x00], 0);
    let result = cpu.run(50, 2.0);
    assert_eq!(result.reason, "limit");
    assert_eq!(result.steps, 50);
    assert_eq!(result.cycles, 500);
}

#[test]
fn run_after_halt_is_noop() {
    let mut cpu = make_cpu(&[0x76], 0);
    cpu.run(1_000_000, 2.0);
    assert!(cpu.halted);
    let result = cpu.run(1_000_000, 2.0);
    assert_eq!(result.reason, "halted");
    assert_eq!(result.steps, 0);
}
