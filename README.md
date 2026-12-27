# Intel 8085 Trainer Kit Simulator

A browser-based Intel 8085 Microprocessor Trainer Kit for engineering laboratories. The front end looks and works like the physical trainer: a red seven-segment LED display, a maroon display bezel on a green PCB, and a 28-key keypad with pink function keys and near-black hex keys. It runs locally and on Render's free tier.

The processor is a real Python emulator. All registers, flags, memory, instruction execution, cycle counts and examination marking run on the Python side. The browser sends key presses over a WebSocket and only draws what the backend reports.

There are exactly two primary modes:

1. **Trainer Kit** — the trainer hardware only: header, mode tabs and the virtual trainer board.
2. **Exam Mode** — the same physical trainer hardware, used for a timed examination. No examination panel is shown; the backend blocks debug actions while an exam is active.

---

## 1. Requirements

- Python 3.11 or newer (tested on Python 3.14 on Windows).
- A modern browser with WebSocket support.
- On Windows, use `py` if `python` is not set up. On Linux/macOS use `python3`.

Runtime dependencies are listed in `requirements.txt`:

- `fastapi` — HTTP and WebSocket server.
- `uvicorn[standard]` — ASGI server, includes `websockets`.

Test dependencies are listed in `requirements-dev.txt` (`pytest` and `httpx`).

## 2. Setup

Open a terminal in the project folder.

```bash
# Windows (user install; no administrator rights needed)
py -m pip install --user -r requirements-dev.txt

# Linux / macOS
python3 -m pip install --user -r requirements-dev.txt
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

The server binds to loopback only (`127.0.0.1`) in this local command. Every WebSocket connection creates its own emulator session: its own 8085 CPU, registers, flags, 64 KB memory, trainer state and exam state. Open tabs and other visitors never share CPU or memory. If the connection drops, the page reconnects automatically and starts a fresh session; the old session is released when its socket closes.

## 4. Run the automated tests

```bash
py -m pytest backend/tests -q
```

The suite covers:

- 8085 registers, flag bits, 64 KB memory, 16-bit wrap, arithmetic, logical, rotate, branch, call/return, stack, `DAA`, interrupts, `RIM`/`SIM`, and all 246 documented opcodes (`test_emulator.py`).
- Assembler directives (`ORG`, `DB`, `DW`, `DS`, `EQU`, `END`), labels, forward references, number formats, every mnemonic, and diagnostics (`test_assembler.py`).
- 28-key layout, SHIFT latch and held SHIFT, display model and segment map, `EXMEM`/`DATA`, `GO`/`FILL`, `SI`, `EXREG`, `NEXT`/`PRE`, block commands, examples, and Exam Mode key restriction (`test_trainer.py`).
- Exam start, navigation, sanitised state (no expected answers before submission), timing, partial marking from real CPU/memory state, and finish/exit (`test_exam.py`).
- HTTP routes, `/health`, static assets, full WebSocket Trainer and Exam flows, backend blocking of panels during an exam, fresh sessions on reconnect, and isolation between two visitors (`test_session.py`).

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

The screen shows the compact header, the two mode tabs, the trainer board, the opcode reference panel below it and a minimal status footer. The board holds the seven-segment display, SHIFT lamp and the 4 x 7 keypad. The system, execution, clock, register, memory and assembly panels were removed; the hardware and the read-only opcode reference are the only surfaces. The backend still keeps the emulator, memory, assembler and panel actions for the API and tests.

### 8085 OPCODE REFERENCE

Trainer Kit shows a compact **8085 OPCODE REFERENCE** panel beside the trainer board. On screens 900px and wider the board sits on the left and the panel is a full-height column on the right: the page does not scroll, the board stays still, and only the table scrolls. Below 900px (tablets and phones) the panel stacks under the board, the board fills the width, and the table keeps its own scroll area. The panel is built only while Trainer Kit is active and is removed from the page in Exam Mode, so Exam Mode keeps exactly the hardware layout with no reserved space.

The table has the columns `HEX OPCODE`, `MNEMONIC`, `OPERAND` and `CATEGORY`. Search filters instantly and is case-insensitive across opcode, mnemonic, operand and category. The Clear button resets the search, column headers sort the rows, the entry count always shows the number of matching rows, and a message is shown when nothing matches.

The data is in `frontend/js/opcode-data.js` (246 entries) and was read from the scanned `INSTRUCTION SET FOR 8085 MICROPROCESSOR` pages (VMC-850X User's Manual, pages 1-4 of the supplied `hex code.pdf`). Hex values, mnemonics and operand notation follow the printed table. The category column uses the standard 8085 instruction groups. The reference is a read-only lookup: it does not touch the CPU, memory, keypad or WebSocket session.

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

**Example programs in the backend**

The six examples are stored in `backend/trainer/examples.py`: add two 8-bit numbers, subtract two 8-bit numbers, 2's complement, largest of an array, sum of an array, and 8-bit multiplication by repeated addition. The example list is still available from `/api/examples`, but the trainer screen has no panel to load it; enter programs through the keypad.

## 7. Exam Mode

Click **Exam Mode** in the header. The screen keeps the same hardware, header and footer. There is no question text, timer, mark display, navigation or submit button. The backend exam session is still used and keeps its question bank, timer, marking and sanitised state, but this UI does not show it.

- Entering Exam Mode starts a backend exam session silently, so the keypad works. If an exam was already active (for example after a page reload), the page returns to that session.
- The student operates the processor only with the virtual keypad and display.
- The backend rejects panel, memory-base and assembler messages while an exam is active.
- When the 20-minute limit ends, the page learns from the backend that the exam is over. The keypad locks and the footer shows that the exam time is over.
- Leaving Exam Mode through the header asks for confirmation and ends the backend exam. The trainer resets.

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
  index.html               Page shell: header, mode tabs, hardware, status footer
  favicon.ico              Browser favicon (from the 8085 app icon)
  site.webmanifest         App name, theme colour and install icons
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
  js/app.js                WebSocket, reconnect, mode switching, lock logic
  assets/icons/
    brand/                 app-icon.png, app-icon-light.png (for dark UI),
                           app-icon-dark.png (for light backgrounds), favicons, touch icon
    navigation/            trainer-kit.png, exam-mode.png
    hardware/              processor, memory, registers, assembly, seven-segment,
                           hexadecimal-keypad, digital-electronics, hardware-simulation
requirements.txt           Runtime dependencies (installed by Render)
requirements-dev.txt       Test dependencies (pytest, httpx)
render.yaml                Render Blueprint: free Python Web Service, health check /health
README.md
```

