"""Trainer keypad, SHIFT, display and monitor command tests."""

import pytest

from backend.trainer.examples import EXAMPLES
from backend.trainer.keypad import KEY_ROWS, KEYS, SHIFTED_KEYS, operation_for
from backend.trainer.operations import Trainer
from backend.tests.helpers import enter_bytes, enter_program_and_go, exmem_confirm, press, type_hex

ADD_PROGRAM = [0x21, 0x50, 0x20, 0x7E, 0x23, 0x86, 0x23, 0x77, 0x76]


def setup_add_program(trainer):
    enter_bytes(trainer, 0x2000, ADD_PROGRAM)
    enter_bytes(trainer, 0x2050, [0x49, 0x56])


# ---------------------------------------------------------------------------
# Hardware layout and display
# ---------------------------------------------------------------------------
def test_keypad_layout_matches_required_rows():
    assert KEY_ROWS == [
        ["reset", "vct", "shift", "C", "D", "E", "F"],
        ["exreg", "insd", "deld", "8", "9", "A", "B"],
        ["rel", "ins", "del", "4", "5", "6", "7"],
        ["strng", "memc", "fill", "0", "1", "2", "3"],
    ]
    assert len(KEYS) == 28
    assert [KEYS[k].top for k in KEY_ROWS[0]] == ["", "VCT", "SHIFT", "C", "D", "E", "F"]
    assert [KEYS[k].bottom for k in KEY_ROWS[0]] == ["RESET", "INT", "", "", "", "", ""]
    assert [(KEYS[k].top, KEYS[k].bottom) for k in KEY_ROWS[3][:3]] == [
        ("STRNG", "PRE"), ("MEMC", "NEXT"), ("", "")]
    assert KEYS["fill"].fill_dot is True
    assert set(SHIFTED_KEYS) == {"vct", "exreg", "insd", "deld", "rel", "ins", "del", "strng", "memc"}


def test_button_operation_mapping_is_configurable_and_shift_aware():
    for key in ("vct", "exreg", "insd", "deld", "rel", "ins", "del", "strng", "memc"):
        assert operation_for(key, False) != operation_for(key, True)
    assert operation_for("rel", False) == "EXMEM"
    assert operation_for("rel", True) == "REL"
    assert operation_for("del", False) == "GO"
    assert operation_for("del", True) == "DEL"
    assert operation_for("C", False) == operation_for("C", True) == "HEX"
    assert operation_for("unknown", False) is None


def test_initial_display_registers_and_prompt():
    trainer = Trainer()
    state = trainer.state_dict()
    assert trainer.display.render() == [" ", " ", " ", "C", "0", "8"]
    assert state["display_text"] == "C 08"
    assert state["state"] == "ready"
    assert state["shift"] is False
    assert state["registers"]["SP"] == 0xFFFF and state["registers"]["PC"] == 0x0000
    assert state["registers"]["F"] == 0x02
    assert len(state["memory"]["rows"]) == 32
    assert state["memory"]["rows"][0]["addr"] == 0
    assert state["memory_size"] == 65536
    assert state["clock_hz"] == 2_000_000


def test_display_supports_partial_entry_errors_and_extra_characters():
    trainer = Trainer()
    press(trainer, "rel")
    assert trainer.display.render() == list("----" + "--")
    type_hex(trainer, "20")
    assert trainer.display.render() == list("20----")
    type_hex(trainer, "00")
    assert trainer.display.render() == list("2000" + "00")
    trainer.display.set_raw("PASS  ", "PASS")
    assert trainer.display.render() == list("PASS  ")
    trainer.display.set_raw("FAIL  ", "FAIL")
    assert trainer.display.render() == list("FAIL  ")
    trainer.display.show("20AB", "3-")
    assert trainer.display.render() == list("20AB3-")
    # Unknown characters are blanked instead of breaking the display.
    trainer.display.set_raw("a!b", "x")
    assert trainer.display.render() == [" ", " ", "b", " ", " ", " "]


def test_seven_segment_frontend_has_hex_and_trainer_character_map():
    # The frontend owns segment illumination; check the mapping is present.
    from pathlib import Path

    js = (Path(__file__).resolve().parents[2] / "frontend" / "js" / "display.js").read_text(encoding="utf-8")
    for ch in "0123456789ABCDEF":
        assert f'"{ch}"' in js or f"{ch}:" in js or f"'{ch}'" in js
    assert "segmentsFor" in js or "SEGMENTS" in js


