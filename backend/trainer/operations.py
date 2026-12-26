"""Trainer-kit monitor and operating logic.

This module is deliberately separate from the CPU.  It implements the
keypad-driven monitor (EXMEM, GO, SI, EXREG, FILL and the block commands) on
top of the Python 8085 emulator.

Verified from common lab-manual procedures for this keypad family:
    RESET -> EXMEM -> address -> NEXT -> data -> NEXT ...
    RESET -> GO -> address -> FILL
    EXREG / SI / PRE / NEXT as described below.
Less certain monitor commands are isolated in CMD_SPECS and the command
handlers so that they can be changed without touching the CPU.
"""

import time

from ..emulator.assembler import assemble
from ..emulator.cpu import CPU, IllegalInstruction
from ..emulator.decoder import disassemble_one
from ..emulator.memory import Memory
from . import display as display_model
from .display import TrainerDisplay
from .keypad import HEX_DIGITS, KEYS, operation_for

PROMPT_CHARS = "   C08"
MEMORY_ROWS = 32
ROW_BYTES = 8
MAX_VIEW_BASE = 0x10000 - MEMORY_ROWS * ROW_BYTES  # 0xFF00
CLOCK_OPTIONS = [500_000, 1_000_000, 2_000_000, 3_072_000, 6_144_000]

REG_ORDER = ["A", "B", "C", "D", "E", "H", "L", "F", "PC", "SP", "I"]
REG_WIDTH = {"PC": 4, "SP": 4}
# Shift + register identifier printed on the hex keys, valid in EXREG mode.
EXREG_ALIASES = {
    "8": "H", "9": "L", "4": "PC", "5": "PC", "6": "SP", "7": "SP",
    "3": "I",
}

# Fixed-field monitor commands.  Each field is (name, number of hex digits).
# Commands whose last field is a byte count also collect that many data bytes.
CMD_SPECS = {
    "fill": [("start", 4), ("end", 4), ("value", 2)],
    "rel": [("start", 4), ("end", 4), ("dest", 4)],
    "bm": [("start", 4), ("end", 4), ("dest", 4)],
    "memc": [("start", 4), ("end", 4), ("dest", 4)],
    "ins": [("start", 4), ("end", 4), ("at", 4), ("count", 2)],
    "insd": [("start", 4), ("end", 4), ("at", 4), ("count", 2)],
    "del": [("start", 4), ("end", 4), ("del_start", 4), ("del_end", 4)],
    "deld": [("start", 4), ("end", 4), ("del_start", 4), ("del_end", 4)],
    "strng": [("start", 4), ("end", 4), ("count", 2)],
}
BYTE_COMMANDS = {"ins", "insd", "strng"}

STATE_LABELS = {
    "ready": "Monitor",
    "exmem_addr": "Examine Memory",
    "exmem": "Examine Memory",
    "go_addr": "GO",
    "go_ready": "GO",
    "si_addr": "Single Step",
    "step": "Single Step",
    "exreg": "Examine Registers",
    "cmd": "Monitor Command",
    "bytes": "Data Entry",
    "halted": "Halted",
    "stopped": "Monitor",
}

RUN_STEP_LIMIT = 1_000_000
RUN_TIME_LIMIT = 2.0


