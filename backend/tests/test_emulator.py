"""Emulator tests against documented Intel 8085 behaviour."""

import pytest

from backend.emulator.cpu import CPU, IllegalInstruction
from backend.emulator.decoder import OPCODES, UNDOCUMENTED_OPCODES, disassemble_one
from backend.emulator.flags import Flags
from backend.emulator.memory import Memory
from backend.emulator.registers import Registers
from backend.tests.helpers import make_cpu, run_code


# ---------------------------------------------------------------------------
# Registers, flags, memory
# ---------------------------------------------------------------------------
def test_reset_register_state():
    cpu = CPU()
    cpu.regs.pc = 0x1234
    cpu.reset()
    assert [cpu.regs.a, cpu.regs.b, cpu.regs.c, cpu.regs.d, cpu.regs.e, cpu.regs.h, cpu.regs.l] == [0] * 7
    assert cpu.regs.pc == 0
    assert cpu.regs.sp == 0xFFFF
    assert cpu.regs.flags.to_byte() == 0x02
    assert cpu.halted is False


def test_register_pairs_and_psw():
    regs = Registers()
    regs.bc = 0x1234
    regs.de = 0xABCD
    regs.hl = 0x2050
    assert (regs.b, regs.c) == (0x12, 0x34)
    assert (regs.d, regs.e) == (0xAB, 0xCD)
    assert (regs.h, regs.l) == (0x20, 0x50)
    regs.flags.load(0xC5)  # S=1, Z=1, AC=0, P=1, CY=1; fixed bits enforced
    regs.a = 0x9A
    assert regs.get_pair("PSW") == 0x9AC7
    regs.set_pair("PSW", 0x123F)
    assert regs.a == 0x12
    assert regs.flags.to_byte() == 0x17  # D5, D3 forced low, D1 forced high


def test_flag_helpers_parity_and_fixed_bits():
    flags = Flags()
    flags.set_szp(0x00)
    assert flags.zero and flags.parity and not flags.sign
    flags.set_szp(0x80)
    assert flags.sign and not flags.zero and not flags.parity
    flags.set_szp(0x03)  # two ones: parity even
    assert flags.parity
    flags.load(0xFF)
    assert flags.to_byte() == 0xD7


def test_memory_read_write_wrap_and_little_endian():
    mem = Memory()
    mem.write(0xFFFF, 0xAA)
    mem.write(0x0000, 0xBB)
    assert mem.read(0xFFFF) == 0xAA
    assert mem.read(0x10000) == 0xBB
    mem.write16(0xFFFF, 0x1234)
    assert mem.read(0xFFFF) == 0x34
    assert mem.read(0x0000) == 0x12
    assert mem.read16(0xFFFF) == 0x1234
    mem.load(0xFFFE, [1, 2, 3, 4])
    assert mem.read(0xFFFE) == 1 and mem.read(0x0000) == 3
    mem.fill(0x10, 0x12, 0x5A)
    assert mem.dump(0x10, 4) == bytes([0x5A, 0x5A, 0x5A, 0x00])
    mem.clear()
    assert mem.dump(0, 4) == b"\x00\x00\x00\x00"


# ---------------------------------------------------------------------------
# Data transfer
# ---------------------------------------------------------------------------
def test_mvi_mov_and_memory_operands():
    # MVI A,12H; MVI B,34H; MOV C,A; MOV D,B; MOV A,C; MOV M,A; MOV E,M; HLT
    cpu, result = run_code([0x3E, 0x12, 0x06, 0x34, 0x4F, 0x50, 0x79, 0x77, 0x5E, 0x76])
    assert result.reason == "halted"
    assert cpu.regs.a == 0x12 and cpu.regs.b == 0x34 and cpu.regs.c == 0x12
    assert cpu.regs.d == 0x34 and cpu.regs.e == 0x12
    assert cpu.mem.read(cpu.regs.hl) == 0x12