# ---------------------------------------------------------------------------
# SHIFT behaviour
# ---------------------------------------------------------------------------
def test_keyboard_shift_hold_lights_indicator_and_release_restores_mode():
    trainer = Trainer()
    assert trainer.shift_active() is False
    state = trainer.set_shift_held(True)
    assert state["shift"] is True
    assert trainer.press_key("exreg")["state"] == "exreg"  # upper function EXREG
    assert trainer.shift_active() is True
    state = trainer.set_shift_held(False)
    assert state["shift"] is False
    trainer.reset()
    trainer.press_key("exreg")
    assert trainer.state == "si_addr"  # lower function SI again
    assert trainer.display.summary == "---- --"


def test_physical_shift_key_latches_and_is_consumed_by_next_key():
    trainer = Trainer()
    state = trainer.press_key("shift")
    assert state["shift"] is True and state["shift_latched"] is True
    state = trainer.press_key("exreg")
    assert state["state"] == "exreg"
    assert state["shift"] is False and state["shift_latched"] is False
    # SHIFT pressed twice cancels the latch.
    trainer.press_key("shift")
    state = trainer.press_key("shift")
    assert state["shift"] is False
    # RESET clears a latched SHIFT.
    trainer.press_key("shift")
    state = trainer.press_key("reset")
    assert state["shift"] is False and state["state"] == "ready"


def test_shift_changes_command_for_every_dual_function_key():
    # Each shifted key must start a different monitor mode than its direct key.
    for key, expected_shift_state in [
        ("rel", "cmd"), ("ins", "cmd"), ("del", "cmd"), ("strng", "cmd"), ("memc", "cmd"),
        ("insd", "cmd"), ("deld", "cmd"),
    ]:
        trainer = Trainer()
        state = press(trainer, "shift", key)
        assert state["state"] == expected_shift_state
        shifted_cmd = trainer.cmd_name
        assert shifted_cmd is not None
        direct = Trainer()
        press(direct, key)
        # The direct function is different: either another mode, or another command.
        assert direct.state != "cmd" or direct.cmd_name != shifted_cmd
    trainer = Trainer()
    press(trainer, "shift", "vct")
    assert trainer.cpu.pending["RST7.5"] is True
    direct = Trainer()
    press(direct, "vct")
    assert direct.cpu.pending["INTR"] is True
    # SHIFT + hex keys still type the upper-label digits while the key is held.
    trainer = Trainer()
    press(trainer, "rel")
    trainer.set_shift_held(True)
    for ch in "2005":
        press(trainer, ch)
    trainer.set_shift_held(False)
    assert trainer.current_addr == 0x2005 and trainer.state == "exmem"


def test_shift_and_hex_keys_still_type_digits_while_held():
    trainer = Trainer()
    press(trainer, "rel")
    trainer.set_shift_held(True)
    for ch in "2040":
        press(trainer, ch)
    trainer.set_shift_held(False)
    assert trainer.current_addr == 0x2040 and trainer.state == "exmem"


# ---------------------------------------------------------------------------
# EXMEM / DATA / PRE / NEXT
# ---------------------------------------------------------------------------
def test_exmem_sequence_address_next_data_next():
    trainer = Trainer()
    press(trainer, "rel")
    assert trainer.state == "exmem_addr"
    type_hex(trainer, "2000")
    assert trainer.state == "exmem" and trainer.display.summary == "2000 00"
    assert trainer.fresh_addr is True
    press(trainer, "memc")  # documented NEXT after the address
    assert trainer.current_addr == 0x2000 and trainer.state == "exmem"
    assert trainer.fresh_addr is False
    assert trainer.display.summary == "2000 00"
    type_hex(trainer, "3E")
    assert trainer.display.summary == "2000 3E"
    press(trainer, "memc")
    assert trainer.memory.read(0x2000) == 0x3E
    assert trainer.current_addr == 0x2001
    assert trainer.display.summary == "2001 00"
    assert "Wrote 3EH" in trainer.status
    type_hex(trainer, "12")
    press(trainer, "strng")  # PRE writes and moves back
    assert trainer.memory.read(0x2001) == 0x12
    assert trainer.current_addr == 0x2000
    assert trainer.display.summary == "2000 3E"