### Icons

The header, browser favicon, Apple touch icon and web manifest icons use the Gemini-generated 8085 chip image (`frontend/assets/icons/brand/app-icon*.png`, `favicon-16.png`, `favicon-32.png`, `favicon-512.png`, `favicon.ico` and `apple-touch-icon.png`), resized from the supplied square image. The Trainer Kit and Exam Mode navigation icons, status footer and hardware use the remaining icon sets. Replace a file with a higher-resolution PNG of the same name to upgrade it without code changes.

Scrollbars in the page and the opcode table use the dark theme colours (`main.css`): a near-black track with a charcoal thumb.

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
- **Advanced monitor commands.** Sequences that are less certain for this trainer family are kept in one table (`CMD_SPECS` and handlers in `backend/trainer/operations.py`): `FILL`, block move (`B.M.`/`REL`), compare (`MEMC`), insert (`INS`/`INSD`), delete (`DEL`/`DELD`) and string search (`STRNG`). Fields advance automatically when full. `FILL` runs GO only in the GO prompt; elsewhere it starts a fill range. `MEMC` shows `PASS` or `FAIL`.
- **`INSD/DATA` and `DELD/DATA`.** Direct press is `DATA` (examine/enter memory). Shifted press is `INSD` or `DELD`.
- **Safety limits.** A GO run stops after 1,000,000 steps or about 2 seconds, whichever comes first, so an infinite loop cannot freeze the server.
- **Separate sessions.** Each WebSocket connection gets a new emulator session. Two tabs or two visitors do not see each other's CPU, memory or exam. Sessions live only in that connection's memory and are released when it disconnects. Refreshing the page or reconnecting after a sleep starts a new session; previous work in that tab is not restored.
- **Persistence.** RAM and exam state live in memory only. Restarting the server clears them. The removed panel actions (load/save assembly, run, step, halt, set clock, initialize) remain in the WebSocket API for tests and tools.

## 10. Deploy on Render (free tier)

The repository contains `render.yaml` (a Render Blueprint) for one free Python Web Service:

- Runtime: Python (`PYTHON_VERSION` = `3.12.6`).
- Branch: `main`.
- Build command: `pip install -r requirements.txt`.
- Start command: `uvicorn backend.main:app --host 0.0.0.0 --port $PORT`.
- Health check path: `/health` (also `/api/health`).
- Plan: `free`. No database, disk or paid service is used.

Steps:

1. Push the repository to GitHub.
2. In Render, choose **New + → Blueprint**, select the repository and apply it. Render creates `8085-trainer-kit-simulator` from `render.yaml`.
3. Wait for the build to finish. Open the service URL shown by Render (`https://<service-name>.onrender.com`).

Render sets `PORT` at runtime. The frontend uses same-origin URLs only: HTTP and static assets load from the page origin, and the WebSocket uses `wss://` when the page is HTTPS. No hardcoded localhost URL is used.

Free-tier behaviour:

- The service sleeps after about 15 minutes without traffic. The first request after that starts a cold start of about 30-60 seconds. Reload the page if the first request times out.
- The filesystem is ephemeral and memory is small. RAM and exam state are kept only in each connection's Python session, which is released on disconnect.
- Render restarts close WebSockets. The page reconnects on its own, with a fresh session.
- Do not store secrets in the repository. No environment secrets are needed for this app.