def test_lxi_dad_inx_dcx_and_16bit_load_store():
    # LXI H,2000H; LXI D,0102H; DAD D; SHLD 3000H; LHLD 3000H; INX H; DCX D; HLT
    cpu, _ = run_code([0x21, 0x00, 0x20, 0x11, 0x02, 0x01, 0x19,
                       0x22, 0x00, 0x30, 0x2A, 0x00, 0x30, 0x23, 0x1B, 0x76])
    assert cpu.regs.hl == 0x2103
    assert cpu.regs.de == 0x0101
    assert cpu.mem.read16(0x3000) == 0x2102  # SHLD happened before INX H


def test_lda_sta_ldax_stax_xchg():
    mem = [0x3A, 0x00, 0x20,      # LDA 2000H -> 7FH
           0x32, 0x10, 0x20,      # STA 2010H
           0x01, 0x00, 0x20,      # LXI B,2000H
           0x0A,                  # LDAX B -> 7FH
           0x3C,                  # INR A -> 80H
           0x02,                  # STAX B -> [2000]=80H
           0x11, 0x34, 0x12,      # LXI D,1234H
           0x21, 0x00, 0x00,      # LXI H,0000H
           0xEB,                  # XCHG -> HL=1234H, DE=0000H
           0x76]
    cpu = make_cpu(mem)
    cpu.mem.write(0x2000, 0x7F)
    cpu.run()
    assert cpu.mem.read(0x2010) == 0x7F
    assert cpu.mem.read(0x2000) == 0x80
    assert cpu.regs.hl == 0x1234
    assert cpu.regs.de == 0x0000


def test_xthl_sphl_pchl():
    # LXI SP,2100H; LXI H,1234H; PUSH H; LXI H,ABCDH; XTHL; SPHL; PCHL
    cpu = make_cpu([0x31, 0x00, 0x21, 0x21, 0x34, 0x12, 0xE5,
                    0x21, 0xCD, 0xAB, 0xE3, 0xF9, 0xE9])
    cpu.mem.write(0x1234, 0x76)  # HLT at the PCHL target
    result = cpu.run(max_steps=20)
    assert result.reason == "halted"
    # XTHL swaps HL=ABCD with the stack top (1234), so HL=1234 and [SP]=ABCD.
    assert cpu.mem.read16(0x20FE) == 0xABCD  # old stack top after XTHL
    # SPHL makes SP=HL=1234, then PCHL jumps to HL=1234 and executes HLT.
    assert cpu.regs.sp == 0x1234
    assert cpu.regs.pc == 0x1235


def test_push_pop_psw_and_bc():
    # LXI SP,2200H; LXI B,1234H; PUSH B; POP D; MVI A,5AH; STC; PUSH PSW; MVI A,00H; POP PSW
    cpu = make_cpu([0x31, 0x00, 0x22, 0x01, 0x34, 0x12, 0xC5, 0xD1,
                    0x3E, 0x5A, 0x37, 0xF5, 0x3E, 0x00, 0xF1, 0x76])
    cpu.run()
    assert cpu.regs.de == 0x1234
    assert cpu.regs.a == 0x5A
    assert cpu.regs.flags.cy is True
    assert cpu.regs.sp == 0x2200
    # The last push was PSW: F=03H at SP, A=5AH at SP+1
    assert cpu.mem.read(0x21FE) == 0x03 and cpu.mem.read(0x21FF) == 0x5A


# ---------------------------------------------------------------------------
# Arithmetic and flags
# ---------------------------------------------------------------------------
def test_add_and_flags():
    # MVI A,7FH; ADI 01H -> 80H, S=1, AC=1, P=0, CY=0
    cpu, _ = run_code([0x3E, 0x7F, 0xC6, 0x01, 0x76])
    assert cpu.regs.a == 0x80
    f = cpu.regs.flags
    assert f.sign and not f.zero and f.ac and not f.parity and not f.cy


def test_add_carry_zero_parity():
    # MVI A,FFH; ADI 01H -> 00H with CY=1, Z=1, AC=1, P=1
    cpu, _ = run_code([0x3E, 0xFF, 0xC6, 0x01, 0x76])
    assert cpu.regs.a == 0x00
    f = cpu.regs.flags
    assert f.zero and f.cy and f.ac and f.parity and not f.sign


