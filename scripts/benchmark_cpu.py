"""CPU and trainer benchmark for the Python reference backend.

Run from the repository root:
    python scripts/benchmark_cpu.py [runs] [trainer_runs]

The workload is the same 8085 program that the Rust bench binary
(`src-tauri/src/bin/bench_cpu.rs`) runs, so the two outputs can be compared.
"""

import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from backend.emulator import CPU  # noqa: E402
from backend.trainer.operations import Trainer  # noqa: E402

ORIGIN = 0x2000
BUFFER = 0x3000
CELLS = 0x50

# LXI H,3000 / MVI B,50 / MVI C,20 / loop: MOV A,M / ADD C / MOV M,A /
# DCR C / JNZ loop / INX H / DCR B / JNZ reload / HLT
PROGRAM = bytes([
    0x21, 0x00, 0x30,
    0x06, 0x50,
    0x0E, 0x20,
    0x7E, 0x81, 0x77, 0x0D, 0xC2, 0x07, 0x20,
    0x23, 0x05, 0xC2, 0x05, 0x20,
    0x76,
])


def run_program():
    cpu = CPU()
    cpu.mem.load(ORIGIN, PROGRAM)
    cpu.regs.pc = ORIGIN
    result = cpu.run(max_steps=2_000_000, max_seconds=60.0)
    checksum = cpu.regs.a
    for offset in range(CELLS):
        checksum += cpu.mem.read((BUFFER + offset) & 0xFFFF)
    checksum += result.cycles
    return result, checksum


def trainer_run():
    trainer = Trainer()
    keys = ["rel"] + list("2000") + ["memc"]
    for byte in PROGRAM:
        keys += [f"{byte:02X}"[0], f"{byte:02X}"[1], "memc"]
    keys += ["del"] + list("2000") + ["fill"]
    state = None
    for key in keys:
        state = trainer.press_key(key)
    display = state.get("display_text", "")
    total = trainer.cpu.regs.a
    for offset in range(CELLS):
        total += trainer.cpu.mem.read((BUFFER + offset) & 0xFFFF)
    return display, total


def main():
    runs = int(sys.argv[1]) if len(sys.argv) > 1 else 5
    trainer_runs = int(sys.argv[2]) if len(sys.argv) > 2 else 5

    warm, _ = run_program()
    assert warm.reason == "halted", warm
    assert warm.steps == 13_123, warm

    started = time.perf_counter()
    steps = 0
    cycles = 0
    last = None
    for _ in range(runs):
        last, checksum = run_program()
        assert last.reason == "halted", last
        steps += last.steps
        cycles += last.cycles
    elapsed = time.perf_counter() - started

    print(
        "python_cpu runs={} steps={} cycles={} reason={} steps_per_sec={:.0f} "
        "ns_per_step={:.1} mips={:.3} checksum={} seconds={:.4}".format(
            runs, steps, cycles, last.reason,
            steps / elapsed, elapsed * 1e9 / steps, steps / elapsed / 1e6,
            checksum, elapsed,
        )
    )

    warm_display, _ = trainer_run()
    assert warm_display == "2014 10", warm_display
    started = time.perf_counter()
    display = ""
    total = 0
    for _ in range(max(1, trainer_runs)):
        display, total = trainer_run()
    elapsed = time.perf_counter() - started
    per_run_ms = elapsed * 1e3 / max(1, trainer_runs)
    print(
        "python_trainer runs={} display=\"{}\" memory_sum={} ms_per_program={:.3} "
        "programs_per_sec={:.1}".format(
            trainer_runs, display, total - 0x10, per_run_ms, 1e3 / per_run_ms
        )
    )


if __name__ == "__main__":
    main()
