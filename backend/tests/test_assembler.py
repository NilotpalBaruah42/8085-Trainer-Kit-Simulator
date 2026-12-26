"""Assembler tests, including running assembled programs on the emulator."""

import pytest

from backend.emulator.assembler import assemble, split_operands
from backend.tests.helpers import make_cpu


def test_assemble_addition_program_and_run_it():
    source = """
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
    """
    result = assemble(source)
    assert result.ok, result.errors
    assert result.start == 0x2000
    assert result.end == 0x2051
    assert result.symbols == {"START": 0x2000, "DATA": 0x2050}
    assert [result.code[a] for a in range(0x2000, 0x2009)] == [0x21, 0x50, 0x20, 0x7E, 0x23, 0x86, 0x23, 0x77, 0x76]
    # The code is not contiguous (ORG 2050H follows), so load by address.
    cpu = make_cpu([])
    for address, byte in result.code.items():
        cpu.mem.write(address, byte)
    cpu.regs.pc = result.start
    run = cpu.run()
    assert run.reason == "halted"
    assert cpu.regs.a == 0x9F and cpu.mem.read(0x2052) == 0x9F
    assert len(result.listing) == 8  # seven instructions plus the DB line


def test_labels_with_and_without_colon_and_forward_reference():
    source = """
            LXI H, 0000H
            MVI B, 03H
    LOOP    INX H
            DCR B
            JNZ LOOP
            JMP DONE
            MVI A, FFH
    DONE:   MOV A, H
            HLT
    """
    result = assemble(source)
    assert result.ok, result.errors
    assert result.symbols["LOOP"] == 0x2005
    assert result.symbols["DONE"] == 0x200F
    cpu = make_cpu([result.code[a] for a in sorted(result.code)], origin=result.start)
    cpu.run()
    assert cpu.regs.hl == 0x0003 and cpu.regs.a == 0x00 and cpu.regs.pc == 0x2011


def test_directives_equ_org_db_dw_ds_strings():
    source = """
    COUNT   EQU 3
            ORG 1000H
            DB 1, 0FFH, 'A, B', "xy", -1
            DW 1234H, TABLE
    TABLE:  DS COUNT
            DB 2BH, 1010B, 17Q, 0x0A
    """
    result = assemble(source)
    assert result.ok, result.errors
    assert result.start == 0x1000
    table = 0x1000 + 9 + 4
    assert result.symbols["TABLE"] == table
    data = result.code
    # First DB items: 01, FF, "A, B" (4 bytes), "xy" (2), -1 (FF)
    expected_prefix = [0x01, 0xFF, 0x41, 0x2C, 0x20, 0x42, 0x78, 0x79, 0xFF]
    assert [data[0x1000 + i] for i in range(len(expected_prefix))] == expected_prefix
    assert data[0x1009] == 0x34 and data[0x100A] == 0x12
    assert data[0x100B] == (table & 0xFF) and data[0x100C] == (table >> 8)
    assert [data[table + i] for i in range(3)] == [0, 0, 0]
    assert [data[table + 3 + i] for i in range(4)] == [0x2B, 0x0A, 0x0F, 0x0A]


