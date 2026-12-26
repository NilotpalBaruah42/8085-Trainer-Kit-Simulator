"""Intel 8085 opcode table and disassembler.

The documented 8085 instruction set has 246 valid opcodes.  Ten opcodes are
undocumented on the 8085 and are intentionally absent from the table.
"""

from dataclasses import dataclass

REGISTERS = ["B", "C", "D", "E", "H", "L", "M", "A"]
PAIRS = ["BC", "DE", "HL", "SP"]
PUSH_PAIRS = ["BC", "DE", "HL", "PSW"]
ALU_NAMES = ["ADD", "ADC", "SUB", "SBB", "ANA", "XRA", "ORA", "CMP"]


@dataclass(frozen=True)
class OpcodeInfo:
    opcode: int
    mnemonic: str
    size: int = 1
    cycles: int = 4
    cycles_not_taken: int | None = None
    fmt: str | None = None
    a: int | None = None
    b: int | None = None


def _build_opcodes() -> dict:
    table = {}

    def add(op, mnemonic, size=1, cycles=4, not_taken=None, fmt=None, a=None, b=None):
        table[op] = OpcodeInfo(op, mnemonic, size, cycles, not_taken, fmt, a, b)

    # 0x00 - 0x3F (except RIM/SIM and undocumented opcodes).
    add(0x00, "NOP", cycles=4)
    for row, (high_name, low_name, middle_name, rp_mid) in enumerate([
        ("B", "C", "B", "BC"),
        ("D", "E", "D", "DE"),
        ("H", "L", "H", "HL"),
        ("SP", "A", "SP", "SP"),
    ]):
        base = row * 0x10
        add(base + 0x01, "LXI", 3, 10, fmt="{rp0},{d16}H", a=row)
        if row == 0:
            add(base + 0x02, "STAX", cycles=7, fmt="{rpb}", a=0)
        elif row == 1:
            add(base + 0x02, "STAX", cycles=7, fmt="{rpb}", a=1)
        elif row == 2:
            add(base + 0x02, "SHLD", 3, 16, fmt="{a16}H")
        else:
            add(base + 0x02, "STA", 3, 13, fmt="{a16}H")
        add(base + 0x03, "INX", cycles=6, fmt="{rp0}", a=row)
        # 0x04-0x06: INR/DCR/MVI for B, D, H and M (row 3).
        low_reg = [0, 2, 4, 6][row]
        low_cycles = 10 if row == 3 else 4
        low_mvi_cycles = 10 if row == 3 else 7
        add(base + 0x04, "INR", cycles=low_cycles, fmt="{r0}", a=low_reg)
        add(base + 0x05, "DCR", cycles=low_cycles, fmt="{r0}", a=low_reg)
        add(base + 0x06, "MVI", 2, low_mvi_cycles, fmt="{r0},{d8}H", a=low_reg)
        # Row specific accumulator/memory/pair instructions.
        if row == 0:
            add(base + 0x07, "RLC", cycles=4)
            add(base + 0x09, "DAD", cycles=10, fmt="{rp0}", a=0)
            add(base + 0x0A, "LDAX", cycles=7, fmt="{rpb}", a=0)
            add(base + 0x0B, "DCX", cycles=6, fmt="{rp0}", a=0)
            add(base + 0x0C, "INR", cycles=4, fmt="{r0}", a=1)
            add(base + 0x0D, "DCR", cycles=4, fmt="{r0}", a=1)
            add(base + 0x0E, "MVI", 2, 7, fmt="{r0},{d8}H", a=1)
            add(base + 0x0F, "RRC", cycles=4)
        elif row == 1:
            add(base + 0x07, "RAL", cycles=4)
            add(base + 0x09, "DAD", cycles=10, fmt="{rp0}", a=1)
            add(base + 0x0A, "LDAX", cycles=7, fmt="{rpb}", a=1)
            add(base + 0x0B, "DCX", cycles=6, fmt="{rp0}", a=1)
            add(base + 0x0C, "INR", cycles=4, fmt="{r0}", a=3)
            add(base + 0x0D, "DCR", cycles=4, fmt="{r0}", a=3)
            add(base + 0x0E, "MVI", 2, 7, fmt="{r0},{d8}H", a=3)
            add(base + 0x0F, "RAR", cycles=4)
        elif row == 2:
            add(base + 0x00, "RIM", cycles=4)
            add(base + 0x07, "DAA", cycles=4)
            add(base + 0x09, "DAD", cycles=10, fmt="{rp0}", a=2)
            add(base + 0x0A, "LHLD", 3, 16, fmt="{a16}H")
            add(base + 0x0B, "DCX", cycles=6, fmt="{rp0}", a=2)
            add(base + 0x0C, "INR", cycles=4, fmt="{r0}", a=5)
            add(base + 0x0D, "DCR", cycles=4, fmt="{r0}", a=5)
            add(base + 0x0E, "MVI", 2, 7, fmt="{r0},{d8}H", a=5)
            add(base + 0x0F, "CMA", cycles=4)
        else:
            add(base + 0x00, "SIM", cycles=4)
            add(base + 0x07, "STC", cycles=4)
            add(base + 0x09, "DAD", cycles=10, fmt="{rp0}", a=3)
            add(base + 0x0A, "LDA", 3, 13, fmt="{a16}H")
            add(base + 0x0B, "DCX", cycles=6, fmt="{rp0}", a=3)
            add(base + 0x0C, "INR", cycles=4, fmt="{r0}", a=7)
            add(base + 0x0D, "DCR", cycles=4, fmt="{r0}", a=7)
            add(base + 0x0E, "MVI", 2, 7, fmt="{r0},{d8}H", a=7)
            add(base + 0x0F, "CMC", cycles=4)

    # 0x40 - 0x7F: MOV dst, src and HLT.
    for op in range(0x40, 0x80):
        if op == 0x76:
            add(op, "HLT", cycles=5)
            continue
        dst = (op >> 3) & 0x07
        src = op & 0x07
        add(op, "MOV", cycles=7 if (dst == 6 or src == 6) else 4,
            fmt="{r0},{r1}", a=dst, b=src)

    # 0x80 - 0xBF: ALU operations with register or memory operand.
    for op in range(0x80, 0xC0):
        name = ALU_NAMES[(op - 0x80) >> 3]
        reg = op & 0x07
        add(op, name, cycles=7 if reg == 6 else 4, fmt="{r0}", a=reg)

    # 0xC0 - 0xFF.
    add(0xC0, "RNZ", cycles=12, not_taken=6)
    add(0xC1, "POP", cycles=10, fmt="{rp0}", a=0)
    add(0xC2, "JNZ", 3, 10, fmt="{a16}H")
    add(0xC3, "JMP", 3, 10, fmt="{a16}H")
    add(0xC4, "CNZ", 3, 18, not_taken=12, fmt="{a16}H")
    add(0xC5, "PUSH", cycles=12, fmt="{rp0}", a=0)
    add(0xC6, "ADI", 2, 7, fmt="{d8}H")
    add(0xC7, "RST", cycles=12, fmt="{rst}", a=0)
    add(0xC8, "RZ", cycles=12, not_taken=6)
    add(0xC9, "RET", cycles=10)
    add(0xCA, "JZ", 3, 10, fmt="{a16}H")
    add(0xCC, "CZ", 3, 18, not_taken=12, fmt="{a16}H")
    add(0xCD, "CALL", 3, 18, fmt="{a16}H")
    add(0xCE, "ACI", 2, 7, fmt="{d8}H")
    add(0xCF, "RST", cycles=12, fmt="{rst}", a=1)

    add(0xD0, "RNC", cycles=12, not_taken=6)
    add(0xD1, "POP", cycles=10, fmt="{rp0}", a=1)
    add(0xD2, "JNC", 3, 10, fmt="{a16}H")
    add(0xD3, "OUT", 2, 10, fmt="{port}H")
    add(0xD4, "CNC", 3, 18, not_taken=12, fmt="{a16}H")
    add(0xD5, "PUSH", cycles=12, fmt="{rp0}", a=1)
    add(0xD6, "SUI", 2, 7, fmt="{d8}H")
    add(0xD7, "RST", cycles=12, fmt="{rst}", a=2)
    add(0xD8, "RC", cycles=12, not_taken=6)
    add(0xDA, "JC", 3, 10, fmt="{a16}H")
    add(0xDB, "IN", 2, 10, fmt="{port}H")
    add(0xDC, "CC", 3, 18, not_taken=12, fmt="{a16}H")
    add(0xDE, "SBI", 2, 7, fmt="{d8}H")
    add(0xDF, "RST", cycles=12, fmt="{rst}", a=3)

    add(0xE0, "RPO", cycles=12, not_taken=6)
    add(0xE1, "POP", cycles=10, fmt="{rp0}", a=2)
    add(0xE2, "JPO", 3, 10, fmt="{a16}H")
    add(0xE3, "XTHL", cycles=16)
    add(0xE4, "CPO", 3, 18, not_taken=12, fmt="{a16}H")
    add(0xE5, "PUSH", cycles=12, fmt="{rp0}", a=2)
    add(0xE6, "ANI", 2, 7, fmt="{d8}H")
    add(0xE7, "RST", cycles=12, fmt="{rst}", a=4)
    add(0xE8, "RPE", cycles=12, not_taken=6)
    add(0xE9, "PCHL", cycles=6)
    add(0xEA, "JPE", 3, 10, fmt="{a16}H")
    add(0xEB, "XCHG", cycles=4)
    add(0xEC, "CPE", 3, 18, not_taken=12, fmt="{a16}H")
    add(0xEE, "XRI", 2, 7, fmt="{d8}H")
    add(0xEF, "RST", cycles=12, fmt="{rst}", a=5)

    add(0xF0, "RP", cycles=12, not_taken=6)
    add(0xF1, "POP", cycles=10, fmt="{rp0}", a=3)
    add(0xF2, "JP", 3, 10, fmt="{a16}H")
    add(0xF3, "DI", cycles=4)
    add(0xF4, "CP", 3, 18, not_taken=12, fmt="{a16}H")
    add(0xF5, "PUSH", cycles=12, fmt="{rp0}", a=3)
    add(0xF6, "ORI", 2, 7, fmt="{d8}H")
    add(0xF7, "RST", cycles=12, fmt="{rst}", a=6)
    add(0xF8, "RM", cycles=12, not_taken=6)
    add(0xF9, "SPHL", cycles=6)
    add(0xFA, "JM", 3, 10, fmt="{a16}H")
    add(0xFB, "EI", cycles=4)
    add(0xFC, "CM", 3, 18, not_taken=12, fmt="{a16}H")
    add(0xFE, "CPI", 2, 7, fmt="{d8}H")
    add(0xFF, "RST", cycles=12, fmt="{rst}", a=7)

    return dict(sorted(table.items()))


