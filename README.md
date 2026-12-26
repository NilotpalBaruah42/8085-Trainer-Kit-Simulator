# Intel 8085 Trainer Kit Simulator

A local, browser-based Intel 8085 Microprocessor Trainer Kit for engineering laboratories. The front end looks and works like the physical trainer: a red seven-segment LED display, a maroon display bezel on a green PCB, and a 28-key keypad with pink function keys and maroon hex keys.

The processor is a real Python emulator. All registers, flags, memory, instruction execution, cycle counts and examination marking run on the Python side. The browser sends key presses over a WebSocket and only draws what the backend reports.

There are exactly two primary modes:

1. **Trainer Kit** — the full trainer with System, Execution and Clock panels, Registers, Memory, and an 8085 assembly editor.
2. **Exam Mode** — the same physical trainer keypad and display, used for a timed examination. Debug panels and shortcuts are removed from the screen and blocked by the backend.

---

## 1. Requirements

- Python 3.11 or newer (tested on Python 3.14 on Windows).
- A modern browser with WebSocket support.
- On Windows, use `py` if `python` is not set up. On Linux/macOS use `python3`.

Dependencies are listed in `requirements.txt`:

- `fastapi` — HTTP and WebSocket server.
- `uvicorn[standard]` — ASGI server, includes `websockets`.
- `pytest` and `httpx` — automated tests and HTTP test client.

## 2. Setup

Open a terminal in the project folder.

```bash
# Windows (user install; no administrator rights needed)
py -m pip install --user -r requirements.txt

# Linux / macOS
python3 -m pip install --user -r requirements.txt
```

An optional virtual environment is also fine:

```bash
py -m venv .venv
.venv\Scripts\activate        # Windows
source .venv/bin/activate     # Linux / macOS
py -m pip install -r requirements.txt
```

## 3. Run the simulator

```bash
py -m uvicorn backend.main:app --host 127.0.0.1 --port 8000
```

Direct execution also works (set `PORT` to change the port):

```bash
py backend/main.py
```

Open <http://127.0.0.1:8000> in a browser.

The server binds to loopback only (`127.0.0.1`), so it is local to this computer. One local user is assumed. All open browser tabs share one trainer session and one exam session. If the connection drops, the page reconnects and resynchronises automatically.

## 4. Run the automated tests

```bash
py -m pytest backend/tests -q
```

The suite covers:

- 8085 registers, flag bits, 64 KB memory, 16-bit wrap, arithmetic, logical, rotate, branch, call/return, stack, `DAA`, interrupts, `RIM`/`SIM`, and all 246 documented opcodes (`test_emulator.py`).
- Assembler directives (`ORG`, `DB`, `DW`, `DS`, `EQU`, `END`), labels, forward references, number formats, every mnemonic, and diagnostics (`test_assembler.py`).
- 28-key layout, SHIFT latch and held SHIFT, display model and segment map, `EXMEM`/`DATA`, `GO`/`FILL`, `SI`, `EXREG`, `NEXT`/`PRE`, block commands, examples, and Exam Mode key restriction (`test_trainer.py`).
- Exam start, navigation, sanitised state (no expected answers before submission), timing, partial marking from real CPU/memory state, and finish/exit (`test_exam.py`).
- HTTP routes, static assets, full WebSocket Trainer and Exam flows, backend blocking of panels during an exam, and reconnect resynchronisation (`test_session.py`).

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
| `F9` | Run (Trainer Kit only) |
| `F8` | Step (Trainer Kit only) |
| `Ctrl`+`R` | Trainer Reset (Trainer Kit only) |

Keys typed into the assembly editor, file dialogs, selects and other text fields are not sent to the trainer. SHIFT is released when the window loses focus.

## 6. Trainer Kit mode

The side panels are:

- **System** — Reset (keeps RAM), Initialize (clears all 64 KB RAM and resets), Load Program (`.asm` into editor), Save Program (downloads `program.asm`), and Examples (six ready programs).
- **Execution** — Run (F9, from current PC), Step (F8, one instruction at PC), Halt, Reset (Ctrl+R).
- **Clock** — display of the simulated frequency setting: 500 kHz, 1 MHz, 2 MHz, 3.072 MHz, 6.144 MHz.
- **Registers (Hex)** — `A B C D E H L F PC SP`.
- **Memory (Hex)** — a scrollable view of all 64 KB, eight bytes per row. Scroll to any address; the backend sends that 1 KB window.
- **Program (Assembly)** — editor with line numbers, Tab support, Assemble & Load, and a status line.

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

**Assemble and run an example**

1. Choose an example from the **Examples** list in the System panel. It loads into the editor and assembles.
2. Click **Run (F9)** or press `F9`. For keypad entry, use the memory editor sequences above.
3. Open **Memory** or **Registers** to see the result.