def test_full_instruction_encodings():
    cases = {
        "NOP": [0x00], "RLC": [0x07], "DAA": [0x27], "CMA": [0x2F], "SIM": [0x30],
        "STC": [0x37], "CMC": [0x3F], "HLT": [0x76], "XCHG": [0xEB], "XTHL": [0xE3],
        "SPHL": [0xF9], "PCHL": [0xE9], "EI": [0xFB], "DI": [0xF3], "RET": [0xC9],
        "RNZ": [0xC0], "RZ": [0xC8], "RNC": [0xD0], "RC": [0xD8], "RPO": [0xE0],
        "RPE": [0xE8], "RP": [0xF0], "RM": [0xF8], "RIM": [0x20],
        "MOV A, B": [0x78], "MOV M, A": [0x77], "MOV C, M": [0x4E],
        "MVI A, 49H": [0x3E, 0x49], "MVI M, 12H": [0x36, 0x12],
        "LXI H, 2050H": [0x21, 0x50, 0x20], "LXI SP, FFFFH": [0x31, 0xFF, 0xFF],
        "STAX B": [0x02], "STAX D": [0x12], "LDAX B": [0x0A], "LDAX D": [0x1A],
        "LDA 2050H": [0x3A, 0x50, 0x20], "STA 2052H": [0x32, 0x52, 0x20],
        "LHLD 2050H": [0x2A, 0x50, 0x20], "SHLD 2070H": [0x22, 0x70, 0x20],
        "INX H": [0x23], "DCX SP": [0x3B], "DAD D": [0x19], "INR M": [0x34],
        "DCR C": [0x0D], "ADD B": [0x80], "ADC M": [0x8E], "SUB A": [0x97],
        "SBB E": [0x9B], "ANA M": [0xA6], "XRA D": [0xAA], "ORA H": [0xB4], "CMP M": [0xBE],
        "ADI 10H": [0xC6, 0x10], "ACI 01H": [0xCE, 0x01], "SUI 20H": [0xD6, 0x20],
        "SBI 30H": [0xDE, 0x30], "ANI 0FH": [0xE6, 0x0F], "XRI FFH": [0xEE, 0xFF],
        "ORI 80H": [0xF6, 0x80], "CPI 7FH": [0xFE, 0x7F],
        "JMP 2000H": [0xC3, 0x00, 0x20], "JNZ 2000H": [0xC2, 0x00, 0x20],
        "JZ 2000H": [0xCA, 0x00, 0x20], "JNC 2000H": [0xD2, 0x00, 0x20],
        "JC 2000H": [0xDA, 0x00, 0x20], "JPO 2000H": [0xE2, 0x00, 0x20],
        "JPE 2000H": [0xEA, 0x00, 0x20], "JP 2000H": [0xF2, 0x00, 0x20],
        "JM 2000H": [0xFA, 0x00, 0x20], "CALL 2000H": [0xCD, 0x00, 0x20],
        "CNZ 2000H": [0xC4, 0x00, 0x20], "CZ 2000H": [0xCC, 0x00, 0x20],
        "CNC 2000H": [0xD4, 0x00, 0x20], "CC 2000H": [0xDC, 0x00, 0x20],
        "CPO 2000H": [0xE4, 0x00, 0x20], "CPE 2000H": [0xEC, 0x00, 0x20],
        "CP 2000H": [0xF4, 0x00, 0x20], "CM 2000H": [0xFC, 0x00, 0x20],
        "PUSH B": [0xC5], "PUSH D": [0xD5], "PUSH H": [0xE5], "PUSH PSW": [0xF5],
        "POP B": [0xC1], "POP D": [0xD1], "POP H": [0xE1], "POP PSW": [0xF1],
        "RST 0": [0xC7], "RST 5": [0xEF], "RST 7": [0xFF],
        "IN 10H": [0xDB, 0x10], "OUT 20H": [0xD3, 0x20],
    }
    for index, (source, expected) in enumerate(cases.items()):
        result = assemble(source, default_origin=0x2000)
        assert result.ok, (source, result.errors)
        actual = [result.code[0x2000 + i] for i in range(len(expected))]
        assert actual == expected, source
    # EXREG aliases accepted by the assembler
    assert assemble("PUSH B").ok and assemble("PUSH BC").ok
    assert assemble("LXI B, 1234H").ok and assemble("DAD H").ok


def test_number_formats_and_character_literals():
    result = assemble("MVI A, 'Z'\nMVI B, 0FFH\nMVI C, 0x1A\nMVI D, 1010B\nMVI E, 17Q\nMVI H, 10\nHLT")
    assert result.ok, result.errors
    assert [result.code[a] for a in sorted(result.code)] == [0x3E, ord("Z"), 0x06, 0xFF, 0x0E, 0x1A, 0x16, 0x0A, 0x1E, 15, 0x26, 10, 0x76]


@pytest.mark.parametrize(
    "source, fragment",
    [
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
    ],
)
def test_assembler_errors(source, fragment):
    result = assemble(source)
    assert not result.ok
    assert any(fragment in error for error in result.errors), result.errors


def test_split_operands_handles_quotes_and_commas():
    assert split_operands("A, 'x, y', B") == ["A", "'x, y'", "B"]
    assert split_operands("") == []
    assert split_operands("2050H") == ["2050H"]
