"""Generate Rust-vs-Python equivalence fixtures from the original Python backend.

Run from the repository root:
    python scripts/generate_equivalence_fixture.py

The output (src-tauri/tests/fixtures/equivalence.json) is read by
src-tauri/tests/equivalence.rs. Every documented 8085 opcode is executed from
two deterministic random initial states, a set of assembled test programs is
run, and a set of trainer key sequences is replayed. The Rust test checks that
the Rust implementation produces the same registers, flags, memory, cycle
counts, instruction counts and monitor messages as the original Python code.
"""

from __future__ import annotations

import json
import random
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from backend.emulator.assembler import assemble  # noqa: E402
from backend.emulator.cpu import CPU  # noqa: E402
from backend.emulator.decoder import OPCODES  # noqa: E402
from backend.emulator.memory import Memory  # noqa: E402
from backend.trainer.examples import EXAMPLES  # noqa: E402
from backend.trainer.operations import Trainer  # noqa: E402
from backend.tests.helpers import enter_bytes, press, type_hex  # noqa: E402

FIXTURE = ROOT / "src-tauri" / "tests" / "fixtures" / "equivalence.json"


def base_memory() -> bytes:
    return bytes((((i * 73 + 19) ^ (i >> 8) ^ (i >> 3)) & 0xFF) for i in range(65536))


BASE = base_memory()


def mem_hash(memory: Memory) -> str:
    return f"{zlib.adler32(memory._data) & 0xFFFFFFFF:08x}"


def regs_dict(cpu: CPU) -> dict:
    r = cpu.regs
    return {
        "a": r.a, "b": r.b, "c": r.c, "d": r.d, "e": r.e, "h": r.h, "l": r.l,
        "f": r.flags.to_byte(), "pc": r.pc, "sp": r.sp,
    }


def single_step_cases() -> list:
    cases = []
    for opcode in sorted(OPCODES):
        for k in range(2):
            rng = random.Random(opcode * 100 + k)
            init = {name: rng.randrange(256) for name in "abcdefghl"}
            flags = rng.randrange(256)
            pc = 0x1000
            sp = rng.randrange(0x10000)
            b1 = rng.randrange(256)
            b2 = rng.randrange(256)
            mem = Memory()
            mem._data[:] = BASE
            mem.write(pc, opcode)
            mem.write(pc + 1, b1)
            mem.write(pc + 2, b2)
            cpu = CPU(mem)
            cpu.regs.a, cpu.regs.b, cpu.regs.c = init["a"], init["b"], init["c"]
            cpu.regs.d, cpu.regs.e, cpu.regs.h = init["d"], init["e"], init["h"]
            cpu.regs.l = init["l"]
            cpu.regs.flags.load(flags)
            cpu.regs.pc = pc
            cpu.regs.sp = sp
            result = cpu.step()
            cases.append({
                "opcode": opcode,
                "init": {**init, "flags": flags, "pc": pc, "sp": sp, "b1": b1, "b2": b2},
                "expect": {
                    **regs_dict(cpu),
                    "cycles": result.cycles,
                    "instructions": cpu.instructions,
                    "halted": bool(cpu.halted),
                    "mnemonic": result.mnemonic,
                    "mem": mem_hash(mem),
                },
            })
    return cases


PROGRAMS = [
    ("prompt_example", "ORG 2000H\nMVI A, 08H\nMVI B, 02H\nADD B\nHLT\n"),
    ("daa_bcd", "ORG 2000H\nLXI H, 2050H\nMOV A, M\nINR H\nADD M\nDAA\nSTA 2060H\nHLT\nORG 2050H\nDB 45H, 38H\n"),
    ("loop_sum", "ORG 2000H\nLXI H, 2060H\nMOV C, M\nMVI A, 00H\nINX H\nLOOP: ADD M\nINX H\nDCR C\nJNZ LOOP\nSTA 2070H\nHLT\nORG 2060H\nDB 04H, 10H, 20H, 30H, 40H\n"),
    ("call_ret", "ORG 2000H\nLXI SP, 2100H\nCALL 2008H\nHLT\nNOP\nNOP\nORG 2008H\nMVI A, 5AH\nRET\n"),
    ("conditional", "ORG 2000H\nMVI B, 05H\nMVI A, 00H\nLOOP: INR A\nDCR B\nJNZ LOOP\nCPI 05H\nJZ DONE\nMVI A, FFH\nDONE: HLT\n"),
    ("stack_ops", "ORG 2000H\nLXI SP, 2200H\nLXI B, 1234H\nPUSH B\nPOP D\nPUSH PSW\nPOP H\nXTHL\nSHLD 2300H\nLHLD 2300H\nHLT\n"),
    ("rotate_logic", "ORG 2000H\nMVI A, 81H\nRLC\nXRA A\nCMA\nRAR\nRAL\nANI 0FH\nORI 80H\nXRI 55H\nHLT\n"),
    ("sub_cmp", "ORG 2000H\nMVI A, 84H\nSUI 37H\nSTA 2050H\nMVI A, 10H\nSUI 20H\nCPI 20H\nHLT\n"),
]


