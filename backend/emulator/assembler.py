"""Two-pass assembler for the documented Intel 8085 instruction set.

Supported syntax:
    LABEL:  MNEMONIC operand, operand   ; comment
    NAME    EQU 1234H
            ORG 2000H
            DB 49H, 56H, 'OK'
            DW 2050H
            DS 4
            END
Numbers may be written as 12H, 0x12, 1010B, 17O/Q or decimal.
"""

from dataclasses import dataclass, field
import re

REG_CODES = {"B": 0, "C": 1, "D": 2, "E": 3, "H": 4, "L": 5, "M": 6, "A": 7}
PAIR_CODES = {"BC": 0, "B": 0, "DE": 1, "D": 1, "HL": 2, "H": 2, "SP": 3}
PUSH_CODES = {"BC": 0, "B": 0, "DE": 1, "D": 1, "HL": 2, "H": 2, "PSW": 3}
ALU_BASE = {"ADD": 0x80, "ADC": 0x88, "SUB": 0x90, "SBB": 0x98,
            "ANA": 0xA0, "XRA": 0xA8, "ORA": 0xB0, "CMP": 0xB8}
IMMEDIATE_ALU = {"ADI": 0xC6, "ACI": 0xCE, "SUI": 0xD6, "SBI": 0xDE,
                 "ANI": 0xE6, "XRI": 0xEE, "ORI": 0xF6, "CPI": 0xFE}
JUMPS = {"JNZ": 0xC2, "JZ": 0xCA, "JNC": 0xD2, "JC": 0xDA,
         "JPO": 0xE2, "JPE": 0xEA, "JP": 0xF2, "JM": 0xFA}
CALLS = {"CNZ": 0xC4, "CZ": 0xCC, "CNC": 0xD4, "CC": 0xDC,
         "CPO": 0xE4, "CPE": 0xEC, "CP": 0xF4, "CM": 0xFC}
RETURNS = {"RNZ": 0xC0, "RZ": 0xC8, "RNC": 0xD0, "RC": 0xD8,
           "RPO": 0xE0, "RPE": 0xE8, "RP": 0xF0, "RM": 0xF8}
FIXED = {
    "NOP": 0x00, "RLC": 0x07, "RRC": 0x0F, "RAL": 0x17, "RAR": 0x1F,
    "RIM": 0x20, "DAA": 0x27, "CMA": 0x2F, "SIM": 0x30, "STC": 0x37,
    "CMC": 0x3F, "HLT": 0x76, "XTHL": 0xE3, "PCHL": 0xE9, "XCHG": 0xEB,
    "DI": 0xF3, "SPHL": 0xF9, "EI": 0xFB, "RET": 0xC9,
}
ONE_BYTE_ADDRESS = {"LDA": 0x3A, "STA": 0x32, "LHLD": 0x2A, "SHLD": 0x22}
MNEMONICS = set(FIXED) | set(ALU_BASE) | set(IMMEDIATE_ALU) | set(JUMPS) | set(CALLS) | set(RETURNS) | set(ONE_BYTE_ADDRESS) | {
    "MOV", "MVI", "LXI", "STAX", "LDAX", "INX", "DCX", "DAD", "INR", "DCR",
    "PUSH", "POP",     "RST", "IN", "OUT", "JMP", "CALL",
}
DIRECTIVES = {"ORG", "DB", "DW", "DS", "EQU", "END"}
IMMEDIATE8 = {"MVI", "ADI", "ACI", "SUI", "SBI", "ANI", "XRI", "ORI", "CPI", "IN", "OUT"}
ADDRESS16 = {"LXI", "JMP", "CALL", "LDA", "STA", "LHLD", "SHLD"} | set(JUMPS) | set(CALLS)

LABEL_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")


class AssemblyError(Exception):
    pass


@dataclass
class AssemblyResult:
    ok: bool
    code: dict = field(default_factory=dict)
    listing: list = field(default_factory=list)
    errors: list = field(default_factory=list)
    start: int = 0x2000
    end: int = 0x2000
    symbols: dict = field(default_factory=dict)

    def to_dict(self) -> dict:
        return {
            "ok": self.ok,
            "errors": self.errors,
            "start": self.start,
            "end": self.end,
            "size": len(self.code),
            "listing": self.listing,
            "symbols": {k: v for k, v in self.symbols.items()},
        }


def split_operands(text: str) -> list:
    """Split comma-separated operands while respecting quotes."""
    if not text.strip():
        return []
    parts, current, quote = [], [], None
    for ch in text:
        if quote:
            current.append(ch)
            if ch == quote:
                quote = None
        elif ch in ("'", '"'):
            quote = ch
            current.append(ch)
        elif ch == ",":
            parts.append("".join(current).strip())
            current = []
        else:
            current.append(ch)
    parts.append("".join(current).strip())
    return parts


