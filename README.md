# Intel 8085 Trainer Kit Simulator

A native Windows desktop Intel 8085 Microprocessor Trainer Kit for engineering laboratories. The front end looks and works like the physical trainer: a red seven-segment LED display, a maroon display bezel on a green PCB, and a 28-key keypad with pink function keys and near-black hex keys. It runs fully offline as a single Windows application.

The processor is a native Rust emulator inside a Tauri 2 shell. The existing HTML/CSS/vanilla JS front end is bundled into the application; key presses, display updates, the 8085 CPU, memory, assembler, trainer monitor and exam marking all run in Rust in the same process. No Python, FastAPI, Uvicorn, Node, local web server or Electron is used at runtime.

There are exactly two primary modes:

1. **Trainer Kit** — the trainer hardware, the mode tabs, the 8085 opcode reference panel and the status footer.
2. **Exam Mode** — the same physical trainer hardware, used for a timed examination. No examination panel is shown; the backend blocks debug actions while an exam is active.

---

## 1. Requirements

To run the built application:

- Windows 10 or 11 (x64).
- Microsoft Edge WebView2 Runtime. It is already present on current Windows 10/11 systems; the installer also embeds the WebView2 bootstrapper.

To build from source:

- Windows 10/11 with the MSVC build tools (Visual Studio Build Tools or Visual Studio with the C++ workload).
- Rust stable (MSVC toolchain, tested with rustc 1.101).
- Node.js and npm (only used to run the Tauri CLI; the app itself has no Node runtime).
- Network access on the first build only, to download Cargo crates and the NSIS bundling tools.

The Python reference implementation in `backend/` is kept only for equivalence checks and as a readable reference. It is not part of the desktop application. Running its tests needs Python 3.11+ and `pytest` (`requirements-dev.txt`).

## 2. Run the built application

The build outputs are:

| File | Purpose |
|---|---|
| `src-tauri/target/release/trainer8085.exe` | Portable desktop executable. Start it directly. |
| `src-tauri/target/release/bundle/nsis/8085 Trainer Kit Simulator_1.0.0_x64-setup.exe` | NSIS installer (per-user install, no administrator rights needed). |

The installer creates Start menu and desktop shortcuts for **8085 Trainer Kit Simulator**. Uninstall it from Windows Settings → Apps.

## 3. Build from source

Open a terminal in the repository root.

```bash
# Debug build of the desktop app (front end is served from frontend/)
npx --yes @tauri-apps/cli@^2 dev

# Release executable and NSIS installer
npx --yes @tauri-apps/cli@^2 build --bundles nsis
```

`cargo` alone also builds the application binary:

```bash
cargo build --release --manifest-path src-tauri/Cargo.toml
```

The release profile in `src-tauri/Cargo.toml` is tuned for size: `opt-level = "s"`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`, `incremental = false`.

The application loads the front end from `frontend/` (Tauri `frontendDist: "../frontend"`, `withGlobalTauri: true`, capability `core:default`). Tauri commands are called with `window.__TAURI__.core.invoke`; no Tauri events are used, and every command returns the full state snapshot.

## 4. Automated tests and benchmarks

```bash
# Rust backend tests (CPU, assembler, trainer, exam, session, Python equivalence)
cd src-tauri
cargo test

# Python reference tests (kept only for the legacy reference backend)
python -m pytest backend/tests -q

# Python vs Rust benchmark (same 8085 program in both emulators)
python scripts/benchmark_cpu.py 20 20
cargo run --release --bin bench_cpu -- 1000 60

