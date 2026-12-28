//! CPU and trainer benchmark for the Rust 8085 backend.
//!
//! Run with:  cargo run --release --bin bench_cpu -- [runs] [trainer_runs]
//!
//! The workload is the same 8085 program that `scripts/benchmark_cpu.py` runs
//! in the Python reference emulator, so the two outputs can be compared.

use std::hint::black_box;
use std::time::Instant;

use trainer8085_lib::cpu::CPU;
use trainer8085_lib::trainer::operations::Trainer;

const ORIGIN: u16 = 0x2000;
const BUFFER: u16 = 0x3000;
const CELLS: usize = 0x50;

/// LXI H,3000 / MVI B,50 / MVI C,20 / loop: MOV A,M / ADD C / MOV M,A /
/// DCR C / JNZ loop / INX H / DCR B / JNZ reload / HLT
const PROGRAM: [u8; 20] = [
    0x21, 0x00, 0x30, // LXI H, 3000H
    0x06, 0x50, // MVI B, 50H
    0x0E, 0x20, // MVI C, 20H
    0x7E, // MOV A, M
    0x81, // ADD C
    0x77, // MOV M, A
    0x0D, // DCR C
    0xC2, 0x07, 0x20, // JNZ 2007H
    0x23, // INX H
    0x05, // DCR B
    0xC2, 0x05, 0x20, // JNZ 2005H
    0x76, // HLT
];

struct CpuSummary {
    reason: &'static str,
    steps: u64,
    cycles: u64,
    checksum: u64,
}

fn run_program() -> CpuSummary {
    let mut cpu = CPU::default();
    cpu.mem.load(ORIGIN, &PROGRAM);
    cpu.regs.pc = ORIGIN;
    let result = cpu.run(2_000_000, 60.0);
    let mut checksum: u64 = cpu.regs.a as u64;
    for offset in 0..CELLS {
        checksum += cpu.mem.read(BUFFER.wrapping_add(offset as u16)) as u64;
    }
    checksum += result.cycles;
    CpuSummary {
        reason: result.reason,
        steps: result.steps,
        cycles: result.cycles,
        checksum,
    }
}

fn trainer_run() -> (String, u64) {
    let mut trainer = Trainer::new();
    let mut press = |key: &str| {
        black_box(trainer.press_key(key));
    };
    press("rel");
    for ch in "2000".chars() {
        press(&ch.to_string());
    }
    press("memc");
    for byte in PROGRAM {
        press(&format!("{:02X}", byte)[0..1]);
        press(&format!("{:02X}", byte)[1..2]);
        press("memc");
    }
    press("del");
    for ch in "2000".chars() {
        press(&ch.to_string());
    }
    press("fill");
    let state = trainer.state_dict();
    let display = state["display_text"].as_str().unwrap_or("").to_string();
    let sum: u64 = (0..CELLS)
        .map(|offset| trainer.cpu.mem.read(BUFFER.wrapping_add(offset as u16)) as u64)
        .sum();
    (display, trainer.cpu.regs.a as u64 + sum)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let runs: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(500);
    let trainer_runs: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30);

    // Warm-up.
    let warm = run_program();
    assert_eq!(warm.reason, "halted");
    assert_eq!(warm.steps, 13_123);

    let started = Instant::now();
    let mut steps = 0u64;
    let mut cycles = 0u64;
    let mut last = CpuSummary {
        reason: "",
        steps: 0,
        cycles: 0,
        checksum: 0,
    };
    for _ in 0..runs {
        last = run_program();
        debug_assert_eq!(last.reason, "halted");
        steps += last.steps;
        cycles += last.cycles;
    }
    let elapsed = started.elapsed().as_secs_f64();
    let steps_f = steps as f64;

    println!(
        "rust_cpu runs={} steps={} cycles={} reason={} steps_per_sec={:.0} ns_per_step={:.2} mips={:.2} checksum={} seconds={:.4}",
        runs,
        steps,
        cycles,
        last.reason,
        steps_f / elapsed,
        elapsed * 1e9 / steps_f,
        steps_f / elapsed / 1e6,
        last.checksum,
        elapsed
    );

    // Trainer key-entry + GO benchmark (includes a full state snapshot per key press).
    let (warm_display, _warm_sum) = trainer_run();
    assert_eq!(warm_display, "2014 10");
    let started = Instant::now();
    let mut display = String::new();
    let mut sum = 0u64;
    for _ in 0..trainer_runs.max(1) {
        let (d, s) = trainer_run();
        display = d;
        sum = s;
    }
    let elapsed = started.elapsed().as_secs_f64();
    let per_run_ms = elapsed * 1e3 / trainer_runs.max(1) as f64;
    println!(
        "rust_trainer runs={} display=\"{}\" memory_sum={} ms_per_program={:.3} programs_per_sec={:.1}",
        trainer_runs,
        display,
        sum - 0x10,
        per_run_ms,
        1e3 / per_run_ms
    );
}