def parse_string(token: str):
    token = token.strip()
    if len(token) >= 2 and token[0] == token[-1] and token[0] in ("'", '"'):
        body = token[1:-1]
        out = []
        i = 0
        while i < len(body):
            if body[i] == "\\" and i + 1 < len(body):
                i += 1
                escapes = {"n": 10, "r": 13, "t": 9, "0": 0}
                out.append(escapes.get(body[i], ord(body[i])))
            else:
                out.append(ord(body[i]))
            i += 1
        return out
    return None


def number(token: str, symbols: dict, allow_negative: bool = False) -> int:
    text = token.strip()
    if not text:
        raise AssemblyError("Missing operand")
    if text[0] in ("'", '"'):
        chars = parse_string(text)
        if chars is None or len(chars) != 1:
            raise AssemblyError(f"Expected one character, got {token}")
        return chars[0]
    key = text.upper()
    if key in symbols:
        return symbols[key]
    if re.fullmatch(r"[0-9A-Fa-f]+[Hh]", text):
        return int(text[:-1], 16)
    if re.fullmatch(r"0[xX][0-9A-Fa-f]+", text):
        return int(text, 16)
    if re.fullmatch(r"[01]+[Bb]", text):
        return int(text[:-1], 2)
    if re.fullmatch(r"[0-7]+[OoQq]", text):
        return int(text[:-1], 8)
    if re.fullmatch(r"-?\d+", text):
        value = int(text, 10)
        if value < 0 and not allow_negative:
            raise AssemblyError(f"Negative value not allowed: {token}")
        return value
    raise AssemblyError(f"Unknown operand or undefined label: {token}")


def parse_number(token: str, symbols: dict, allow_negative: bool = False) -> int:
    return number(token, symbols, allow_negative)


def _strip_comment(line: str) -> str:
    quote = None
    for i, ch in enumerate(line):
        if quote:
            if ch == quote:
                quote = None
        elif ch in ("'", '"'):
            quote = ch
        elif ch == ";":
            return line[:i]
    return line


def _extract_label(text: str):
    """Return (label or None, rest). Supports LABEL: and LABEL MNEMONIC."""
    if ":" in text:
        first, rest = text.split(":", 1)
        candidate = first.strip()
        if LABEL_RE.match(candidate) and " " not in candidate:
            return candidate, rest.strip()
    tokens = text.split(None, 1)
    if len(tokens) == 2 and LABEL_RE.match(tokens[0]) and \
            tokens[0].upper() not in MNEMONICS and tokens[0].upper() not in DIRECTIVES:
        second_word = tokens[1].split(None, 1)[0].upper()
        if second_word in MNEMONICS or second_word in DIRECTIVES:
            return tokens[0], tokens[1].strip()
    return None, text


def _mnemonic_size(mnemonic: str, operands: list) -> int:
    if mnemonic in ADDRESS16:
        return 3
    if mnemonic in IMMEDIATE8:
        return 2
    return 1


def _directive_data_size(name: str, operand_text: str) -> int:
    if name == "DB":
        total = 0
        for item in split_operands(operand_text):
            chars = parse_string(item)
            total += len(chars) if chars is not None else 1
        return total
    if name == "DW":
        return 2 * len(split_operands(operand_text))
    return 0


# === ENCODER ===
def _reg_code(token: str, allow_m: bool = True) -> int:
    name = token.strip().upper()
    if name not in REG_CODES or (not allow_m and name == "M"):
        raise AssemblyError(f"Expected a register, got '{token}'")
    return REG_CODES[name]


def _pair_code(token: str, table: dict, what: str = "register pair") -> int:
    name = token.strip().upper()
    if name not in table:
        raise AssemblyError(f"Expected a {what}, got '{token}'")
    return table[name]


def _check_ops(mnemonic: str, ops: list, count: int) -> None:
    if len(ops) != count:
        raise AssemblyError(f"{mnemonic} expects {count} operand(s), got {len(ops)}")


def _imm8(token: str, symbols: dict) -> int:
    value = number(token, symbols)
    if not 0 <= value <= 0xFF:
        raise AssemblyError(f"8-bit value out of range: {token}")
    return value


def _imm16(token: str, symbols: dict) -> int:
    value = number(token, symbols)
    if not 0 <= value <= 0xFFFF:
        raise AssemblyError(f"16-bit value out of range: {token}")
    return value