def test_exmem_typing_data_without_confirm_next_writes_at_address():
    trainer = Trainer()
    press(trainer, "rel")
    type_hex(trainer, "2100")
    type_hex(trainer, "AA")
    press(trainer, "memc")
    assert trainer.memory.read(0x2100) == 0xAA
    assert trainer.current_addr == 0x2101


def test_exmem_partial_and_invalid_inputs():
    trainer = Trainer()
    press(trainer, "rel")
    type_hex(trainer, "2000")
    type_hex(trainer, "A")
    press(trainer, "memc")
    assert trainer.memory.read(0x2000) == 0x00  # one digit is not written
    assert "both hex digits" in trainer.status
    type_hex(trainer, "B")
    press(trainer, "memc")
    assert trainer.memory.read(0x2000) == 0xAB
    # Typing hex at the initial prompt does not modify anything.
    fresh = Trainer()
    press(fresh, "A", "B")
    assert fresh.state == "ready" and fresh.memory.read(0) == 0
    assert "EXMEM" in fresh.status
    # Data key enters the same memory mode.
    press(fresh, "insd")
    assert fresh.state == "exmem_addr"


def test_exmem_start_uses_direct_key_and_pre_goes_back():
    trainer = Trainer()
    press(trainer, "rel")
    type_hex(trainer, "0000")
    press(trainer, "strng")  # PRE from fresh address moves to FFFFH
    assert trainer.current_addr == 0xFFFF
    assert trainer.display.summary == "FFFF 00"


# ---------------------------------------------------------------------------
# GO and single step
# ---------------------------------------------------------------------------
def test_go_address_fill_runs_program_and_halts():
    trainer = Trainer()
    setup_add_program(trainer)
    press(trainer, "del")
    assert trainer.state == "go_addr" and trainer.display.summary == "---- --"
    type_hex(trainer, "2000")
    state = trainer.state_dict()
    assert state["state"] == "go_ready"
    assert state["display_text"] == "2000 21"
    assert "FILL" in state["status"]
    state = trainer.press_key("fill")
    assert state["state"] == "halted" and state["halted"] is True
    assert state["registers"]["A"] == 0x9F
    assert state["registers"]["PC"] == 0x2009
    assert trainer.memory.read(0x2052) == 0x9F
    assert state["display_text"] == "2009 9F"
    assert "HALTED" in state["status"]
    assert state["last_instruction"] == "HLT"
    assert state["cycles"] == 48  # 10 + 7 + 6 + 7 + 6 + 7 + 5
    assert state["last_run"]["reason"] == "halted" and state["last_run"]["steps"] == 7
    # Memory panel follows the program area during execution.
    assert state["memory"]["base"] == 0x1FF0


def test_go_fill_path_is_also_used_with_direct_fill_command_rules():
    trainer = Trainer()
    press(trainer, "del")
    type_hex(trainer, "20")
    # Before the GO address is complete, FILL starts the FILL command, not GO.
    press(trainer, "fill")
    assert trainer.state == "cmd" and trainer.cmd_name == "fill"


def test_rst5_returns_to_monitor_instead_of_running_vectors():
    trainer = Trainer()
    enter_bytes(trainer, 0x2000, [0x3E, 0x55, 0xEF, 0x00])
    press(trainer, "del")
    type_hex(trainer, "2000")
    state = trainer.press_key("fill")
    assert state["state"] == "stopped"
    assert state["registers"]["A"] == 0x55
    assert state["registers"]["PC"] == 0x2003
    assert "RST 5" in state["status"]
    assert state["halted"] is False


def test_single_step_sequence_and_pc_use():
    trainer = Trainer()
    setup_add_program(trainer)
    press(trainer, "exreg")  # direct SI
    assert trainer.state == "si_addr"
    type_hex(trainer, "2000")
    state = trainer.state_dict()
    assert state["state"] == "step"
    assert state["registers"]["PC"] == 0x2003
    assert state["registers"]["HL"] == 0x2050
    assert state["display_text"] == "2003 7E"
    assert "LXI H,2050H" in state["status"]
    state = trainer.press_key("exreg")
    assert state["registers"]["PC"] == 0x2004
    assert state["registers"]["A"] == 0x49
    assert state["display_text"] == "2004 23"
    # SI from step mode no longer asks for an address.
    state = trainer.press_key("exreg")
    assert state["registers"]["HL"] == 0x2051 and state["state"] == "step"
    # RST 5 in single-step mode returns to the monitor.
    trainer2 = Trainer()
    enter_bytes(trainer2, 0x2000, [0xEF])
    press(trainer2, "exreg")
    type_hex(trainer2, "2000")
    assert trainer2.state == "step" and trainer2.cpu.regs.pc == 0x2001
    assert "RST 5" in trainer2.status