def program_cases() -> list:
    cases = []
    for name, source in PROGRAMS:
        result = assemble(source, default_origin=0x2000)
        assert result.ok, (name, result.errors)
        mem = Memory()
        mem._data[:] = BASE
        for address, byte in result.code.items():
            mem.write(address, byte)
        cpu = CPU(mem)
        cpu.regs.pc = result.start
        run = cpu.run()
        cases.append({
            "name": name,
            "asm": source,
            "origin": 0x2000,
            "code": {str(k): v for k, v in sorted(result.code.items())},
            "start": result.start,
            "expect": {
                **regs_dict(cpu),
                "cycles": cpu.cycles,
                "instructions": cpu.instructions,
                "halted": bool(cpu.halted),
                "last_instruction": cpu.last_instruction,
                "reason": run.reason,
                "steps": run.steps,
                "mem": mem_hash(mem),
            },
        })
    for example in EXAMPLES:
        result = assemble(example["code"], default_origin=0x2000)
        assert result.ok, (example["id"], result.errors)
        mem = Memory()
        mem._data[:] = BASE
        for address, byte in result.code.items():
            mem.write(address, byte)
        cpu = CPU(mem)
        cpu.regs.pc = result.start
        run = cpu.run()
        cases.append({
            "name": example["id"],
            "asm": example["code"],
            "origin": 0x2000,
            "code": {str(k): v for k, v in sorted(result.code.items())},
            "start": result.start,
            "expect": {
                **regs_dict(cpu),
                "cycles": cpu.cycles,
                "instructions": cpu.instructions,
                "halted": bool(cpu.halted),
                "last_instruction": cpu.last_instruction,
                "reason": run.reason,
                "steps": run.steps,
                "mem": mem_hash(mem),
            },
        })
    return cases


class Recorder:
    """Wraps Trainer and records every key press so the Rust test can replay it."""

    def __init__(self):
        self._t = Trainer()
        self.keys = []

    def press_key(self, key):
        self.keys.append(key)
        return self._t.press_key(key)

    def __getattr__(self, name):
        return getattr(self._t, name)