# Startup time and idle memory of the built executable (Windows PowerShell)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/measure_app.ps1
```

The Rust suite covers:

- 8085 registers, flag bits, 64 KB memory, 16-bit wrap, arithmetic, logical, rotate, branch, call/return, stack, `DAA`, interrupts, `RIM`/`SIM`, and all 246 documented opcodes (`tests/cpu_tests.rs`).
- Assembler directives (`ORG`, `DB`, `DW`, `DS`, `EQU`, `END`), labels, forward references, number formats, every mnemonic, and diagnostics (`tests/assembler_tests.rs`).
- 28-key layout, SHIFT latch and held SHIFT, display model and segment map, `EXMEM`/`DATA`, `GO`/`FILL`, `SI`, `EXREG`, `NEXT`/`PRE`, block commands, examples, and Exam Mode key restriction (`tests/trainer_tests.rs`).
- Exam start, navigation, sanitised state (no expected answers before submission), timing, partial marking from real CPU/memory state, and finish/exit (`tests/exam_tests.rs`).
- Tauri command layer and JSON message dispatch (`tests/session_tests.rs`).
- Equivalence with the original Python emulator: single-step opcode cases, assembled programs and trainer key sequences are replayed and compared against fixtures in `tests/fixtures/equivalence.json` (`tests/equivalence.rs`).

The fixture is regenerated from the Python reference with:

```bash
python scripts/generate_equivalence_fixture.py
```

## 5. Hardware layout

The keypad is a 7-column by 4-row grid. The bottom label on a key is the direct function. The top label is the SHIFT function.

| Row | Keys | | | | | | |
|---|---|---|---|---|---|---|---|
| 1 | `RESET` | `VCT / INT` | `SHIFT` | `C` | `D` | `E` | `F` |
| 2 | `EXREG / SI` | `INSD / DATA` | `DELD / DATA` | `8 / H` | `9 / L` | `A` | `B` |
| 3 | `REL / EXMEM` | `INS / B.M.` | `DEL / GO` | `4 / PCH` | `5 / PCL` | `6 / SPH` | `7 / SPL` |
| 4 | `STRNG / PRE` | `MEMC / NEXT` | `FILL` | `0` | `1` | `2 / CRT` | `3 / I` |

Direct functions are `INT`, `DATA`, `DATA`, `SI`, `EXMEM`, `B.M.`, `GO`, `PRE`, `NEXT`. SHIFT functions are `VCT`, `INSD`, `DELD`, `EXREG`, `REL`, `INS`, `DEL`, `STRNG`, `MEMC`.

### SHIFT

- Hold the keyboard **Shift** key: the upper labels become bright, the lower labels dim, and the SHIFT lamp lights. The next function key uses its shifted (upper) function.
- Or click the trainer **SHIFT** key once to latch SHIFT. Click it again, or press and release keyboard Shift, to cancel.
- Hex keys always type their digit. The one exception is the EXREG register view: `Shift`+`8`, `9`, `4`, `5`, `6`, `7`, `3` select `H`, `L`, `PC`, `PC`, `SP`, `SP`, `I`.

### Seven-segment display

The display has six digits: four address digits and two data digits. Each digit is seven real segments. Lit segments glow bright red; unlit segments stay visible as dim ghost segments. The display uses uppercase hex plus trainer characters such as `C`, `H`, `L`, `P`, `F`, `A`, `b`, `d`, `r`, `o`, `n`, `t`, `U`, `E`, `S`, `I`, and `-`.

### Keyboard map

| Keyboard | Trainer key |
|---|---|
| `0`–`9`, `A`–`F` (and numpad) | Hex digit |
| `Shift` (hold) | SHIFT |
| `Esc` | RESET |
| `V` | VCT / INT |
| `Q` | INSD / DATA |
| `W` | DELD / DATA |
| `M` | REL / EXMEM |
| `J` | INS / B.M. |
| `G` | DEL / GO |
| `P` | STRNG / PRE |
| `N` | MEMC / NEXT |
| `X` | EXREG / SI |
| `Enter` | FILL |

Keys typed into text fields are not sent to the trainer. SHIFT is released when the window loses focus.

## 6. Trainer Kit mode

The screen shows the compact header, the two mode tabs, the trainer board, the opcode reference panel beside it and a minimal status footer. The board holds the seven-segment display, SHIFT lamp and the 4 x 7 keypad. The system, execution, clock, register, memory and assembly panels were removed; the hardware and the read-only opcode reference are the only surfaces. The backend still keeps the emulator, memory, assembler and panel actions for the API and tests.

### 8085 OPCODE REFERENCE

Trainer Kit shows a compact **8085 OPCODE REFERENCE** panel beside the trainer board. On screens 900px and wider the board sits on the left and the panel is a full-height column on the right: the page does not scroll, the board stays still, and only the table scrolls. Below 900px (tablets and phones) the panel stacks under the board, the board fills the width, and the table keeps its own scroll area. The panel is built only while Trainer Kit is active and is removed from the page in Exam Mode, so Exam Mode keeps exactly the hardware layout with no reserved space.

The table has the columns `HEX OPCODE`, `MNEMONIC`, `OPERAND` and `CATEGORY`. Search filters instantly and is case-insensitive across opcode, mnemonic, operand and category. The Clear button resets the search, column headers sort the rows, the entry count always shows the number of matching rows, and a message is shown when nothing matches.

The data is in `frontend/js/opcode-data.js` (246 entries) and was read from the scanned `INSTRUCTION SET FOR 8085 MICROPROCESSOR` pages (VMC-850X User's Manual, pages 1-4 of the supplied `hex code.pdf`). Hex values, mnemonics and operand notation follow the printed table. The category column uses the standard 8085 instruction groups. The reference is a read-only lookup: it does not touch the CPU, memory, keypad or backend session.

### Verified operating sequences

These follow the lab-manual sequences used by this trainer family.

**Enter data or program bytes**

1. Press `EXMEM` (direct key `REL / EXMEM`).
2. Type the 4-digit address, for example `2050`.
3. Press `NEXT`. The display shows the current contents at that address.
4. Type the 2-digit data byte, for example `49`. It is written at the address.
5. Press `NEXT` to advance and enter the next byte. Repeat.

Typing data before the first `NEXT` also writes at the address. `PRE` moves to the previous address.

**Run a program**

1. Press `GO` (direct key `DEL / GO`).
2. Type the 4-digit start address, for example `2000`.
3. Press `FILL`. The CPU runs until `HLT`, `RST 5`, an illegal opcode, or the safety limit.
4. The display then shows PC and register A. `EXMEM` inspects memory; `RESET` returns to the prompt.

`RST 5` (`0xEF`) is caught by the trainer monitor in GO/SI and means "return to monitor". Inside the CPU emulator, `RST 5` keeps its normal 8085 vector behaviour.

**Single step**

1. Press `SI` (direct key `EXREG / SI`).
2. Type the 4-digit start address. The first instruction is fetched but not executed yet; the display shows the address and the opcode at PC.
3. Each later `SI` press executes one instruction at PC and shows the new PC and the next opcode (or A after `HLT`).

**Examine or change registers**

1. Press `SHIFT` (or hold keyboard Shift), then press `EXREG`.
2. Use `NEXT` and `PRE` to move through `A, B, C, D, E, H, L, F, PC, SP, I`. `I` is the interrupt mask with the interrupt-enable bit in bit 3.
3. Type the full hex value, then press `NEXT` or `PRE` to write it.
4. Use `Shift`+`8/9/4/5/6/7/3` to jump to `H`, `L`, `PC`, `PC`, `SP`, `SP`, `I`.

**Example programs**

The six examples are stored in `src-tauri/src/trainer/examples.rs` (and in `backend/trainer/examples.py` for the reference): add two 8-bit numbers, subtract two 8-bit numbers, 2's complement, largest of an array, sum of an array, and 8-bit multiplication by repeated addition. The example list is available from the `get_examples` command, but the trainer screen has no panel to load it; enter programs through the keypad.

## 7. Exam Mode

Click **Exam Mode** in the header. The screen keeps the same hardware, header and footer. There is no question text, timer, mark display, navigation or submit button. The exam session is still used and keeps its question bank, timer, marking and sanitised state, but this UI does not show it.

- Entering Exam Mode starts an exam session silently, so the keypad works.
- The student operates the processor only with the virtual keypad and display.
- The backend rejects panel, memory-base and assembler commands while an exam is active.
- When the 20-minute limit ends, the app learns from the backend that the exam is over. The keypad locks and the footer shows that the exam is over.
- Leaving Exam Mode through the header asks for confirmation and ends the exam. The trainer resets.

## 8. Architecture

```
Tauri 2 shell (src-tauri/src/main.rs, lib.rs)
  └─ WebView2 shows the bundled frontend/ (index.html, css/, js/)
       └─ frontend/js/app.js  →  window.__TAURI__.core.invoke(<command>, <args>)
            └─ src-tauri/src/commands.rs (Tauri commands, typed JSON in/out)
                 └─ session.rs  ClientMessage enum + handle_message / handle_json
                      ├─ trainer/operations.rs  Trainer monitor state machine (owns the CPU)
                      │    └─ cpu/  CPU interpreter, 64 KB memory, registers, flags, decoder
                      ├─ exam/exam_manager.rs  ExamManager (owns the Trainer)
                      │    ├─ exam/question_bank.rs  6 questions, 29 marks
                      │    └─ exam/evaluator.rs      Partial marking from CPU/memory state
                      └─ assembler.rs  Two-pass 8085 assembler