def test_illegal_opcode_in_go_reports_error_without_crashing():
    trainer = Trainer()
    enter_bytes(trainer, 0x2000, [0xCB, 0x76])
    press(trainer, "del")
    type_hex(trainer, "2000")
    state = trainer.press_key("fill")
    assert state["state"] == "stopped"
    assert state["display"] == list("2000CB")
    assert "Illegal opcode CBH at 2000H" in state["status"]
    assert state["last_run"]["reason"] == "illegal"


# ---------------------------------------------------------------------------
# EXREG
# ---------------------------------------------------------------------------
def test_exreg_cycles_registers_and_writes_values():
    trainer = Trainer()
    press(trainer, "shift", "exreg")
    assert trainer.state == "exreg"
    assert trainer.display.summary == "A 00"
    press(trainer, "memc")
    assert trainer.display.summary == "B 00"
    type_hex(trainer, "06")
    assert trainer.display.summary == "B 06"
    press(trainer, "memc")
    assert trainer.cpu.regs.b == 0x06
    assert trainer.display.summary == "C 00" and trainer.reg_index == 2
    press(trainer, "strng")
    assert trainer.display.summary == "B 06" and trainer.reg_index == 1
    # Incomplete writes are rejected.
    type_hex(trainer, "A")
    press(trainer, "memc")
    assert trainer.cpu.regs.b == 0x06 and trainer.entry == "A"
    assert "both" in trainer.status or "Enter all" in trainer.status
    type_hex(trainer, "F")
    press(trainer, "memc")
    assert trainer.cpu.regs.b == 0xAF
    # Wrap-around from A with PRE: I (interrupt mask) then SP, then NEXT wraps to A.
    press(trainer, "shift", "exreg")
    press(trainer, "strng")
    assert trainer.display.summary.startswith("I ")
    press(trainer, "strng")
    assert trainer.display.summary.startswith("SP FFFF")
    press(trainer, "memc")
    assert trainer.display.summary.startswith("I ")
    press(trainer, "memc")
    assert trainer.reg_index == 0 and trainer.display.summary == "A 00"


def test_exreg_16bit_pc_sp_f_and_interrupt_mask():
    trainer = Trainer()
    press(trainer, "shift", "exreg")
    press(trainer, "shift", "4")  # PH alias selects PC
    assert trainer.display.summary == "PC 0000"
    type_hex(trainer, "2000")
    press(trainer, "memc")
    assert trainer.cpu.regs.pc == 0x2000
    assert trainer.display.summary == "SP FFFF"
    type_hex(trainer, "FFFE")
    press(trainer, "strng")
    assert trainer.cpu.regs.sp == 0xFFFE
    assert trainer.display.summary == "PC 2000"
    # Select F by cycling: A B C D E H L F
    press(trainer, "shift", "exreg")
    for _ in range(7):
        press(trainer, "memc")
    assert trainer.display.summary.startswith("F 02")
    type_hex(trainer, "C5")
    press(trainer, "memc")
    assert trainer.cpu.regs.flags.to_byte() == 0xC7
    # SHIFT + 3 selects the interrupt mask / IEN pseudo register.
    press(trainer, "shift", "exreg")
    press(trainer, "shift", "3")
    assert trainer.display.summary.startswith("I ")
    type_hex(trainer, "07")
    press(trainer, "memc")
    assert trainer.cpu.interrupt_mask == 0x07
    # SHIFT + 8 and 9 select H and L.
    press(trainer, "shift", "exreg")
    press(trainer, "shift", "8")
    assert trainer.display.summary == "H 00"
    type_hex(trainer, "12")
    press(trainer, "memc")
    assert trainer.cpu.regs.h == 0x12 and trainer.display.summary == "L 00"
    # Unshifted keys in EXREG still type hex digits.
    type_hex(trainer, "34")
    press(trainer, "memc")
    assert trainer.cpu.regs.l == 0x34


