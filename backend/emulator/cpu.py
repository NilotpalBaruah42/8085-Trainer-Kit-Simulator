"""Intel 8085 CPU emulator.

All instruction execution, register changes, flag calculations, stack
operations and memory accesses happen here in Python.
"""

from dataclasses import dataclass, field
import time

from .decoder import OPCODES, format_instruction
from .memory import Memory
from .registers import Registers


class IllegalInstruction(Exception):
    """Raised when the CPU fetches an undocumented 8085 opcode."""

    def __init__(self, opcode: int, address: int):
        self.opcode = opcode
        self.address = address
        super().__init__(f"Illegal opcode {opcode:02X}H at {address:04X}H")


@dataclass
class StepResult:
    address: int
    opcode: int
    data: list
    mnemonic: str
    cycles: int
    halted: bool


@dataclass
class RunResult:
    reason: str
    steps: int
    cycles: int
    last_pc: int
    message: str = ""


CONDITIONS = {
    "NZ": lambda f: not f.zero,
    "Z": lambda f: f.zero,
    "NC": lambda f: not f.cy,
    "C": lambda f: f.cy,
    "PO": lambda f: not f.parity,
    "PE": lambda f: f.parity,
    "P": lambda f: not f.sign,
    "M": lambda f: f.sign,
}

CONDITION_BY_LOW = {0: "NZ", 1: "Z", 2: "NC", 3: "C", 4: "PO", 5: "PE", 6: "P", 7: "M"}

ALU_IMMEDIATE = {
    0xC6: "ADD", 0xCE: "ADC", 0xD6: "SUB", 0xDE: "SBB",
    0xE6: "ANA", 0xEE: "XRA", 0xF6: "ORA", 0xFE: "CMP",
}