OPCODES = _build_opcodes()
UNDOCUMENTED_OPCODES = tuple(op for op in range(256) if op not in OPCODES)


def is_valid_opcode(opcode: int) -> bool:
    return (opcode & 0xFF) in OPCODES


def format_instruction(info: OpcodeInfo, data) -> str:
    """Format one instruction from its raw bytes."""
    if not info.fmt:
        return info.mnemonic
    b1 = data[1] if len(data) > 1 else 0
    b2 = data[2] if len(data) > 2 else 0
    word = b1 | (b2 << 8)
    values = {
        "r0": REGISTERS[info.a] if info.a is not None else "",
        "r1": REGISTERS[info.b] if info.b is not None else "",
        "rp0": PUSH_PAIRS[info.a] if info.a is not None and 0 <= info.a < len(PUSH_PAIRS) else "",
        "rpb": "B" if info.a == 0 else "D",
        "d8": f"{b1:02X}",
        "d16": f"{word:04X}",
        "a16": f"{word:04X}",
        "port": f"{b1:02X}",
        "rst": str(info.a if info.a is not None else 0),
    }
    # LXI / DAD / INX / DCX use the normal pair table, not PSW.
    if info.mnemonic in {"LXI", "DAD", "INX", "DCX"} and info.a is not None:
        values["rp0"] = ["B", "D", "H", "SP"][info.a]
    return f"{info.mnemonic} {info.fmt.format(**values)}".strip()


def fetch_bytes(memory, address: int):
    """Fetch the bytes of the instruction at address from memory."""
    address &= 0xFFFF
    info = OPCODES.get(memory.read(address))
    size = info.size if info else 1
    return [memory.read((address + i) & 0xFFFF) for i in range(size)]


def disassemble_one(memory, address: int):
    """Return (text, size, info) for the instruction at address."""
    address &= 0xFFFF
    opcode = memory.read(address)
    info = OPCODES.get(opcode)
    if info is None:
        return f"DB {opcode:02X}H ; undocumented", 1, None
    data = fetch_bytes(memory, address)
    return format_instruction(info, data), info.size, info