def test_adc_uses_carry_in():
    # MVI A,0FH; STC; ACI 00H -> 10H, AC=1, CY=0
    cpu, _ = run_code([0x3E, 0x0F, 0x37, 0xCE, 0x00, 0x76])
    assert cpu.regs.a == 0x10
    assert cpu.regs.flags.ac and not cpu.regs.flags.cy


def test_subtract_borrow_flags():
    # MVI A,10H; SUI 20H -> F0H, CY=1, AC=0, S=1, P=1
    cpu, _ = run_code([0x3E, 0x10, 0xD6, 0x20, 0x76])
    assert cpu.regs.a == 0xF0
    f = cpu.regs.flags
    assert f.cy and f.sign and f.parity and not f.zero and not f.ac


def test_subtract_without_borrow_and_aux_carry():
    # MVI A,15H; SUI 05H -> 10H, AC=0, CY=0
    cpu, _ = run_code([0x3E, 0x15, 0xD6, 0x05, 0x76])
    assert cpu.regs.a == 0x10 and not cpu.regs.flags.ac and not cpu.regs.flags.cy
    # MVI A,10H; SUI 01H -> 0FH, AC=1 (borrow from bit 4), CY=0
    cpu, _ = run_code([0x3E, 0x10, 0xD6, 0x01, 0x76])
    assert cpu.regs.a == 0x0F and cpu.regs.flags.ac and not cpu.regs.flags.cy


def test_sbb_and_cmp_do_not_change_accumulator():
    # MVI A,00H; STC; SUI 00H -> FFH, CY=1; MVI A,05H; SBB B(=02H) with CY=1 -> 02H
    cpu, _ = run_code([0x3E, 0x00, 0x37, 0xDE, 0x00, 0x06, 0x02, 0x3E, 0x05, 0x98, 0x76])
    assert cpu.regs.a == 0x02 and not cpu.regs.flags.cy
    # CMP equal: MVI A,42H; MVI B,42H; CMP B -> A unchanged, Z=1, CY=0
    cpu, _ = run_code([0x3E, 0x42, 0x06, 0x42, 0xB8, 0x76])
    assert cpu.regs.a == 0x42 and cpu.regs.flags.zero and not cpu.regs.flags.cy


def test_inr_dcr_preserve_carry():
    # MVI A,FFH; STC; INR A -> 00H, Z=1, CY remains 1, AC=1
    cpu, _ = run_code([0x3E, 0xFF, 0x37, 0x3C, 0x76])
    assert cpu.regs.a == 0x00
    f = cpu.regs.flags
    assert f.zero and f.cy and f.ac
    # MVI B,00H; STC; DCR B -> FFH, S=1, CY stays 1, AC=1
    cpu, _ = run_code([0x06, 0x00, 0x37, 0x05, 0x76])
    assert cpu.regs.b == 0xFF and cpu.regs.flags.cy and cpu.regs.flags.sign and cpu.regs.flags.ac


def test_inr_dcr_memory_operands():
    cpu = make_cpu([0x34, 0x35, 0x76])  # INR M; DCR M
    cpu.regs.hl = 0x4000
    cpu.mem.write(0x4000, 0xFF)
    cpu.run()
    assert cpu.mem.read(0x4000) == 0xFF  # wrapped through 00 to FF


@pytest.mark.parametrize(
    "start, ac_in, value, expected, cy_out",
    [
        (0x15, 0, 0x27, 0x42, 0),   # 15 + 27 = 3C (non-BCD), DAA -> 42
        (0x99, 0, 0x01, 0x00, 1),   # 99 + 01 = 9A -> 00 with carry
        (0x45, 0, 0x38, 0x83, 0),   # 45 + 38 = 7D -> 83
        (0x79, 0, 0x35, 0x14, 1),   # 79 + 35 = AE -> 14 with carry
        (0x24, 0, 0x00, 0x24, 0),   # already valid BCD
    ],
)
def test_daa_after_addition(start, ac_in, value, expected, cy_out):
    cpu = make_cpu([0x3E, start, 0xC6, value, 0x27, 0x76])
    cpu.run()
    assert cpu.regs.a == expected
    assert cpu.regs.flags.cy is bool(cy_out)