def encode_instruction(mnemonic: str, operand_text: str, symbols: dict, addr: int) -> list:
    """Encode one 8085 instruction into machine-code bytes."""
    mnemonic = mnemonic.upper()
    ops = split_operands(operand_text)

    if mnemonic in FIXED:
        _check_ops(mnemonic, ops, 0)
        return [FIXED[mnemonic]]
    if mnemonic in RETURNS:
        _check_ops(mnemonic, ops, 0)
        return [RETURNS[mnemonic]]

    if mnemonic == "MOV":
        _check_ops(mnemonic, ops, 2)
        dst, src = _reg_code(ops[0]), _reg_code(ops[1])
        if dst == 6 and src == 6:
            raise AssemblyError("MOV M,M is not a valid 8085 instruction")
        return [0x40 | (dst << 3) | src]
    if mnemonic == "MVI":
        _check_ops(mnemonic, ops, 2)
        reg = _reg_code(ops[0])
        return [0x06 | (reg << 3), _imm8(ops[1], symbols)]
    if mnemonic == "LXI":
        _check_ops(mnemonic, ops, 2)
        pair = _pair_code(ops[0], PAIR_CODES)
        value = _imm16(ops[1], symbols)
        return [0x01 | (pair << 4), value & 0xFF, value >> 8]
    if mnemonic == "STAX" or mnemonic == "LDAX":
        _check_ops(mnemonic, ops, 1)
        name = ops[0].upper()
        if name not in ("B", "D"):
            raise AssemblyError(f"{mnemonic} accepts only B or D")
        base = 0x02 if mnemonic == "STAX" else 0x0A
        return [base | (0 if name == "B" else 0x10)]
    if mnemonic in ("INX", "DCX", "DAD"):
        _check_ops(mnemonic, ops, 1)
        pair = _pair_code(ops[0], PAIR_CODES)
        base = {"INX": 0x03, "DCX": 0x0B, "DAD": 0x09}[mnemonic]
        return [base | (pair << 4)]
    if mnemonic in ("INR", "DCR"):
        _check_ops(mnemonic, ops, 1)
        reg = _reg_code(ops[0])
        return [(0x04 if mnemonic == "INR" else 0x05) | (reg << 3)]
    if mnemonic in ("PUSH", "POP"):
        _check_ops(mnemonic, ops, 1)
        pair = _pair_code(ops[0], PUSH_CODES, "register pair")
        return [(0xC5 if mnemonic == "PUSH" else 0xC1) | (pair << 4)]
    if mnemonic in ALU_BASE:
        _check_ops(mnemonic, ops, 1)
        return [ALU_BASE[mnemonic] | _reg_code(ops[0])]
    if mnemonic in IMMEDIATE_ALU:
        _check_ops(mnemonic, ops, 1)
        return [IMMEDIATE_ALU[mnemonic], _imm8(ops[0], symbols)]
    if mnemonic in JUMPS or mnemonic == "JMP":
        _check_ops(mnemonic, ops, 1)
        value = _imm16(ops[0], symbols)
        return [JUMPS.get(mnemonic, 0xC3), value & 0xFF, value >> 8]
    if mnemonic in CALLS or mnemonic == "CALL":
        _check_ops(mnemonic, ops, 1)
        value = _imm16(ops[0], symbols)
        return [CALLS.get(mnemonic, 0xCD), value & 0xFF, value >> 8]
    if mnemonic in ONE_BYTE_ADDRESS:
        _check_ops(mnemonic, ops, 1)
        value = _imm16(ops[0], symbols)
        return [ONE_BYTE_ADDRESS[mnemonic], value & 0xFF, value >> 8]
    if mnemonic == "RST":
        _check_ops(mnemonic, ops, 1)
        value = number(ops[0], symbols)
        if not 0 <= value <= 7:
            raise AssemblyError("RST vector must be 0 to 7")
        return [0xC7 | (value << 3)]
    if mnemonic in ("IN", "OUT"):
        _check_ops(mnemonic, ops, 1)
        return [0xDB if mnemonic == "IN" else 0xD3, _imm8(ops[0], symbols)]
    raise AssemblyError(f"Unknown instruction: {mnemonic}")