def test_exreg_switching_to_other_command_works():
    trainer = Trainer()
    press(trainer, "shift", "exreg")
    press(trainer, "shift", "memc")  # MEMC command
    assert trainer.state == "cmd" and trainer.cmd_name == "memc"


# ---------------------------------------------------------------------------
# FILL, B.M., REL, MEMC, INS/INSD, DEL/DELD, STRNG
# ---------------------------------------------------------------------------
def test_fill_command_fills_inclusive_range():
    trainer = Trainer()
    press(trainer, "fill")
    assert trainer.state == "cmd" and trainer.cmd_name == "fill"
    type_hex(trainer, "2000")
    assert trainer.state == "cmd"
    type_hex(trainer, "200F")
    type_hex(trainer, "AA")
    assert trainer.state == "ready"
    assert trainer.memory.read(0x2000) == 0xAA and trainer.memory.read(0x200F) == 0xAA
    assert trainer.memory.read(0x2010) == 0x00
    assert trainer.display.summary == "2000 AA"
    assert "wrote AAH to 16 byte" in trainer.status


def test_block_move_and_relocate_are_overlap_safe():
    trainer = Trainer()
    for i, value in enumerate([1, 2, 3, 4, 5, 6]):
        trainer.memory.write(0x2000 + i, value)
    press(trainer, "ins")  # direct B.M.
    assert trainer.state == "cmd" and trainer.cmd_name == "bm"
    type_hex(trainer, "2000")
    type_hex(trainer, "2005")
    type_hex(trainer, "2002")  # overlaps the source
    assert [trainer.memory.read(0x2002 + i) for i in range(6)] == [1, 2, 3, 4, 5, 6]
    assert "B.M." in trainer.status and trainer.state == "ready"
    # SHIFT + REL moves a block to a new area.
    for i, value in enumerate([0xA1, 0xA2, 0xA3]):
        trainer.memory.write(0x2100 + i, value)
    press(trainer, "shift", "rel")
    assert trainer.cmd_name == "rel"
    type_hex(trainer, "2100")
    type_hex(trainer, "2102")
    type_hex(trainer, "2200")
    assert [trainer.memory.read(0x2200 + i) for i in range(3)] == [0xA1, 0xA2, 0xA3]
    assert trainer.display.summary == "2200 A1"


def test_memc_pass_and_fail_with_partial_diagnostics():
    trainer = Trainer()
    for i, value in enumerate([0x10, 0x20, 0x30]):
        trainer.memory.write(0x2000 + i, value)
        trainer.memory.write(0x2100 + i, value)
    press(trainer, "shift", "memc")
    type_hex(trainer, "2000")
    type_hex(trainer, "2002")
    type_hex(trainer, "2100")
    assert trainer.display.render() == list("PASS  ")
    assert "PASS" in trainer.status and trainer.state == "ready"
    trainer.memory.write(0x2101, 0xFF)
    press(trainer, "shift", "memc")
    type_hex(trainer, "2000")
    type_hex(trainer, "2002")
    type_hex(trainer, "2100")
    assert trainer.display.render() == list("FAIL  ")
    assert "First mismatch at 2001H" in trainer.status
    assert "source 20H, destination FFH" in trainer.status


def test_ins_and_insd_grow_block_with_relocation():
    for command_key in ("ins", "insd"):
        trainer = Trainer()
        for i, value in enumerate([0x11, 0x22, 0x33]):
            trainer.memory.write(0x2030 + i, value)
        press(trainer, "shift", command_key)
        type_hex(trainer, "2030")
        type_hex(trainer, "2032")
        type_hex(trainer, "2031")
        type_hex(trainer, "02")
        assert trainer.state == "bytes"
        type_hex(trainer, "AB")
        type_hex(trainer, "CD")
        assert trainer.state == "ready"
        assert [trainer.memory.read(0x2030 + i) for i in range(5)] == [0x11, 0xAB, 0xCD, 0x22, 0x33]
        assert "inserted 2 byte" in trainer.status
        assert "2030H-2034H" in trainer.status