class Trainer:
    """The physical trainer kit monitor plus its hardware state."""

    def __init__(self, cpu: CPU | None = None, memory: Memory | None = None, clock_hz: int = 2_000_000):
        if cpu is None:
            cpu = CPU(memory if memory is not None else Memory())
        self.cpu = cpu
        self.memory = cpu.mem
        self.display = TrainerDisplay()
        self.clock_hz = clock_hz
        self.state = "ready"
        self.status = ""
        self.entry = ""
        self.current_addr = 0x0000
        self.reg_index = 0
        self.go_addr = None
        self.fresh_addr = False
        self.cmd_name = None
        self.cmd_stage = 0
        self.cmd_values = []
        self.data_bytes = []
        self.view_base = 0
        self.shift_held = False
        self.shift_latched = False
        self.exam_active = False
        self.revision = 0
        self.last_run = None
        self.reset()

    # ------------------------------------------------------------------
    # Basic state helpers
    # ------------------------------------------------------------------
    def _clear_entry_state(self) -> None:
        self.entry = ""
        self.cmd_name = None
        self.cmd_stage = 0
        self.cmd_values = []
        self.data_bytes = []
        self.go_addr = None

    def _show_prompt(self) -> None:
        self.display.set_raw(PROMPT_CHARS, "C 08")

    def reset(self) -> dict:
        """Front-panel RESET.  RAM is preserved, like the real monitor."""
        self.cpu.reset()
        self.state = "ready"
        self._clear_entry_state()
        self.shift_latched = False
        self.current_addr = 0x0000
        self.last_run = None
        self._show_prompt()
        self.status = "Monitor ready. Press EXMEM to examine memory, GO to run, or SHIFT for upper functions."
        self.revision += 1
        return self.state_dict()

    def reset_all(self) -> dict:
        """Initialize: clear all 64 KB RAM and reset the trainer."""
        self.memory.clear()
        self.cpu.reset()
        self.view_base = 0
        self.reset()
        self.status = "Memory cleared (64 KB) and trainer initialized."
        return self.state_dict()

    def _center_view(self, addr: int) -> None:
        base = (addr & 0xFFF8) - 16
        self.view_base = max(0, min(MAX_VIEW_BASE, base & 0xFFF8))

    def set_memory_base(self, base: int) -> dict:
        base = max(0, int(base))
        base &= 0xFFF8
        self.view_base = max(0, min(MAX_VIEW_BASE, base))
        self.revision += 1
        return self.state_dict()

    def set_clock(self, hz) -> dict:
        self._require_trainer_control()
        hz = int(hz)
        if not 1_000 <= hz <= 20_000_000:
            raise ValueError("Clock frequency must be between 1 kHz and 20 MHz")
        self.clock_hz = hz
        self.status = f"Simulation clock set to {hz / 1_000_000:g} MHz."
        self.revision += 1
        return self.state_dict()

    def _reg_label(self, name: str) -> str:
        return name

    def _read_register(self, name: str) -> int:
        regs = self.cpu.regs
        if name in ("A", "B", "C", "D", "E", "H", "L"):
            return regs.get8(name.lower())
        if name == "F":
            return regs.flags.to_byte()
        if name == "PC":
            return regs.pc
        if name == "SP":
            return regs.sp
        if name == "I":
            return (self.cpu.interrupt_mask & 0x07) | (0x08 if self.cpu.ien else 0)
        raise ValueError(name)

    def _write_register(self, name: str, value: int) -> None:
        regs = self.cpu.regs
        value &= 0xFFFF
        if name in ("A", "B", "C", "D", "E", "H", "L"):
            regs.set8(name.lower(), value & 0xFF)
        elif name == "F":
            regs.flags.load(value & 0xFF)
        elif name == "PC":
            regs.pc = value
        elif name == "SP":
            regs.sp = value
        elif name == "I":
            self.cpu.interrupt_mask = value & 0x07
        else:
            raise ValueError(name)

    def _show_register(self) -> None:
        name = REG_ORDER[self.reg_index]
        width = REG_WIDTH.get(name, 2)
        value = self._read_register(name)
        if self.entry:
            buf = self.entry + "-" * (width - len(self.entry))
            summary = f"{name} {self.entry}"
        else:
            buf = f"{value:0{width}X}"
            summary = f"{name} {buf}"
        if name in ("PC", "SP"):
            text = name + buf
        else:
            text = f"{name:<2}  {buf}"
        self.display.set_raw(text, summary)

    # ------------------------------------------------------------------
    # SHIFT state
    # ------------------------------------------------------------------
    def shift_active(self) -> bool:
        return self.shift_held or self.shift_latched

    def set_shift_held(self, down: bool) -> dict:
        """Physical keyboard SHIFT key down/up."""
        self.shift_held = bool(down)
        self.revision += 1
        return self.state_dict()

    def _toggle_shift_latch(self) -> None:
        self.shift_latched = not self.shift_latched
        if self.shift_latched:
            self.status = "SHIFT latched: upper functions active. Press a function key, or SHIFT again to cancel."
        else:
            self.status = "SHIFT released: normal functions active."

    # ------------------------------------------------------------------
    # Public key entry
    # ------------------------------------------------------------------
    def press_key(self, key_id: str) -> dict:
        """Process one physical key press.  Keys are handled in arrival order."""
        if key_id not in KEYS:
            self.status = f"Unknown key: {key_id}"
            self.revision += 1
            return self.state_dict()

        if key_id == "shift":
            self._toggle_shift_latch()
            self.revision += 1
            return self.state_dict()

        shifted = self.shift_active()
        if self.shift_latched:
            self.shift_latched = False  # consumed by this key
        operation = operation_for(key_id, shifted)
        if operation is None:
            self._beep("Key has no operation in this monitor configuration.")
        elif operation == "HEX":
            self._handle_hex(key_id, shifted)
        else:
            self._dispatch_command(operation)
        self.revision += 1
        return self.state_dict()

    def _beep(self, message: str) -> None:
        self.status = message

    def _dispatch_command(self, op: str) -> None:
        if op == "RESET":
            self.reset()
            self.revision -= 1  # reset already incremented; press_key increments once
            return
        if op == "EXMEM":
            self._start_exmem("EXMEM")
        elif op == "DATA":
            self._start_exmem("DATA")
        elif op == "GO":
            self._start_go()
        elif op == "SI":
            if self.state == "step":
                self._step_at(self.cpu.regs.pc)
            else:
                self._start_si()
        elif op == "EXREG":
            self._start_exreg()
        elif op == "FILL":
            if self.state == "go_ready":
                self._execute_go()
            else:
                self._start_cmd("fill")
        elif op == "NEXT":
            self._handle_nav(True)
        elif op == "PRE":
            self._handle_nav(False)
        elif op in ("BM", "REL", "MEMC", "DEL", "DELD", "INS", "INSD", "STRNG"):
            self._start_cmd(op.lower())
        elif op == "VCT":
            self.cpu.request_interrupt("RST7.5")
            self.status = "VCT: RST 7.5 interrupt requested. It is serviced after EI when the program runs."
        elif op == "INT":
            self.cpu.request_interrupt("INTR")
            self.status = "INT: INTR (RST 5.5) interrupt requested. It is serviced after EI when the program runs."
        else:
            self._beep(f"Operation {op} is not implemented.")

    # ------------------------------------------------------------------
    # Hex digit handling
    # ------------------------------------------------------------------
    def _handle_hex(self, digit: str, shifted: bool = False) -> None:
        if digit not in HEX_DIGITS:
            return
        state = self.state

        if state == "exreg" and shifted and digit in EXREG_ALIASES:
            self._select_exreg_alias(digit)
            return

        if state in ("exmem_addr", "go_addr", "si_addr"):
            self.entry += digit
            self._show_entry(4)
            if len(self.entry) == 4:
                addr = int(self.entry, 16)
                self.entry = ""
                if state == "exmem_addr":
                    self.current_addr = addr
                    self.state = "exmem"
                    self.fresh_addr = True
                    self._show_mem(addr)
                    self._center_view(addr)
                    self.status = (f"EXMEM {addr:04X}H = {self.memory.read(addr):02X}H. "
                                   "Press NEXT to confirm, or type 2 hex digits then NEXT/PRE to write.")
                elif state == "go_addr":
                    self.go_addr = addr
                    self.state = "go_ready"
                    self._show_mem(addr)
                    self._center_view(addr)
                    self.status = f"GO: start address {addr:04X}H. Press FILL to execute."
                else:
                    self.state = "step"
                    self._step_at(addr)
            return

        if state == "exmem":
            if len(self.entry) >= 2:
                self._beep("Data byte already entered. Press NEXT or PRE.")
                return
            self.entry += digit
            if len(self.entry) == 2:
                self.display.show(f"{self.current_addr:04X}", self.entry)
                self.status = f"Data {self.entry}H ready at {self.current_addr:04X}H. Press NEXT to write and advance, or PRE to write and go back."
            else:
                self.display.show(f"{self.current_addr:04X}", self.entry + "-")
            return

        if state == "exreg":
            name = REG_ORDER[self.reg_index]
            width = REG_WIDTH.get(name, 2)
            if len(self.entry) >= width:
                self._beep("Register value is full. Press NEXT or PRE to write.")
                return
            self.entry += digit
            self._show_register()
            if len(self.entry) == width:
                self.status = f"{name}={self.entry}H ready. Press NEXT or PRE to write it into the register."
            return

        if state == "cmd":
            self._handle_cmd_hex(digit)
            return

        if state == "bytes":
            self._handle_byte_hex(digit)
            return

        if state == "ready":
            self._beep("Press EXMEM to examine memory, GO to run, SI to step, or SHIFT for upper functions.")
            return

        if state == "step":
            self._beep("Single-step mode: press SI to execute the next instruction, or EXMEM to inspect memory.")
            return

        if state == "halted":
            self._beep("CPU halted. Press SI to execute from PC, RESET, or EXMEM.")
            return

        self._beep("Hex entry is not active in this mode.")

    def _show_entry(self, width: int) -> None:
        """Show the partially typed current field with '-' placeholders."""
        buf = self.entry + "-" * (width - len(self.entry))
        if width == 4:
            self.display.show(buf, "--")
        else:
            self.display.show("----", buf)

    # ------------------------------------------------------------------
    # EXMEM / DATA
    # ------------------------------------------------------------------
    def _start_exmem(self, label: str = "EXMEM") -> None:
        self.state = "exmem_addr"
        self.entry = ""
        self.fresh_addr = False
        self._clear_command_only()
        self.display.show("----", "--")
        self.status = f"{label}: enter the 4-digit hex address."

    def _clear_command_only(self) -> None:
        self.cmd_name = None
        self.cmd_stage = 0
        self.cmd_values = []
        self.data_bytes = []
        self.go_addr = None

    def _show_mem(self, addr: int) -> None:
        self.display.show(f"{addr:04X}", f"{self.memory.read(addr):02X}")

    def _handle_nav(self, forward: bool) -> None:
        if self.state == "exmem":
            wrote = ""
            if self.entry:
                if len(self.entry) != 2:
                    self._beep("Enter both hex digits before NEXT/PRE.")
                    return
                value = int(self.entry, 16)
                self.memory.write(self.current_addr, value)
                wrote = f"Wrote {value:02X}H at {self.current_addr:04X}H. "
                self.entry = ""
            elif forward and self.fresh_addr:
                # Documented sequence: address, NEXT (display contents), data, NEXT.
                self.fresh_addr = False
                self._show_mem(self.current_addr)
                self._center_view(self.current_addr)
                self.status = (f"EXMEM {self.current_addr:04X}H = {self.memory.read(self.current_addr):02X}H. "
                               "Type 2 hex digits, then NEXT or PRE to write.")
                return
            self.fresh_addr = False
            self.current_addr = (self.current_addr + (1 if forward else -1)) & 0xFFFF
            self._show_mem(self.current_addr)
            self._center_view(self.current_addr)
            self.status = wrote + f"EXMEM {self.current_addr:04X}H = {self.memory.read(self.current_addr):02X}H."
            return

        if self.state == "exreg":
            self._exreg_move(1 if forward else -1)
            return

        if self.state == "go_ready":
            self._beep("GO: press FILL to execute, or GO to enter a different address.")
            return

        if self.state == "step":
            self._beep("Single-step mode: press SI to execute the next instruction.")
            return

        if self.state == "ready":
            self._beep("EXMEM, EXREG or a command must be active before NEXT/PRE can be used.")
            return

        self._beep("NEXT/PRE is not used while entering this command.")

    # ------------------------------------------------------------------
    # GO / SI / run
    # ------------------------------------------------------------------
    def _start_go(self) -> None:
        self.state = "go_addr"
        self.entry = ""
        self._clear_command_only()
        self.display.show("----", "--")
        self.status = "GO: enter the 4-digit start address, then press FILL."

    def _execute_go(self) -> None:
        addr = self.go_addr if self.go_addr is not None else 0
        self.entry = ""
        self._clear_command_only()
        self._center_view(addr)
        info = self._run_from(addr)
        self.last_run = info

    def _start_si(self) -> None:
        self.state = "si_addr"
        self.entry = ""
        self._clear_command_only()
        self.display.show("----", "--")
        self.status = "SI: enter the 4-digit start address. Each SI press executes one instruction."

    def _step_at(self, addr: int) -> None:
        addr &= 0xFFFF
        self.entry = ""
        cpu = self.cpu
        regs = cpu.regs
        cpu.halted = False
        cpu.regs.pc = addr
        opcode = self.memory.read(addr)

        # RST 5 is the documented way for a user program to return to the monitor.
        if opcode == 0xEF:
            cpu.last_pc = addr
            cpu.last_instruction = "RST 5 (return to monitor)"
            cpu.instructions += 1
            cpu.cycles += 12
            regs.pc = (addr + 1) & 0xFFFF
            self.state = "step"
            self._center_view(regs.pc)
            self.display.show(f"{regs.pc:04X}", f"{self.memory.read(regs.pc):02X}")
            self.status = (f"RST 5 at {addr:04X}H returned control to the monitor. "
                           f"PC={regs.pc:04X}H, A={regs.a:02X}H.")
            return

        try:
            result = cpu.step()
        except IllegalInstruction as exc:
            self.state = "step"
            self._center_view(exc.address)
            self.display.show(f"{exc.address:04X}", f"{exc.opcode:02X}")
            self.status = f"Illegal opcode {exc.opcode:02X}H at {exc.address:04X}H. Execution stopped."
            return

        self.state = "step"
        next_pc = regs.pc
        self._center_view(next_pc)
        if result.halted:
            self.display.show(f"{next_pc:04X}", f"{regs.a:02X}")
            self.status = (f"SI: {result.mnemonic} at {addr:04X}H. CPU halted; "
                           f"PC={next_pc:04X}H, A={regs.a:02X}H.")
        else:
            self.display.show(f"{next_pc:04X}", f"{self.memory.read(next_pc):02X}")
            self.status = (f"SI: executed {result.mnemonic} at {addr:04X}H ({result.cycles} T). "
                           f"PC={next_pc:04X}H, A={regs.a:02X}H, next opcode={self.memory.read(next_pc):02X}H.")

    def _run_from(self, start: int) -> dict:
        """Run user code from start.  RST 5 returns to the monitor."""
        cpu = self.cpu
        regs = cpu.regs
        regs.pc = start & 0xFFFF
        cpu.halted = False
        self.entry = ""
        self._clear_command_only()
        steps = 0
        start_cycles = cpu.cycles
        started_at = time.perf_counter()
        reason = "limit"
        error = None

        while steps < RUN_STEP_LIMIT:
            pc = regs.pc
            if self.memory.read(pc) == 0xEF:
                cpu.last_pc = pc
                cpu.last_instruction = "RST 5 (return to monitor)"
                cpu.instructions += 1
                cpu.cycles += 12
                regs.pc = (pc + 1) & 0xFFFF
                reason = "monitor"
                break
            try:
                result = cpu.step()
            except IllegalInstruction as exc:
                error = exc
                reason = "illegal"
                break
            steps += 1
            if result.halted:
                reason = "halted"
                break
            if (steps & 0x7FF) == 0 and (time.perf_counter() - started_at) > RUN_TIME_LIMIT:
                reason = "timeout"
                break

        cycles = cpu.cycles - start_cycles
        pc = regs.pc
        info = {"reason": reason, "steps": steps, "cycles": cycles, "pc": pc,
                "a": regs.a, "error": str(error) if error else None}
        self._center_view(start)

        if reason == "halted":
            self.state = "halted"
            self.display.show(f"{pc:04X}", f"{regs.a:02X}")
            self.status = (f"HALTED after {steps} instructions, {cycles} T-states. "
                           f"PC={pc:04X}H, A={regs.a:02X}H. EXMEM inspects memory; RESET returns to the prompt.")
        elif reason == "monitor":
            self.state = "stopped"
            self.display.show(f"{pc:04X}", f"{regs.a:02X}")
            self.status = (f"Returned to monitor by RST 5 after {steps} instructions, {cycles} T-states. "
                           f"PC={pc:04X}H, A={regs.a:02X}H.")
        elif reason == "illegal" and error is not None:
            self.state = "stopped"
            self.display.show(f"{error.address:04X}", f"{error.opcode:02X}")
            self.status = f"Illegal opcode {error.opcode:02X}H at {error.address:04X}H after {steps} instructions."
        else:
            self.state = "stopped"
            self.display.show(f"{pc:04X}", f"{self.memory.read(pc):02X}")
            why = "time limit" if reason == "timeout" else "instruction limit"
            self.status = (f"Stopped after {steps} instructions, {cycles} T-states ({why}). "
                           f"PC={pc:04X}H. The program may be in an infinite loop.")
        return info

    # ------------------------------------------------------------------
    # EXREG
    # ------------------------------------------------------------------
    def _start_exreg(self) -> None:
        self.state = "exreg"
        self.entry = ""
        self.reg_index = 0
        self._clear_command_only()
        self._show_register()
        self.status = "EXREG: NEXT/PRE selects the next register. Type a value, then NEXT/PRE writes it."

    def _select_exreg_alias(self, digit: str) -> None:
        alias = EXREG_ALIASES.get(digit)
        if alias is None:
            return
        self.entry = ""
        self.reg_index = REG_ORDER.index(alias)
        self._show_register()
        self.status = f"EXREG: selected {alias}. NEXT/PRE moves through registers; type a value to modify it."

    def _exreg_move(self, delta: int) -> None:
        name = REG_ORDER[self.reg_index]
        wrote = ""
        if self.entry:
            width = REG_WIDTH.get(name, 2)
            if len(self.entry) != width:
                self._beep(f"Enter all {width} hex digits of {name}, or press NEXT/PRE with no digits to skip.")
                return
            value = int(self.entry, 16)
            self._write_register(name, value)
            wrote = f"Wrote {name}={value:0{width}X}H. "
            self.entry = ""
        self.reg_index = (self.reg_index + delta) % len(REG_ORDER)
        self._show_register()
        new_name = REG_ORDER[self.reg_index]
        width = REG_WIDTH.get(new_name, 2)
        self.status = wrote + f"EXREG {new_name}={self._read_register(new_name):0{width}X}H. NEXT/PRE moves; type a value to write."

    # ------------------------------------------------------------------
    # Front-panel controls and program loading (Trainer Kit mode only)
    # ------------------------------------------------------------------
    def _require_trainer_control(self) -> None:
        if self.exam_active:
            raise PermissionError("Front-panel controls are disabled during an examination. Use the trainer keypad.")

    def run_from_pc(self) -> dict:
        self._require_trainer_control()
        start = self.cpu.regs.pc
        self.cpu.halted = False
        self.last_run = self._run_from(start)
        self.revision += 1
        return self.state_dict()

    def step_from_pc(self) -> dict:
        self._require_trainer_control()
        if self.cpu.halted:
            self.cpu.halted = False
            self._beep("CPU was halted; stepping from PC anyway.")
        self._step_at(self.cpu.regs.pc)
        self.revision += 1
        return self.state_dict()

    def halt_cpu(self) -> dict:
        self._require_trainer_control()
        self.cpu.halted = True
        self.entry = ""
        self._clear_command_only()
        self.state = "halted"
        pc = self.cpu.regs.pc
        self.display.show(f"{pc:04X}", f"{self.cpu.regs.a:02X}")
        self.status = f"Halted by the user at PC={pc:04X}H. Registers and memory are unchanged."
        self.revision += 1
        return self.state_dict()

    def load_program(self, code: dict, start: int) -> dict:
        """Load assembled bytes and point the CPU at the start address."""
        self._require_trainer_control()
        for address, byte in code.items():
            self.memory.write(address, byte)
        self.cpu.reset()
        self.cpu.regs.pc = start & 0xFFFF
        self.state = "ready"
        self.entry = ""
        self._clear_command_only()
        self.shift_latched = False
        self.last_run = None
        self.current_addr = start & 0xFFFF
        self._center_view(self.current_addr)
        self._show_mem(self.current_addr)
        end = max(code) if code else start
        self.status = (f"Program loaded: {len(code)} byte(s) at {start:04X}H-{end:04X}H. "
                       f"PC={start:04X}H. Press Run (F9), Step (F8), GO, or SI.")
        self.revision += 1
        return self.state_dict()

    def assemble_and_load(self, source: str, default_origin: int = 0x2000) -> dict:
        """Assemble assembly source and load it into memory (Trainer mode only)."""
        self._require_trainer_control()
        result = assemble(source, default_origin=default_origin)
        payload = result.to_dict()
        if not result.ok:
            payload["state"] = self.state_dict()
            return payload
        payload["state"] = self.load_program(result.code, result.start)
        return payload

    def memory_rows(self):
        return self.memory.window(self.view_base, MEMORY_ROWS, ROW_BYTES)

    # ------------------------------------------------------------------
    # State snapshot
    # ------------------------------------------------------------------
    def state_dict(self) -> dict:
        minimal = {
            "display": self.display.render(),
            "display_text": self.display.summary,
            "shift": self.shift_active(),
            "shift_latched": self.shift_latched,
            "state": self.state,
            "mode_label": STATE_LABELS.get(self.state, "Monitor"),
            "status": self.status,
            "halted": self.cpu.halted,
            "exam_active": self.exam_active,
            "revision": self.revision,
        }
        if self.exam_active:
            # No debug information is sent to the browser during an exam.
            return minimal

        cpu_state = self.cpu.state_dict()
        minimal.update(cpu_state)
        minimal["registers"] = self.cpu.regs.to_dict()
        minimal["memory"] = {
            "base": self.view_base,
            "rows": self.memory_rows(),
        }
        minimal["clock_hz"] = self.clock_hz
        minimal["last_run"] = self.last_run
        minimal["focus_address"] = self.current_addr if self.state in ("exmem", "exmem_addr") else None
        minimal["memory_size"] = len(self.memory)
        return minimal

    def instruction_at(self, addr: int):
        text, size, _info = disassemble_one(self.memory, addr)
        return text, size

    # === ADVANCED COMMANDS ===
    def _start_cmd(self, cmd: str) -> None:
        self.state = "cmd"
        self.cmd_name = cmd
        self.cmd_stage = 0
        self.cmd_values = []
        self.data_bytes = []
        self.entry = ""
        self.go_addr = None
        self._show_cmd_prompt()

    def _show_cmd_prompt(self) -> None:
        fields = CMD_SPECS[self.cmd_name]
        name, width = fields[self.cmd_stage]
        self.display.show("----", "--")
        self.status = f"{self.cmd_name.upper()} ({name}): enter {width} hex digit(s)."

    def _handle_cmd_hex(self, digit: str) -> None:
        fields = CMD_SPECS[self.cmd_name]
        _name, width = fields[self.cmd_stage]
        self.entry += digit
        self._show_entry(width)
        if len(self.entry) < width:
            return
        value = int(self.entry, 16)
        self.cmd_values.append(value)
        self.cmd_stage += 1
        self.entry = ""
        if self.cmd_stage < len(fields):
            self._show_cmd_prompt()
            return
        if self.cmd_name in BYTE_COMMANDS:
            count = self.cmd_values[-1]
            if count == 0:
                self._command_error(f"{self.cmd_name.upper()} needs a count greater than zero.")
                return
            self.state = "bytes"
            self.data_bytes = []
            self.display.show("----", "--")
            label = "pattern" if self.cmd_name == "strng" else "data"
            self.status = f"{self.cmd_name.upper()}: enter {label} byte 1 of {count} (2 hex digits each)."
        else:
            self._finish_cmd()

    def _handle_byte_hex(self, digit: str) -> None:
        self.entry += digit
        self._show_entry(2)
        if len(self.entry) < 2:
            return
        value = int(self.entry, 16)
        self.data_bytes.append(value)
        self.entry = ""
        count = self.cmd_values[-1]
        if len(self.data_bytes) >= count:
            self._finish_cmd()
            return
        self.display.show("----", "--")
        label = "pattern" if self.cmd_name == "strng" else "data"
        self.status = (f"{self.cmd_name.upper()}: {label} byte {len(self.data_bytes)} = {value:02X}H. "
                       f"Enter byte {len(self.data_bytes) + 1} of {count}.")

    def _command_error(self, message: str) -> None:
        self.state = "ready"
        self.entry = ""
        self.cmd_name = None
        self.cmd_stage = 0
        self.cmd_values = []
        self.data_bytes = []
        self.display.set_raw("Err   ", "Error")
        self.status = f"Error: {message}"

    def _finish_cmd(self) -> None:
        cmd = self.cmd_name
        values = list(self.cmd_values)
        data = list(self.data_bytes)
        self.entry = ""
        self.cmd_name = None
        self.cmd_stage = 0
        self.cmd_values = []
        self.data_bytes = []
        self.state = "ready"
        self._execute_cmd(cmd, values, data)

    def _execute_cmd(self, cmd: str, values=None, data=None) -> None:
        """Execute a completed monitor command using real memory contents."""
        values = list(values or [])
        data = list(data or [])

        if cmd == "fill":
            start, end, value = values[:3]
            count = ((end - start) & 0xFFFF) + 1
            self.memory.fill(start, end, value)
            self._center_view(start)
            self.display.show(f"{start:04X}", f"{value:02X}")
            self.status = f"FILL: wrote {value:02X}H to {count} byte(s), {start:04X}H-{end:04X}H."
            return

        if cmd in ("rel", "bm"):
            start, end, dest = values[:3]
            length = ((end - start) & 0xFFFF) + 1
            block = [self.memory.read((start + i) & 0xFFFF) for i in range(length)]
            for i, byte in enumerate(block):
                self.memory.write((dest + i) & 0xFFFF, byte)
            self._center_view(dest)
            self.display.show(f"{dest:04X}", f"{self.memory.read(dest):02X}")
            label = "REL" if cmd == "rel" else "B.M."
            self.status = (f"{label}: moved {length} byte(s) from {start:04X}H-{end:04X}H "
                           f"to {dest:04X}H-{(dest + length - 1) & 0xFFFF:04X}H.")
            return

        if cmd == "memc":
            start, end, dest = values[:3]
            length = ((end - start) & 0xFFFF) + 1
            mismatches = 0
            first = None
            for i in range(length):
                a = self.memory.read((start + i) & 0xFFFF)
                b = self.memory.read((dest + i) & 0xFFFF)
                if a != b:
                    mismatches += 1
                    if first is None:
                        first = (i, a, b)
            if first is None:
                self.display.set_raw("PASS  ", "PASS")
                self.status = f"MEMC: PASS. {length} byte(s) match between {start:04X}H and {dest:04X}H."
            else:
                i, a, b = first
                self.display.set_raw("FAIL  ", "FAIL")
                self.status = (f"MEMC: FAIL. First mismatch at {start + i:04X}H: source {a:02X}H, "
                               f"destination {b:02X}H ({(dest + i) & 0xFFFF:04X}H). "
                               f"{mismatches} of {length} byte(s) differ.")
            return

        if cmd in ("ins", "insd"):
            start, end, at, count = values[:4]
            length = ((end - start) & 0xFFFF) + 1
            offset = (at - start) & 0xFFFF
            if offset > length:
                self._command_error(f"Insert address {at:04X}H is outside {start:04X}H-{end:04X}H.")
                return
            if length + count > 0x10000:
                self._command_error("Insert would grow the block beyond 64 KB.")
                return
            old = [self.memory.read((start + i) & 0xFFFF) for i in range(length)]
            new = old[:offset] + data[:count] + old[offset:]
            for i, byte in enumerate(new):
                self.memory.write((start + i) & 0xFFFF, byte)
            new_end = (start + len(new) - 1) & 0xFFFF
            self._center_view(at)
            self.display.show(f"{at:04X}", f"{self.memory.read(at):02X}")
            label = "INS" if cmd == "ins" else "INSD"
            self.status = (f"{label}: inserted {count} byte(s) at {at:04X}H. "
                           f"Block is now {start:04X}H-{new_end:04X}H ({len(new)} bytes).")
            return

        if cmd in ("del", "deld"):
            start, end, del_start, del_end = values[:4]
            length = ((end - start) & 0xFFFF) + 1
            offset = (del_start - start) & 0xFFFF
            remove = ((del_end - del_start) & 0xFFFF) + 1
            if offset + remove > length:
                self._command_error(f"Delete range {del_start:04X}H-{del_end:04X}H is outside {start:04X}H-{end:04X}H.")
                return
            old = [self.memory.read((start + i) & 0xFFFF) for i in range(length)]
            new = old[:offset] + old[offset + remove:]
            for i, byte in enumerate(new):
                self.memory.write((start + i) & 0xFFFF, byte)
            for i in range(remove):
                self.memory.write((start + len(new) + i) & 0xFFFF, 0x00)
            new_end = (start + len(new) - 1) & 0xFFFF if new else (start - 1) & 0xFFFF
            self._center_view(start)
            self.display.show(f"{start:04X}", f"{self.memory.read(start):02X}")
            label = "DEL" if cmd == "del" else "DELD"
            self.status = (f"{label}: deleted {remove} byte(s) at {del_start:04X}H-{del_end:04X}H. "
                           f"Block is now {start:04X}H-{new_end:04X}H ({len(new)} bytes) with zero fill at the end.")
            return

        if cmd == "strng":
            start, end, count = values[:3]
            pattern = data[:count]
            length = ((end - start) & 0xFFFF) + 1
            if count > length:
                self._command_error("Search pattern is longer than the memory block.")
                return
            found_offset = None
            for offset in range(length - count + 1):
                if all(self.memory.read((start + offset + j) & 0xFFFF) == pattern[j] for j in range(count)):
                    found_offset = offset
                    break
            pattern_text = " ".join(f"{b:02X}H" for b in pattern)
            if found_offset is None:
                self.display.set_raw("no    ", "Not found")
                self.status = f"STRNG: pattern [{pattern_text}] not found in {start:04X}H-{end:04X}H."
            else:
                addr = (start + found_offset) & 0xFFFF
                self._center_view(addr)
                self.display.show(f"{addr:04X}", f"{self.memory.read(addr):02X}")
                self.status = f"STRNG: pattern [{pattern_text}] found at {addr:04X}H (offset {found_offset})."
            return

        self._command_error(f"Unknown command {cmd}.")