```

- Tauri state is one `Mutex<AppSession>`; `AppSession` owns the `ExamManager`, which owns the `Trainer`, which owns the `CPU`. One desktop window has one session.
- The frontend serialises requests in a promise queue and replaces the whole view from each returned state snapshot.
- Commands: `init_app`, `get_state`, `ping`, `press_key`, `set_shift`, `set_memory_base`, `panel_action`, `exam_start`, `exam_goto`, `exam_submit`, `exam_status`, `exam_exit`, `dispatch`, `get_examples`.
- `dispatch` accepts the same JSON messages the old WebSocket protocol used (`key`, `shift`, `panel`, `set_memory_base`, `exam_*`) and returns the same response shapes.
- The Rust CPU implements all 246 documented opcodes in a `match` on the opcode. Opcode metadata lives in `cpu/decoder.rs` (`LazyLock<[Option<OpcodeInfo>; 256]>`). Undocumented opcodes (`08, 10, 18, 28, 38, CB, D9, DD, ED, FD`) raise an illegal-instruction error. The fetched bytes buffer is cleared at the start of each step.
- No Tauri events are used. Every command returns the full state, so the UI has no separate event stream to keep in sync.

### JSON message protocol (used by the `dispatch` command and the tests)

| Sent by browser | Purpose |
|---|---|
| `{"type":"key","key":"<id>"}` | Press a trainer key |
| `{"type":"shift","down":true/false}` | Hold or release SHIFT |
| `{"type":"panel","action":"reset\|initialize\|run\|step\|halt\|set_clock\|load_asm", ...}` | Trainer panel action (blocked in exam) |
| `{"type":"set_memory_base","base":<0..65280>}` | Scroll memory window (blocked in exam) |
| `{"type":"exam_start"}` | Start the exam |
| `{"type":"exam_goto","index":<n>}` | Move to a question |
| `{"type":"exam_submit"}` | Submit the current question |
| `{"type":"exam_status"}` | Refresh timer/state (auto-submits at timeout) |
| `{"type":"exam_exit"}` | Leave the exam and reset the trainer |

Responses are `init`, `state`, `exam`, `exam_exit`, `assembled` or `error`. While an exam is active, trainer state sent to the browser contains only the display, SHIFT, status, halted flag and revision. It has no registers or memory.

## 9. Project structure

```
src-tauri/
  Cargo.toml               Package, Tauri dependency, release profile
  tauri.conf.json          Window, bundle (NSIS), frontendDist, global Tauri
  capabilities/default.json  core:default permission
  icons/                   App icons (32, 64, 128, 128@2x, icon.ico, icon.png)
  src/
    main.rs                Desktop entry point
    lib.rs                 Tauri builder, command registration, AppSession state
    commands.rs            Tauri commands
    session.rs             ClientMessage enum, handle_message / handle_json
    state.rs               AppSession
    assembler.rs           Two-pass 8085 assembler and JSON result
    cpu/
      mod.rs               CPU interpreter, step/run, interrupts, execute dispatch
      decoder.rs           Opcode table, formatting, disassembler (246 opcodes)
      registers.rs         Register file and pairs
      flags.rs             S, Z, AC, P, CY flag helpers
      memory.rs            64 KB memory with 16-bit wrap
    trainer/
      operations.rs        Trainer monitor, SHIFT, keypad handling, state snapshots
      display.rs           Six-digit display model and valid characters
      keypad.rs            28-key layout, labels, SHIFT mapping
      examples.rs          Six example programs
    exam/
      question_bank.rs     Questions and expected checks
      evaluator.rs         Partial marking from CPU/memory state
      exam_manager.rs      Exam start, navigation, timer, submission, summary
    bin/bench_cpu.rs       CPU and trainer benchmark binary
  tests/
    cpu_tests.rs, assembler_tests.rs, trainer_tests.rs, exam_tests.rs,
    session_tests.rs, equivalence.rs, common/mod.rs, fixtures/equivalence.json