def test_del_and_deld_shrink_block_and_zero_pad():
    for command_key in ("del", "deld"):
        trainer = Trainer()
        for i, value in enumerate([0x10, 0x20, 0x30, 0x40, 0x50, 0x60]):
            trainer.memory.write(0x2040 + i, value)
        press(trainer, "shift", command_key)
        type_hex(trainer, "2040")
        type_hex(trainer, "2045")
        type_hex(trainer, "2041")
        type_hex(trainer, "2043")
        assert trainer.state == "ready"
        assert [trainer.memory.read(0x2040 + i) for i in range(6)] == [0x10, 0x50, 0x60, 0x00, 0x00, 0x00]
        assert "deleted 3 byte" in trainer.status


def test_strng_finds_pattern_and_reports_not_found():
    trainer = Trainer()
    block = [0x01, 0x34, 0x56, 0x78, 0x34, 0x56, 0x99]
    for i, value in enumerate(block):
        trainer.memory.write(0x2050 + i, value)
    press(trainer, "shift", "strng")
    type_hex(trainer, "2050")
    type_hex(trainer, "2056")
    type_hex(trainer, "02")
    type_hex(trainer, "34")
    type_hex(trainer, "56")
    assert trainer.state == "ready"
    assert trainer.display.summary == "2051 34"
    assert "found at 2051H" in trainer.status
    # Pattern that does not exist.
    press(trainer, "shift", "strng")
    for part in ("2050", "2056", "02", "56", "34"):
        type_hex(trainer, part)
    assert trainer.display.summary == "Not found"
    assert "not found" in trainer.status


def test_command_validation_errors_are_reported():
    trainer = Trainer()
    # Delete range outside the block.
    press(trainer, "shift", "del")
    for part in ("2040", "2045", "2046", "2047"):
        type_hex(trainer, part)
    assert trainer.state == "ready"
    assert trainer.display.summary == "Error"
    assert "outside" in trainer.status
    # Zero count for an insert.
    press(trainer, "shift", "ins")
    for part in ("2030", "2032", "2031", "00"):
        type_hex(trainer, part)
    assert trainer.display.summary == "Error" and "greater than zero" in trainer.status
    # Search pattern longer than the block.
    press(trainer, "shift", "strng")
    for part in ("2000", "2000", "02", "11", "22"):
        type_hex(trainer, part)
    assert trainer.display.summary == "Error" and "longer than" in trainer.status


# ---------------------------------------------------------------------------
# Front-panel methods, program loading, memory window, clock
# ---------------------------------------------------------------------------
def test_panel_execution_run_step_halt_reset():
    trainer = Trainer()
    press(trainer, "reset")
    source = EXAMPLES[0]["code"]
    payload = trainer.assemble_and_load(source)
    assert payload["ok"] is True
    state = payload["state"]
    assert state["registers"]["PC"] == 0x2000
    assert state["display_text"] == "2000 21"
    assert state["memory"]["base"] == 0x1FF0
    assert trainer.memory.read(0x2050) == 0x49
    # Step from the front panel executes the LXI H at PC.
    state = trainer.step_from_pc()
    assert state["state"] == "step" and state["registers"]["PC"] == 0x2003
    # Reset returns PC to 0000 but keeps RAM; load again, then Run (F9).
    trainer.reset()
    assert trainer.cpu.regs.pc == 0 and trainer.memory.read(0x2000) == 0x21
    trainer.assemble_and_load(source)
    state = trainer.run_from_pc()
    assert state["state"] == "halted" and state["registers"]["A"] == 0x9F
    assert trainer.memory.read(0x2052) == 0x9F
    # Halt marks the CPU halted without changing registers.
    trainer.reset()
    trainer.cpu.regs.pc = 0x2000
    state = trainer.halt_cpu()
    assert state["halted"] is True and state["state"] == "halted"
    assert state["registers"]["PC"] == 0x2000
    # Initialize clears RAM and resets CPU/trainer.
    state = trainer.reset_all()
    assert state["state"] == "ready" and state["display_text"] == "C 08"
    assert trainer.memory.read(0x2000) == 0 and state["memory"]["base"] == 0


def test_assembler_errors_do_not_load_partial_program():
    trainer = Trainer()
    payload = trainer.assemble_and_load("LXI H, 2050H\nFOO A, B\nHLT")
    assert payload["ok"] is False
    assert payload["errors"]
    assert "state" in payload
    assert trainer.memory.read(0x2000) == 0 and trainer.state == "ready"