The six examples are: add two 8-bit numbers, subtract two 8-bit numbers, 2's complement, largest of an array, sum of an array, and 8-bit multiplication by repeated addition.

## 7. Exam Mode

Click **Exam Mode** in the top bar. The side panels, debug footer fields, Run/Step/Halt controls and their keyboard shortcuts are removed. The backend also rejects panel, memory-base and assembler requests while an exam is active.

- The exam has 6 questions, 29 marks in total, and a 20-minute timer.
- Each question starts with fresh 64 KB RAM and its own input data shown in the exam bar.
- The student programs the trainer with the physical keypad only, then clicks **Submit Answer** (after a confirmation prompt).
- After a question is submitted, the keypad locks. The student can review the checks and expected/actual values for that question, then move to the next question.
- Moving away from an unanswered question warns that its work will be discarded.
- If time reaches zero, the current question is submitted automatically from the present CPU state and the exam finishes.
- Marking is done by `backend/exam/evaluator.py` from the actual register, flag and memory state. Each check gives partial marks independently.
- Expected answers and checks are only sent to the browser after submission.
- When all questions are submitted (or on timeout), a summary table shows the score, percentage and per-question result. **Finish Exam & Return to Trainer** returns to Trainer Kit and resets the hardware.

Leaving Exam Mode through the top bar during an active exam asks for confirmation and ends the exam. Already submitted answers are scored.

## 8. Project structure

```
backend/
  main.py                  FastAPI app, /api routes, /ws WebSocket, static files
  session.py               Shared AppSession and message handler
  emulator/
    cpu.py                 Intel 8085 CPU: full documented instruction set
    decoder.py             Opcode table and disassembler (246 opcodes)
    registers.py           Register file and pairs
    flags.py               S, Z, AC, P, CY flag helpers
    memory.py              64 KB memory with 16-bit wrap
    assembler.py           Two-pass 8085 assembler
  trainer/
    keypad.py              28-key layout, labels, SHIFT mapping
    display.py             Six-digit display model and valid characters
    operations.py          Trainer monitor, SHIFT, panel actions, state snapshots
    examples.py            Six example programs
  exam/
    question_bank.py       Questions and expected checks (backend only)
    evaluator.py           Partial marking from CPU/memory state
    exam_manager.py        Exam start, navigation, timer, submission, summary
  tests/                   pytest suite (emulator, assembler, trainer, exam, session)
frontend/
  index.html               Page shell and help dialog
  css/main.css             Layout, top bar, PCB, LED display, keypad, dialog
  css/trainer.css          Trainer side panels, memory, editor
  css/exam.css             Exam bar, feedback, summary, compact exam layout
  js/display.js            Seven-segment display renderer and segment map
  js/keypad.js             Hardware DOM builder, SHIFT/display state
  js/keyboard.js           Physical keyboard mapping and held SHIFT
  js/trainer.js            Registers, virtual 64 KB memory, editor, examples
  js/exam.js               Exam start screen, question view, timer, summary
  js/app.js                WebSocket, reconnect, mode switching, lock logic
requirements.txt
README.md
```

### WebSocket protocol

The browser connects to `/ws`. It receives an `init` message with trainer state, exam state and keypad layout. It then sends JSON messages and gets one response per message:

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

## 9. Notes and documented choices

- **Opcodes.** All 246 documented 8085 opcodes are implemented. Undocumented opcodes (`08, 10, 18, 28, 38, CB, D9, DD, ED, FD`) raise an illegal-instruction error. The flag register uses the 8085 fixed-bit layout: `S Z 0 AC 0 P 1 CY`; F resets to `02H`.
- **Exam question bank.** The bank of six questions and their marks lives only in `backend/exam/question_bank.py`. Teachers can edit this file to change questions, input data, checks or marks. Restart the server after edits.
- **Advanced monitor commands.** Sequences that are less certain for this trainer family are kept in one table (`CMD_SPECS` and handlers in `backend/trainer/operations.py`): `FILL`, block move (`B.M.`/`REL`), compare (`MEMC`), insert (`INS`/`INSD`), delete (`DEL`/`DELD`) and string search (`STRNG`). Fields advance automatically when full. `FILL` runs GO only in the GO prompt; elsewhere it starts a fill range. `MEMC` shows `PASS` or `FAIL`.
- **`INSD/DATA` and `DELD/DATA`.** Direct press is `DATA` (examine/enter memory). Shifted press is `INSD` or `DELD`.
- **Safety limits.** A GO run stops after 1,000,000 steps or about 2 seconds, whichever comes first, so an infinite loop cannot freeze the server.
- **One shared session.** The simulator is for one local user. Opening a second tab shows the same trainer and exam. Do not use it as a multi-user network server.
- **Persistence.** RAM and exam state live in memory only. Restarting the server clears them. Programs can be saved to and loaded from `.asm` files with the System panel.