frontend/
  index.html               Page shell: header, mode tabs, hardware, status footer
  favicon.ico              Favicon (from the 8085 app icon)
  site.webmanifest         App name, theme colour and icons
  css/main.css             Laboratory theme, layout, PCB, LED display, keypad, footer
  css/trainer.css          Trainer Kit layout (hardware plus opcode reference)
  css/exam.css             Exam Mode placeholder (same hardware layout)
  css/boot.css             Boot screen shown while the trainer hardware loads
  css/opcodes.css          Opcode reference panel styles
  js/display.js            Seven-segment display renderer and segment map
  js/keypad.js             Hardware DOM builder, SHIFT/display state
  js/keyboard.js           Physical keyboard mapping and held SHIFT
  js/exam.js               Silent exam start, timeout check, no exam panel
  js/opcode-data.js        246-entry 8085 opcode dataset, search and sort helpers
  js/opcodes.js            Opcode reference panel: mount/unmount, table, search, sort
  js/app.js                Tauri command bridge, request queue, mode switching, lock logic
  assets/icons/            Brand, navigation and hardware icon sets
backend/                   Legacy Python reference (not used by the desktop app)
  emulator/                CPU, decoder, registers, flags, memory, assembler
  trainer/                 Keypad, display, operations, examples
  exam/                    Question bank, evaluator, exam manager
  tests/                   pytest suite for the reference backend