def test_all_examples_assemble_and_produce_known_results():
    expected = {
        "addition8": (0x9F, {0x2052: 0x9F}),
        "subtract8": (0x4D, {0x2052: 0x4D}),
        "twos_complement": (0x96, {0x2051: 0x96}),
        "largest": (0x7F, {0x2070: 0x7F}),
        "sum_array": (0xA0, {0x2070: 0xA0}),
        "multiply8": (0x09, {0x2070: 0x3F, 0x2071: 0x00}),
    }
    assert {e["id"] for e in EXAMPLES} == set(expected)
    for example in EXAMPLES:
        trainer = Trainer()
        payload = trainer.assemble_and_load(example["code"])
        assert payload["ok"], (example["id"], payload.get("errors"))
        state = trainer.run_from_pc()
        assert state["state"] == "halted", (example["id"], state["status"])
        a_value, memory_checks = expected[example["id"]]
        assert state["registers"]["A"] == a_value, example["id"]
        for address, value in memory_checks.items():
            assert trainer.memory.read(address) == value, (example["id"], hex(address))
        if example["id"] == "multiply8":
            assert state["registers"]["HL"] == 0x003F


def test_memory_window_scroll_base_and_rows_reflect_changes():
    trainer = Trainer()
    state = trainer.set_memory_base(0x2004)
    assert state["memory"]["base"] == 0x2000
    assert state["memory"]["rows"][0]["addr"] == 0x2000
    assert len(state["memory"]["rows"]) == 32
    state = trainer.set_memory_base(0xFFFF)
    assert state["memory"]["base"] == 0xFF00
    assert state["memory"]["rows"][-1]["addr"] == 0xFFF8
    assert len(state["memory"]["rows"][-1]["bytes"]) == 8
    state = trainer.set_memory_base(-5)
    assert state["memory"]["base"] == 0
    trainer.memory.write(0x2007, 0xAB)
    state = trainer.set_memory_base(0x2000)
    assert state["memory"]["rows"][0]["bytes"][7] == 0xAB
    # EXMEM auto-centres the panel on the examined address.
    press(trainer, "rel")
    type_hex(trainer, "2050")
    assert trainer.state_dict()["memory"]["base"] == 0x2040


def test_clock_configuration_and_revision_updates():
    trainer = Trainer()
    rev = trainer.revision
    state = trainer.set_clock(6_144_000)
    assert state["clock_hz"] == 6_144_000 and trainer.revision == rev + 1
    for hz in (500_000, 1_000_000, 2_000_000, 3_072_000):
        assert trainer.set_clock(hz)["clock_hz"] == hz
    with pytest.raises(ValueError):
        trainer.set_clock(0)
    with pytest.raises(ValueError):
        trainer.set_clock(100_000_000)


def test_panel_controls_are_blocked_while_an_exam_is_active():
    trainer = Trainer()
    enter_bytes(trainer, 0x2000, [0x76])
    trainer.exam_active = True
    for method, args in [
        (trainer.run_from_pc, ()), (trainer.step_from_pc, ()), (trainer.halt_cpu, ()),
        (trainer.load_program, ({0x2000: 0x76}, 0x2000)),
        (trainer.assemble_and_load, ("HLT",)), (trainer.set_clock, (1_000_000,)),
    ]:
        with pytest.raises(PermissionError):
            method(*args)
    # The physical keypad still works.
    state = trainer.press_key("rel")
    assert state["state"] == "exmem_addr"
    assert "registers" not in state and "memory" not in state


def test_reset_keeps_ram_while_initialize_clears_it():
    trainer = Trainer()
    trainer.memory.write(0x2000, 0x76)
    trainer.cpu.regs.pc = 0x2000
    press(trainer, "reset")
    assert trainer.memory.read(0x2000) == 0x76 and trainer.cpu.regs.pc == 0
    # Initialize via panel clears memory.
    trainer.reset_all()
    assert trainer.memory.read(0x2000) == 0


def test_instruction_disassembly_helper():
    trainer = Trainer()
    trainer.memory.load(0x2000, [0x21, 0x50, 0x20])
    text, size = trainer.instruction_at(0x2000)
    assert text == "LXI H,2050H" and size == 3