def test_dad_carry_and_16bit_wrap():
    # LXI H,FFFFH; LXI B,0001H; DAD B -> HL=0000, CY=1; INX H -> 0001; DCX H -> 0000
    cpu, _ = run_code([0x21, 0xFF, 0xFF, 0x01, 0x01, 0x00, 0x09, 0x23, 0x2B, 0x76])
    assert cpu.regs.hl == 0x0000 and cpu.regs.flags.cy
    # DAD does not touch the Z flag (set by XRA A)
    cpu, _ = run_code([0xAF, 0x21, 0x00, 0x00, 0x09, 0x76])
    assert cpu.regs.flags.cy is False and cpu.regs.flags.zero is True


# ---------------------------------------------------------------------------
# Logical, rotate and special instructions
# ---------------------------------------------------------------------------
def test_logical_register_operations():
    # MVI A,F0H; MVI B,3CH; ANA B -> 30H, AC=1, CY=0
    cpu, _ = run_code([0x3E, 0xF0, 0x06, 0x3C, 0xA0, 0x76])
    assert cpu.regs.a == 0x30
    assert cpu.regs.flags.ac and not cpu.regs.flags.cy
    # XRA B from 30H -> 0CH, AC=0, CY=0
    cpu, _ = run_code([0x3E, 0xF0, 0x06, 0x3C, 0xA0, 0xA8, 0x76])
    assert cpu.regs.a == 0x0C and not cpu.regs.flags.ac and not cpu.regs.flags.cy
    # ORA / ORI / ANI / XRI
    cpu, _ = run_code([0x3E, 0x80, 0xF6, 0x01, 0xE6, 0x0F, 0xEE, 0x03, 0x76])
    assert cpu.regs.a == 0x02
    assert cpu.regs.flags.ac is False


def test_cma_stc_cmc_rotates():
    cpu, _ = run_code([0x3E, 0x81, 0x2F, 0x76])  # CMA
    assert cpu.regs.a == 0x7E
    cpu, _ = run_code([0x37, 0x3F, 0x3F, 0x76])  # STC; CMC; CMC
    assert cpu.regs.flags.cy is True
    cpu, _ = run_code([0x3E, 0x81, 0x07, 0x76])  # RLC: A=03H, CY=1
    assert cpu.regs.a == 0x03 and cpu.regs.flags.cy
    cpu, _ = run_code([0x3E, 0x81, 0x0F, 0x76])  # RRC: A=C0H, CY=1
    assert cpu.regs.a == 0xC0 and cpu.regs.flags.cy
    cpu, _ = run_code([0x3E, 0x80, 0x37, 0x17, 0x76])  # RAL: old A=80, CY=1 -> A=01, CY=1
    assert cpu.regs.a == 0x01 and cpu.regs.flags.cy
    cpu, _ = run_code([0x3E, 0x01, 0x37, 0x1F, 0x76])  # RAR: old A=01, CY=1 -> A=80, CY=1
    assert cpu.regs.a == 0x80 and cpu.regs.flags.cy


# ---------------------------------------------------------------------------
# Branching, calls, stack
# ---------------------------------------------------------------------------
def test_jmp_and_conditional_jumps():
    # MVI A,00H; JZ 0009H (skips MVI A,FFH); MVI A,11H; JNZ 0010H (skips MVI A,22H); HLT
    code = [0x3E, 0x00, 0xCA, 0x09, 0x00, 0x3E, 0xFF, 0x00, 0x00,
            0x3E, 0x11, 0xC2, 0x10, 0x00, 0x3E, 0x22, 0x76]
    cpu, _ = run_code(code)
    assert cpu.regs.a == 0x11 and cpu.regs.pc == 0x0011