def _encode_data(name: str, operand_text: str, symbols: dict) -> list:
    result = []
    if name == "DB":
        for item in split_operands(operand_text):
            chars = parse_string(item)
            if chars is not None:
                if not item or item[0] not in ("'", '"'):
                    raise AssemblyError(f"Invalid string: {item}")
                result.extend(c & 0xFF for c in chars)
            else:
                value = number(item, symbols, allow_negative=True)
                if not -128 <= value <= 0xFF:
                    raise AssemblyError(f"Byte value out of range: {item}")
                result.append(value & 0xFF)
    elif name == "DW":
        for item in split_operands(operand_text):
            value = number(item, symbols)
            if not 0 <= value <= 0xFFFF:
                raise AssemblyError(f"Word value out of range: {item}")
            result.extend([value & 0xFF, (value >> 8) & 0xFF])
    return result


def assemble(source: str, default_origin: int = 0x2000) -> AssemblyResult:
    """Assemble 8085 source text. Returns code, listing and diagnostics."""
    errors: list[str] = []
    symbols: dict[str, int] = {}
    items: list[dict] = []
    pc = default_origin
    start = None
    origin_seen = False

    def define_label(label, value, line_no):
        key = label.upper()
        if key in symbols:
            errors.append(f"Line {line_no}: duplicate label '{label}'")
        else:
            symbols[key] = value & 0xFFFF

    for line_no, raw in enumerate(source.splitlines(), 1):
        text = _strip_comment(raw).strip()
        if not text:
            continue
        try:
            label, rest = _extract_label(text)
            if not rest:
                if label:
                    define_label(label, pc, line_no)
                continue
            parts = rest.split(None, 1)
            mnemonic = parts[0].upper()
            operand_text = parts[1].strip() if len(parts) > 1 else ""

            if mnemonic == "EQU":
                if not label:
                    raise AssemblyError("EQU needs a label before it")
                define_label(label, number(operand_text, symbols), line_no)
                continue
            if mnemonic == "ORG":
                value = number(operand_text, symbols)
                if not 0 <= value <= 0xFFFF:
                    raise AssemblyError("ORG address out of range")
                pc = value
                if not origin_seen:
                    start = value
                    origin_seen = True
                if label:
                    define_label(label, pc, line_no)
                continue
            if label:
                define_label(label, pc, line_no)
            if mnemonic == "END":
                break
            if mnemonic == "DS":
                count = number(operand_text, symbols)
                if count < 0:
                    raise AssemblyError("DS count cannot be negative")
                if pc + count > 0x10000:
                    raise AssemblyError("Program crosses the 64 KB address space")
                items.append({"kind": "ds", "addr": pc, "size": count, "text": text, "line": line_no})
                pc += count
                continue
            if mnemonic in ("DB", "DW"):
                size = _directive_data_size(mnemonic, operand_text)
                if pc + size > 0x10000:
                    raise AssemblyError("Data crosses the 64 KB address space")
                items.append({"kind": "data", "name": mnemonic, "operands": operand_text,
                              "addr": pc, "size": size, "text": text, "line": line_no})
                pc += size
                continue
            if mnemonic not in MNEMONICS:
                raise AssemblyError(f"Unknown instruction or directive '{parts[0]}'")
            size = _mnemonic_size(mnemonic, split_operands(operand_text))
            if pc + size > 0x10000:
                raise AssemblyError("Instruction crosses the 64 KB address space")
            items.append({"kind": "instr", "mnemonic": mnemonic, "operands": operand_text,
                          "addr": pc, "size": size, "text": text, "line": line_no})
            pc += size
        except AssemblyError as exc:
            errors.append(f"Line {line_no}: {exc}")

    if start is None:
        start = default_origin
    if errors:
        return AssemblyResult(False, errors=errors, start=start, end=start, symbols=dict(symbols))

    code: dict[int, int] = {}
    listing: list[dict] = []
    try:
        for item in items:
            addr = item["addr"]
            if item["kind"] == "instr":
                data = encode_instruction(item["mnemonic"], item["operands"], symbols, addr)
            elif item["kind"] == "data":
                data = _encode_data(item["name"], item["operands"], symbols)
            elif item["kind"] == "ds":
                data = [0] * item["size"]
            else:  # pragma: no cover
                data = []
            if len(data) != item["size"]:
                raise AssemblyError("Internal size mismatch")
            if addr + len(data) > 0x10000:
                raise AssemblyError("Code crosses the 64 KB address space")
            for offset, byte in enumerate(data):
                code[(addr + offset) & 0xFFFF] = byte & 0xFF
            listing.append({"line": item["line"], "address": addr, "bytes": data, "text": item["text"]})
    except AssemblyError as exc:
        errors.append(str(exc))
        return AssemblyResult(False, errors=errors, start=start, end=start, symbols=dict(symbols))

    end = max(code) if code else start
    return AssemblyResult(True, code=code, listing=listing, errors=[], start=start, end=end, symbols=dict(symbols))