class CPU:
    """A genuine interpreter of the documented Intel 8085 instruction set."""

    def __init__(self, memory: Memory | None = None):
        self.mem = memory if memory is not None else Memory()
        self.regs = Registers()
        self.halted = False
        self.cycles = 0
        self.instructions = 0
        self.last_instruction = "--"
        self.last_pc = 0
        self.io_ports: dict[int, int] = {}
        self.ien = False
        self._ei_pending = False
        self.interrupt_mask = 0  # SIM bits 0..2: RST7.5, RST6.5, RST5.5
        self.sid = 0
        self.sod = False
        self.pending = {"TRAP": False, "RST7.5": False, "RST6.5": False,
                        "RST5.5": False, "INTR": False}
        self.interrupt_count = 0
        self._raw: list[int] = []

    # ------------------------------------------------------------------
    # Lifecycle and state
    # ------------------------------------------------------------------
    def reset(self) -> None:
        """Hardware reset: registers return to their reset state."""
        self.regs.reset()
        self.halted = False
        self.cycles = 0
        self.instructions = 0
        self.last_instruction = "--"
        self.last_pc = 0
        self.ien = False
        self._ei_pending = False
        self.interrupt_mask = 0
        self.sod = False
        for name in self.pending:
            self.pending[name] = False
        self.interrupt_count = 0

    def state_dict(self) -> dict:
        regs = self.regs.to_dict()
        return {
            "registers": regs,
            "halted": self.halted,
            "cycles": self.cycles,
            "instructions": self.instructions,
            "last_instruction": self.last_instruction,
            "last_pc": self.last_pc,
            "ien": self.ien,
            "interrupt_mask": self.interrupt_mask,
            "sod": int(self.sod),
            "interrupts": dict(self.pending),
            "interrupt_count": self.interrupt_count,
        }

    # ------------------------------------------------------------------
    # Interrupts
    # ------------------------------------------------------------------
    def request_interrupt(self, name: str, value: bool = True) -> None:
        key = name.upper()
        if key not in self.pending:
            raise ValueError(f"Unknown interrupt source: {name}")
        self.pending[key] = bool(value)

    def _service_pending_interrupt(self):
        p = self.pending
        source = None
        vector = 0
        if p["TRAP"]:
            source, vector = "TRAP", 0x0024
        elif self.ien and p["RST7.5"] and not (self.interrupt_mask & 0x01):
            source, vector = "RST7.5", 0x003C
        elif self.ien and p["RST6.5"] and not (self.interrupt_mask & 0x02):
            source, vector = "RST6.5", 0x0034
        elif self.ien and p["RST5.5"] and not (self.interrupt_mask & 0x04):
            source, vector = "RST5.5", 0x002C
        elif self.ien and p["INTR"]:
            # INTR is acknowledged by an externally supplied RST 5.5 opcode.
            source, vector = "INTR", 0x002C
        if source is None:
            return None
        self._push16(self.regs.pc)
        self.regs.pc = vector
        self.ien = False
        self._ei_pending = False
        self.pending[source] = False
        self.interrupt_count += 1
        self.last_instruction = f"INTERRUPT {source}"
        return source

    def _rim(self) -> None:
        a = 0
        if self.pending["INTR"]:
            a |= 0x01
        if self.ien:
            a |= 0x02
        if self.pending["RST5.5"]:
            a |= 0x04
        if self.pending["RST6.5"]:
            a |= 0x08
        if self.pending["RST7.5"]:
            a |= 0x10
        if self.sid:
            a |= 0x20
        self.regs.a = a

    def _sim(self) -> None:
        a = self.regs.a
        self.interrupt_mask = a & 0x07
        if a & 0x10:  # reset RST 7.5 pending latch
            self.pending["RST7.5"] = False
        self.sod = bool(a & 0x40)

    # ------------------------------------------------------------------
    # Bus and register helpers
    # ------------------------------------------------------------------
    def fetch(self) -> int:
        value = self.mem.read(self.regs.pc)
        self.regs.pc = (self.regs.pc + 1) & 0xFFFF
        self._raw.append(value)
        return value

    def fetch16(self) -> int:
        low = self.fetch()
        high = self.fetch()
        return low | (high << 8)

    def read_r(self, code: int) -> int:
        if code == 6:
            return self.mem.read(self.regs.hl)
        return self.regs.get8("bcdehlma"[code])

    def write_r(self, code: int, value: int) -> None:
        value &= 0xFF
        if code == 6:
            self.mem.write(self.regs.hl, value)
        else:
            self.regs.set8("bcdehlma"[code], value)

    def _push16(self, value: int) -> None:
        value &= 0xFFFF
        self.regs.sp = (self.regs.sp - 2) & 0xFFFF
        self.mem.write16(self.regs.sp, value)

    def _pop16(self) -> int:
        value = self.mem.read16(self.regs.sp)
        self.regs.sp = (self.regs.sp + 2) & 0xFFFF
        return value

    # ------------------------------------------------------------------
    # ALU helpers
    # ------------------------------------------------------------------
    def _add(self, value: int, carry_in: int = 0) -> None:
        a = self.regs.a
        total = a + value + carry_in
        ac = ((a & 0x0F) + (value & 0x0F) + carry_in) > 0x0F
        self.regs.a = total & 0xFF
        self.regs.flags.set_arithmetic(self.regs.a, total > 0xFF, ac)

    def _subtract(self, value: int, borrow_in: int = 0, store: bool = True) -> None:
        a = self.regs.a
        total = a - value - borrow_in
        ac = (a & 0x0F) < ((value & 0x0F) + borrow_in)
        result = total & 0xFF
        self.regs.flags.set_arithmetic(result, total < 0, ac)
        if store:
            self.regs.a = result

    def _alu(self, name: str, value: int) -> None:
        flags = self.regs.flags
        value &= 0xFF
        if name == "ADD":
            self._add(value)
        elif name == "ADC":
            self._add(value, 1 if flags.cy else 0)
        elif name == "SUB":
            self._subtract(value)
        elif name == "SBB":
            self._subtract(value, 1 if flags.cy else 0)
        elif name == "CMP":
            self._subtract(value, store=False)
        elif name == "ANA":
            self.regs.a &= value
            flags.set_szp(self.regs.a)
            flags.ac = True       # 8085 ANA always sets AC
            flags.cy = False
        elif name == "XRA":
            self.regs.a ^= value
            flags.set_szp(self.regs.a)
            flags.ac = False
            flags.cy = False
        elif name == "ORA":
            self.regs.a |= value
            flags.set_szp(self.regs.a)
            flags.ac = False
            flags.cy = False
        else:  # pragma: no cover - guard for table typos
            raise RuntimeError(f"Unknown ALU operation {name}")

    def _inr(self, code: int) -> None:
        value = self.read_r(code)
        result = (value + 1) & 0xFF
        self.write_r(code, result)
        self.regs.flags.set_szp_ac(result, (value & 0x0F) == 0x0F)

    def _dcr(self, code: int) -> None:
        value = self.read_r(code)
        result = (value - 1) & 0xFF
        self.write_r(code, result)
        self.regs.flags.set_szp_ac(result, (value & 0x0F) == 0x00)

    def _daa(self) -> None:
        flags = self.regs.flags
        a = self.regs.a
        correction = 0
        carry = flags.cy
        if (a & 0x0F) > 0x09 or flags.ac:
            correction |= 0x06
        if a > 0x99 or carry:
            correction |= 0x60
            carry = True
        result = (a + correction) & 0xFF
        new_ac = ((a & 0x0F) + (correction & 0x0F)) > 0x0F
        self.regs.a = result
        flags.set_szp(result)
        flags.ac = new_ac
        flags.cy = carry

    # ------------------------------------------------------------------
    # Execution
    # ------------------------------------------------------------------
    def step(self) -> StepResult:
        """Execute one instruction (or accept one pending interrupt)."""
        if self.halted:
            return StepResult(self.regs.pc, 0x76, [0x76], "HLT (halted)", 0, True)

        enable_after = self._ei_pending
        self._ei_pending = False

        start_pc = self.regs.pc
        source = self._service_pending_interrupt()
        if source is not None:
            if enable_after:
                self.ien = True
            return StepResult(start_pc, 0, [], f"INTERRUPT {source}", 12, False)

        opcode = self.fetch()
        info = OPCODES.get(opcode)
        if info is None:
            self.regs.pc = start_pc  # leave PC on the offending opcode
            raise IllegalInstruction(opcode, start_pc)

        self.last_pc = start_pc
        not_taken = bool(self._execute(opcode, info))
        cycles = info.cycles_not_taken if (not_taken and info.cycles_not_taken is not None) else info.cycles
        self.cycles += cycles
        self.instructions += 1
        data = list(self._raw[:info.size])
        self.last_instruction = format_instruction(info, data)
        result = StepResult(start_pc, opcode, data, self.last_instruction, cycles, self.halted)

        if enable_after:
            self.ien = True
        return result

    def run(self, max_steps: int = 1_000_000, max_seconds: float = 2.0) -> RunResult:
        """Run until HLT, an error, or a safety limit."""
        if self.halted:
            return RunResult("halted", 0, 0, self.regs.pc, "CPU is already halted")
        started = time.perf_counter()
        steps = 0
        start_cycles = self.cycles
        while steps < max_steps:
            try:
                result = self.step()
            except IllegalInstruction as exc:
                return RunResult("illegal", steps, self.cycles - start_cycles,
                                 exc.address, str(exc))
            steps += 1
            if result.halted:
                return RunResult("halted", steps, self.cycles - start_cycles,
                                 result.address, "Program halted (HLT)")
            if (steps & 0x7FF) == 0 and (time.perf_counter() - started) > max_seconds:
                return RunResult("timeout", steps, self.cycles - start_cycles,
                                 self.regs.pc, f"Stopped after {steps} instructions (time limit)")
        return RunResult("limit", steps, self.cycles - start_cycles,
                         self.regs.pc, f"Stopped after {steps} instructions (step limit)")

    # === EXECUTION HANDLERS ===
    def _execute(self, op: int, info) -> bool:
        """Execute one decoded opcode. Return True if a branch was not taken."""
        mn = info.mnemonic
        regs = self.regs
        flags = regs.flags

        if mn == "NOP":
            return False
        if mn == "HLT":
            self.halted = True
            return False
        if mn == "MOV":
            value = self.read_r(info.b)
            self.write_r(info.a, value)
            return False
        if mn == "MVI":
            self.write_r(info.a, self.fetch())
            return False
        if mn == "LXI":
            regs.set_pair(["BC", "DE", "HL", "SP"][info.a], self.fetch16())
            return False
        if mn == "STAX":
            self.mem.write(regs.bc if info.a == 0 else regs.de, regs.a)
            return False
        if mn == "LDAX":
            regs.a = self.mem.read(regs.bc if info.a == 0 else regs.de)
            return False
        if mn == "SHLD":
            self.mem.write16(self.fetch16(), regs.hl)
            return False
        if mn == "LHLD":
            regs.hl = self.mem.read16(self.fetch16())
            return False
        if mn == "STA":
            self.mem.write(self.fetch16(), regs.a)
            return False
        if mn == "LDA":
            regs.a = self.mem.read(self.fetch16())
            return False
        if mn == "INX" or mn == "DCX":
            pair = ["BC", "DE", "HL", "SP"][info.a]
            delta = 1 if mn == "INX" else -1
            regs.set_pair(pair, (regs.get_pair(pair) + delta) & 0xFFFF)
            return False
        if mn == "INR":
            self._inr(info.a)
            return False
        if mn == "DCR":
            self._dcr(info.a)
            return False
        if mn == "DAD":
            total = regs.hl + regs.get_pair(["BC", "DE", "HL", "SP"][info.a])
            flags.cy = total > 0xFFFF
            regs.hl = total & 0xFFFF
            return False
        if mn == "RLC":
            bit = (regs.a >> 7) & 1
            regs.a = ((regs.a << 1) | bit) & 0xFF
            flags.cy = bool(bit)
            return False
        if mn == "RRC":
            bit = regs.a & 1
            regs.a = (regs.a >> 1) | (bit << 7)
            flags.cy = bool(bit)
            return False
        if mn == "RAL":
            old_carry = 1 if flags.cy else 0
            flags.cy = bool(regs.a & 0x80)
            regs.a = ((regs.a << 1) | old_carry) & 0xFF
            return False
        if mn == "RAR":
            old_carry = 1 if flags.cy else 0
            flags.cy = bool(regs.a & 0x01)
            regs.a = (regs.a >> 1) | (old_carry << 7)
            return False
        if mn == "DAA":
            self._daa()
            return False
        if mn == "RIM":
            self._rim()
            return False
        if mn == "SIM":
            self._sim()
            return False
        if mn == "CMA":
            regs.a = (~regs.a) & 0xFF
            return False
        if mn == "STC":
            flags.cy = True
            return False
        if mn == "CMC":
            flags.cy = not flags.cy
            return False
        if mn in ("ADD", "ADC", "SUB", "SBB", "ANA", "XRA", "ORA", "CMP"):
            self._alu(mn, self.read_r(info.a))
            return False
        if op in ALU_IMMEDIATE:
            self._alu(ALU_IMMEDIATE[op], self.fetch())
            return False
        if mn == "JMP":
            regs.pc = self.fetch16()
            return False
        if mn == "JNZ" or mn == "JZ" or mn == "JNC" or mn == "JC" or \
                mn == "JPO" or mn == "JPE" or mn == "JP" or mn == "JM":
            target = self.fetch16()
            if CONDITIONS[mn[1:]](flags):
                regs.pc = target
                return False
            return True
        if mn == "CALL":
            target = self.fetch16()
            self._push16(regs.pc)
            regs.pc = target
            return False
        if mn == "CNZ" or mn == "CZ" or mn == "CNC" or mn == "CC" or \
                mn == "CPO" or mn == "CPE" or mn == "CP" or mn == "CM":
            target = self.fetch16()
            if CONDITIONS[mn[1:]](flags):
                self._push16(regs.pc)
                regs.pc = target
                return False
            return True
        if mn == "RET":
            regs.pc = self._pop16()
            return False
        if mn == "RNZ" or mn == "RZ" or mn == "RNC" or mn == "RC" or \
                mn == "RPO" or mn == "RPE" or mn == "RP" or mn == "RM":
            if CONDITIONS[mn[1:]](flags):
                regs.pc = self._pop16()
                return False
            return True
        if mn == "RST":
            self._push16(regs.pc)
            regs.pc = info.a * 8
            return False
        if mn == "PUSH":
            self._push16(regs.get_pair(["BC", "DE", "HL", "PSW"][info.a]))
            return False
        if mn == "POP":
            regs.set_pair(["BC", "DE", "HL", "PSW"][info.a], self._pop16())
            return False
        if mn == "XTHL":
            low = self.mem.read(regs.sp)
            high = self.mem.read((regs.sp + 1) & 0xFFFF)
            self.mem.write(regs.sp, regs.l)
            self.mem.write((regs.sp + 1) & 0xFFFF, regs.h)
            regs.l, regs.h = low, high
            return False
        if mn == "PCHL":
            regs.pc = regs.hl
            return False
        if mn == "XCHG":
            regs.hl, regs.de = regs.de, regs.hl
            return False
        if mn == "SPHL":
            regs.sp = regs.hl
            return False
        if mn == "IN":
            port = self.fetch()
            regs.a = self.io_ports.get(port, 0xFF) & 0xFF
            return False
        if mn == "OUT":
            port = self.fetch()
            self.io_ports[port] = regs.a
            return False
        if mn == "EI":
            self._ei_pending = True
            return False
        if mn == "DI":
            self.ien = False
            self._ei_pending = False
            return False
        raise RuntimeError(f"Unhandled documented instruction {mn} ({op:02X}H)")