@pytest.mark.parametrize(
    "flag_setup, opcode, taken",
    [
        ("Z", 0xCA, True), ("Z", 0xC2, False),
        ("CY", 0xDA, True), ("CY", 0xD2, False),
        ("P", 0xEA, True), ("P", 0xE2, False),
        ("S", 0xFA, True), ("S", 0xF2, False),
    ],
)
def test_conditional_jump_conditions(flag_setup, opcode, taken):
    # Set the requested flag, then Jcc to HLT, skipping MVI B,01H.
    setup = {
        "Z": [0xAF],              # XRA A -> Z=1
        "CY": [0x37],             # STC -> CY=1
        "P": [0x3E, 0x03, 0xB7],  # ORA A -> P=1
        "S": [0x3E, 0x80, 0xB7],  # ORA A -> S=1
    }[flag_setup]
    target = len(setup) + 5  # skip the 2-byte MVI B and jump to HLT
    code = setup + [opcode, target & 0xFF, target >> 8, 0x06, 0x01, 0x76]
    cpu, _ = run_code(code)
    assert (cpu.regs.b == 0x00) is taken


def test_call_ret_nested_and_conditional_call():
    # CALL SUB; HLT; SUB: MVI A,55H; RET
    cpu, result = run_code([0xCD, 0x06, 0x00, 0x76, 0x00, 0x00, 0x3E, 0x55, 0xC9])
    assert result.reason == "halted" and cpu.regs.a == 0x55 and cpu.regs.sp == 0xFFFF
    # Z=1 (XRA A) -> CZ taken; SUB at 0009H sets A=77H and returns to HLT at 0005H.
    cpu, _ = run_code([0xAF, 0xCC, 0x09, 0x00, 0x76, 0x00, 0x00, 0x00, 0x00, 0x3E, 0x77, 0xC9])
    assert cpu.regs.a == 0x77
    # Z=0 (reset flags) -> CZ not taken, so HLT stops immediately with A=01H.
    cpu, _ = run_code([0x3E, 0x01, 0xCC, 0x0A, 0x00, 0x76, 0x00, 0x00, 0x00, 0x00, 0x3E, 0x77, 0xC9])
    assert cpu.regs.a == 0x01 and cpu.regs.sp == 0xFFFF


def test_conditional_ret_and_rst():
    # CALL SUB; HLT; SUB: MVI A,00H; RZ (not taken); MVI A,99H; RET
    cpu, _ = run_code([0xCD, 0x06, 0x00, 0x76, 0x00, 0x00, 0x3E, 0x00, 0xC8, 0x3E, 0x99, 0xC9])
    assert cpu.regs.a == 0x99 and cpu.regs.sp == 0xFFFF
    # RST 5 at 0000: pushes 0001, jumps to 0028H
    cpu = make_cpu([0xEF])
    cpu.regs.sp = 0x3000
    cpu.step()
    assert cpu.regs.pc == 0x0028
    assert cpu.regs.sp == 0x2FFE
    assert cpu.mem.read16(0x2FFE) == 0x0001
    assert cpu.instructions == 1 and cpu.cycles == 12


def test_pchl_and_stack_layout():
    # LXI SP,3000H; LXI H,4000H; PUSH H; POP B; HLT
    cpu, _ = run_code([0x31, 0x00, 0x30, 0x21, 0x00, 0x40, 0xE5, 0xC1, 0x76])
    assert cpu.regs.bc == 0x4000
    assert cpu.regs.sp == 0x3000
    assert cpu.mem.read(0x2FFE) == 0x00 and cpu.mem.read(0x2FFF) == 0x40


# ---------------------------------------------------------------------------
# I/O, interrupts, machine control
# ---------------------------------------------------------------------------
def test_in_out_ports():
    cpu = make_cpu([0x3E, 0x5A, 0xD3, 0x10, 0x3E, 0x00, 0xDB, 0x10, 0x76])
    cpu.io_ports[0x11] = 0xA5
    cpu.run()
    assert cpu.io_ports[0x10] == 0x5A
    assert cpu.regs.a == 0x5A
    cpu = make_cpu([0xDB, 0x11, 0x76])
    cpu.io_ports[0x11] = 0xA5
    cpu.run()
    assert cpu.regs.a == 0xA5


def test_ei_di_delay_and_rst75_service():
    # EI; MVI A,11H; NOP; HLT. RST 7.5 vector at 003CH: MVI A,99H; RET
    cpu = make_cpu([0xFB, 0x3E, 0x11, 0x00, 0x76], origin=0x0000)
    cpu.mem.load(0x003C, [0x3E, 0x99, 0xC9])
    cpu.request_interrupt("RST7.5")
    cpu.run(max_steps=20)
    assert cpu.regs.a == 0x99
    assert cpu.interrupt_count == 1
    assert cpu.ien is False
    assert cpu.pending["RST7.5"] is False