def trainer_cases() -> list:
    def scenario_exmem():
        t = Recorder()
        press(t, "rel")
        type_hex(t, "2000")
        press(t, "memc")
        type_hex(t, "3E")
        press(t, "memc")
        type_hex(t, "12")
        press(t, "strng")
        type_hex(t, "A5")
        press(t, "memc")
        return t

    def scenario_go():
        t = Recorder()
        enter_bytes(t, 0x2000, [0x21, 0x50, 0x20, 0x7E, 0x23, 0x86, 0x23, 0x77, 0x76])
        enter_bytes(t, 0x2050, [0x49, 0x56])
        press(t, "del")
        type_hex(t, "2000")
        press(t, "fill")
        return t

    def scenario_step():
        t = Recorder()
        enter_bytes(t, 0x2000, [0x21, 0x50, 0x20, 0x7E, 0x23, 0x86, 0x76])
        press(t, "exreg")
        type_hex(t, "2000")
        press(t, "exreg", "exreg", "exreg")
        return t

    def scenario_exreg():
        t = Recorder()
        press(t, "shift", "exreg")
        press(t, "memc")
        type_hex(t, "06")
        press(t, "memc")
        press(t, "shift", "exreg")
        press(t, "shift", "4")
        type_hex(t, "2000")
        press(t, "memc")
        type_hex(t, "FFFE")
        press(t, "strng")
        return t

    def scenario_fill():
        t = Recorder()
        press(t, "fill")
        type_hex(t, "2000")
        type_hex(t, "200F")
        type_hex(t, "AA")
        return t

    def scenario_blocks():
        t = Recorder()
        enter_bytes(t, 0x2030, [0x11, 0x22, 0x33, 0x44])
        press(t, "ins")
        type_hex(t, "2030")
        type_hex(t, "2033")
        type_hex(t, "2032")
        press(t, "shift", "ins")
        type_hex(t, "2030")
        type_hex(t, "2032")
        type_hex(t, "2031")
        type_hex(t, "02")
        type_hex(t, "AB")
        type_hex(t, "CD")
        press(t, "shift", "del")
        type_hex(t, "2030")
        type_hex(t, "2035")
        type_hex(t, "2031")
        type_hex(t, "2032")
        return t

    def scenario_memc():
        t = Recorder()
        enter_bytes(t, 0x2000, [0x10, 0x20, 0x30])
        enter_bytes(t, 0x2100, [0x10, 0xFF, 0x30])
        press(t, "shift", "memc")
        type_hex(t, "2000")
        type_hex(t, "2002")
        type_hex(t, "2100")
        return t

    def scenario_strng():
        t = Recorder()
        enter_bytes(t, 0x2050, [0x01, 0x34, 0x56, 0x78, 0x34, 0x56])
        press(t, "shift", "strng")
        type_hex(t, "2050")
        type_hex(t, "2055")
        type_hex(t, "02")
        type_hex(t, "34")
        type_hex(t, "56")
        return t

    def scenario_illegal():
        t = Recorder()
        enter_bytes(t, 0x2000, [0xCB, 0x76])
        press(t, "del")
        type_hex(t, "2000")
        press(t, "fill")
        return t

    def scenario_rst5():
        t = Recorder()
        enter_bytes(t, 0x2000, [0x3E, 0x55, 0xEF, 0x00])
        press(t, "del")
        type_hex(t, "2000")
        press(t, "fill")
        return t

    def scenario_shift():
        t = Recorder()
        press(t, "shift", "exreg")
        press(t, "shift", "8")
        type_hex(t, "12")
        press(t, "memc")
        press(t, "shift", "exreg")
        press(t, "shift", "3")
        type_hex(t, "07")
        press(t, "memc")
        press(t, "shift", "vct")
        press(t, "reset")
        return t

    builders = [
        ("exmem_write", scenario_exmem),
        ("go_add_program", scenario_go),
        ("single_step", scenario_step),
        ("exreg_and_aliases", scenario_exreg),
        ("fill_command", scenario_fill),
        ("block_commands", scenario_blocks),
        ("memc_mismatch", scenario_memc),
        ("strng_found", scenario_strng),
        ("illegal_opcode_go", scenario_illegal),
        ("rst5_return", scenario_rst5),
        ("shift_and_interrupts", scenario_shift),
    ]
    cases = []
    for name, builder in builders:
        recorder = builder()
        trainer = recorder._t
        state = trainer.state_dict()
        cases.append({
            "name": name,
            "keys": list(recorder.keys),
            "state": state,
            "mem": mem_hash(trainer.memory),
            "revision": trainer.revision,
            "reg_index": trainer.reg_index,
            "entry": trainer.entry,
            "cmd_name": trainer.cmd_name,
            "current_addr": trainer.current_addr,
            "view_base": trainer.view_base,
            "cmd_values": list(trainer.cmd_values),
            "data_bytes": list(trainer.data_bytes),
        })
    return cases


def main() -> None:
    fixture = {
        "single": single_step_cases(),
        "programs": program_cases(),
        "trainer": trainer_cases(),
    }
    FIXTURE.parent.mkdir(parents=True, exist_ok=True)
    FIXTURE.write_text(json.dumps(fixture, separators=(",", ":")), encoding="utf-8")
    print(f"Wrote {FIXTURE}")
    print(f"  single-step cases: {len(fixture['single'])}")
    print(f"  program cases:     {len(fixture['programs'])}")
    print(f"  trainer cases:     {len(fixture['trainer'])}")


if __name__ == "__main__":
    main()