scripts/
  generate_equivalence_fixture.py   Regenerate tests/fixtures/equivalence.json
  benchmark_cpu.py                  Python side of the CPU/trainer benchmark
  measure_app.ps1                   Startup time and idle memory of trainer8085.exe
  measure_running.ps1               Per-process memory of a running trainer8085.exe
```

### Icons

The header, favicon, Apple touch icon and web manifest icons use the Gemini-generated 8085 chip image (`frontend/assets/icons/brand/app-icon*.png`, `favicon-16.png`, `favicon-32.png`, `favicon-512.png`, `favicon.ico` and `apple-touch-icon.png`), resized from the supplied square image. The desktop application icons in `src-tauri/icons/` were generated from `favicon-512.png` with `npx @tauri-apps/cli icon`. The Trainer Kit and Exam Mode navigation icons, status footer and hardware use the remaining icon sets. Replace a file with a higher-resolution PNG of the same name to upgrade it without code changes.

Scrollbars in the page and the opcode table use the dark theme colours (`main.css`): a near-black track with a charcoal thumb.

## 10. Notes and documented choices

- **Opcodes.** All 246 documented 8085 opcodes are implemented. Undocumented opcodes raise an illegal-instruction error. The flag register uses the 8085 fixed-bit layout: `S Z 0 AC 0 P 1 CY`; F resets to `02H`.
- **Advanced monitor commands.** Sequences that are less certain for this trainer family are kept in one table in `trainer/operations.rs`: `FILL`, block move (`B.M.`/`REL`), compare (`MEMC`), insert (`INS`/`INSD`), delete (`DEL`/`DELD`) and string search (`STRNG`). Fields advance automatically when full. `FILL` runs GO only in the GO prompt; elsewhere it starts a fill range. `MEMC` shows `PASS` or `FAIL`.
- **`INSD/DATA` and `DELD/DATA`.** Direct press is `DATA` (examine/enter memory). Shifted press is `INSD` or `DELD`.
- **Safety limits.** A GO run stops after 1,000,000 steps or about 2 seconds, whichever comes first, so an infinite loop cannot freeze the application.
- **Sessions.** One window has one session. Closing the window discards it. RAM and exam state live in memory only; restarting the app clears them.
- **Removed panel actions.** The removed panel actions (load/save assembly, run, step, halt, set clock, initialize) remain available through `panel_action` and `dispatch` for tests and tools.
- **Legacy Python reference.** `backend/` keeps the emulator, assembler, trainer, exam modules and their pytest suite so the Rust port can be compared against the original. Its FastAPI server, WebSocket session layer, Render configuration and runtime requirements were removed. It is not needed to build or run the desktop app.