def test_di_blocks_maskable_interrupts_and_sim_rim():
    # DI; NOP; HLT with INTR pending: must not service
    cpu = make_cpu([0xF3, 0x00, 0x76])
    cpu.request_interrupt("INTR")
    cpu.run()
    assert cpu.regs.a == 0 and cpu.interrupt_count == 0
    # RIM reads pending INTR (bit 0) and IEN (bit 1)
    cpu = make_cpu([0x20, 0x76])
    cpu.request_interrupt("INTR")
    cpu.run()
    assert cpu.regs.a & 0x03 == 0x01
    # SIM masks RST 7.5 (bit0=1), sets SOD (bit6) and resets RST 7.5 pending (bit4=1)
    cpu = make_cpu([0x3E, 0x51, 0x30, 0x76])
    cpu.pending["RST7.5"] = True
    cpu.run()
    assert cpu.interrupt_mask == 1 and cpu.sod is True and cpu.pending["RST7.5"] is False


def test_illegal_opcode_leaves_pc_and_run_reports_it():
    for opcode in UNDOCUMENTED_OPCODES:
        cpu = make_cpu([opcode])
        with pytest.raises(IllegalInstruction) as info:
            cpu.step()
        assert info.value.opcode == opcode
        assert cpu.regs.pc == 0
    cpu = make_cpu([0x3E, 0x01, 0xCB, 0x76])
    result = cpu.run()
    assert result.reason == "illegal" and "CB" in result.message


def test_every_documented_opcode_executes():
    assert len(OPCODES) == 246
    assert len(UNDOCUMENTED_OPCODES) == 10
    for opcode, info in OPCODES.items():
        cpu = CPU()
        cpu.mem.fill(0, 0xFFFF, 0x00)
        cpu.mem.load(0, [opcode, 0x00, 0x00])
        cpu.regs.sp = 0xC000
        cpu.regs.pc = 0
        result = cpu.step()
        assert result.opcode == opcode
        assert cpu.instructions == 1
        allowed = {info.cycles, info.cycles_not_taken}
        assert result.cycles in allowed, f"{opcode:02X} {info.mnemonic}"
        assert isinstance(cpu.last_instruction, str) and cpu.last_instruction


def test_disassembler_formats_operands():
    cpu = make_cpu([0x21, 0x50, 0x20, 0x3E, 0x49, 0x86, 0xC3, 0x00, 0x20, 0xEF, 0x76])
    assert disassemble_one(cpu.mem, 0)[0] == "LXI H,2050H"
    assert disassemble_one(cpu.mem, 3)[0] == "MVI A,49H"
    assert disassemble_one(cpu.mem, 5)[0] == "ADD M"
    assert disassemble_one(cpu.mem, 6)[0] == "JMP 2000H"
    assert disassemble_one(cpu.mem, 9)[0] == "RST 5"
    cpu.mem.write(0x0100, 0xCB)  # undocumented opcode
    assert disassemble_one(cpu.mem, 0x0100)[0].startswith("DB CBH")


def test_cycles_for_small_program_and_timeout_limit():
    # MVI A,01H (7) ; MVI B,02H (7) ; ADD B (4) ; HLT (5)
    cpu, result = run_code([0x3E, 0x01, 0x06, 0x02, 0x80, 0x76])
    assert result.reason == "halted"
    assert result.steps == 4 and result.cycles == 23
    assert cpu.cycles == 23
    # Tight infinite loop: JMP 0000H
    cpu = make_cpu([0xC3, 0x00, 0x00])
    result = cpu.run(max_steps=50)
    assert result.reason == "limit" and result.steps == 50
    assert result.cycles == 500


def test_run_after_halt_is_noop():
    cpu = make_cpu([0x76])
    cpu.run()
    assert cpu.halted
    result = cpu.run()
    assert result.reason == "halted" and result.steps == 0
