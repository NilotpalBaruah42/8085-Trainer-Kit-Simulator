//! Trainer keypad, SHIFT, display and monitor command tests.

mod common;

use common::{enter_bytes, press, s, type_hex};
use serde_json::Value;
use trainer8085_lib::trainer::examples::examples;
use trainer8085_lib::trainer::keypad::{is_key, keypad_payload, operation_for, KEY_ROWS};
use trainer8085_lib::trainer::operations::Trainer;

const ADD_PROGRAM: [u8; 9] = [0x21, 0x50, 0x20, 0x7E, 0x23, 0x86, 0x23, 0x77, 0x76];

fn setup_add_program(trainer: &mut Trainer) {
    enter_bytes(trainer, 0x2000, &ADD_PROGRAM);
    enter_bytes(trainer, 0x2050, &[0x49, 0x56]);
}

fn reg(state: &Value, name: &str) -> i64 {
    state["registers"][name].as_i64().unwrap_or(-1)
}

fn display_chars(trainer: &Trainer) -> Vec<String> {
    trainer.display.render()
}

fn chars(text: &str) -> Vec<String> {
    text.chars().map(|c| c.to_string()).collect()
}

// ---------------------------------------------------------------------------
// Hardware layout and display
// ---------------------------------------------------------------------------
#[test]
fn keypad_layout_matches_required_rows() {
    assert_eq!(
        KEY_ROWS,
        [
            ["reset", "vct", "shift", "C", "D", "E", "F"],
            ["exreg", "insd", "deld", "8", "9", "A", "B"],
            ["rel", "ins", "del", "4", "5", "6", "7"],
            ["strng", "memc", "fill", "0", "1", "2", "3"],
        ]
    );
    let layout = keypad_payload();
    let rows = layout["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].as_array().unwrap().len(), 7);
    let count: usize = KEY_ROWS.iter().flatten().filter(|k| is_key(k)).count();
    assert_eq!(count, 28);
    let label = |key: &str, field: &str| -> String {
        for row in rows {
            for def in row.as_array().unwrap() {
                if def["id"] == key {
                    return def[field].as_str().unwrap_or("").to_string();
                }
            }
        }
        panic!("missing key {key}");
    };
    let top_row0: Vec<String> = KEY_ROWS[0].iter().map(|k| label(k, "top")).collect();
    assert_eq!(top_row0, vec!["", "VCT", "SHIFT", "C", "D", "E", "F"]);
    let bottom_row0: Vec<String> = KEY_ROWS[0].iter().map(|k| label(k, "bottom")).collect();
    assert_eq!(bottom_row0, vec!["RESET", "INT", "", "", "", "", ""]);
    assert_eq!(
        (label("strng", "top"), label("strng", "bottom")),
        ("STRNG".to_string(), "PRE".to_string())
    );
    assert_eq!(
        (label("memc", "top"), label("memc", "bottom")),
        ("MEMC".to_string(), "NEXT".to_string())
    );
    assert_eq!(
        (label("fill", "top"), label("fill", "bottom")),
        (String::new(), String::new())
    );
    for row in rows {
        for def in row.as_array().unwrap() {
            if def["id"] == "fill" {
                assert_eq!(def["fill_dot"], true);
            }
        }
    }
    let shifted: Vec<&str> = KEY_ROWS
        .iter()
        .flatten()
        .copied()
        .filter(|key| {
            !matches!(*key, "reset" | "shift" | "fill")
                && operation_for(key, false) != operation_for(key, true)
        })
        .collect();
    assert_eq!(
        shifted,
        vec!["vct", "exreg", "insd", "deld", "rel", "ins", "del", "strng", "memc"]
    );
}

#[test]
fn button_operation_mapping_is_configurable_and_shift_aware() {
    for key in ["vct", "exreg", "insd", "deld", "rel", "ins", "del", "strng", "memc"] {
        assert_ne!(operation_for(key, false), operation_for(key, true), "{key}");
    }
    assert_eq!(operation_for("rel", false), Some("EXMEM"));
    assert_eq!(operation_for("rel", true), Some("REL"));
    assert_eq!(operation_for("del", false), Some("GO"));
    assert_eq!(operation_for("del", true), Some("DEL"));
    assert_eq!(operation_for("C", false), Some("HEX"));
    assert_eq!(operation_for("C", true), Some("HEX"));
    assert_eq!(operation_for("unknown", false), None);
}

#[test]
fn initial_display_registers_and_prompt() {
    let trainer = Trainer::new();
    let state = trainer.state_dict();
    assert_eq!(display_chars(&trainer), chars("   C08"));
    assert_eq!(state["display_text"], "C 08");
    assert_eq!(state["state"], "ready");
    assert_eq!(state["shift"], false);
    assert_eq!(reg(&state, "SP"), 0xFFFF);
    assert_eq!(reg(&state, "PC"), 0x0000);
    assert_eq!(reg(&state, "F"), 0x02);
    assert_eq!(state["memory"]["rows"].as_array().unwrap().len(), 32);
    assert_eq!(state["memory"]["rows"][0]["addr"], 0);
    assert_eq!(state["memory_size"], 65536);
    assert_eq!(state["clock_hz"], 2_000_000);
}

#[test]
fn display_supports_partial_entry_errors_and_extra_characters() {
    let mut trainer = Trainer::new();
    press(&mut trainer, &["rel"]);
    assert_eq!(display_chars(&trainer), chars("------"));
    type_hex(&mut trainer, "20");
    assert_eq!(display_chars(&trainer), chars("20----"));
    type_hex(&mut trainer, "00");
    assert_eq!(display_chars(&trainer), chars("200000"));
    trainer.display.set_raw("PASS  ", Some("PASS"));
    assert_eq!(display_chars(&trainer), chars("PASS  "));
    trainer.display.set_raw("FAIL  ", Some("FAIL"));
    assert_eq!(display_chars(&trainer), chars("FAIL  "));
    trainer.display.show("20AB", "3-", None);
    assert_eq!(display_chars(&trainer), chars("20AB3-"));
    // Unknown characters are blanked instead of breaking the display.
    trainer.display.set_raw("a!b", Some("x"));
    assert_eq!(display_chars(&trainer), chars("  b   "));
}

#[test]
fn seven_segment_frontend_has_hex_and_trainer_character_map() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../frontend/js/display.js");
    let js = std::fs::read_to_string(path).expect("frontend display.js");
    for ch in "0123456789ABCDEF".chars() {
        assert!(js.contains(&format!("\"{ch}\"")) || js.contains(&format!("{ch}:")), "{ch}");
    }
    assert!(js.contains("segmentsFor") || js.contains("SEGMENTS"));
}

// ---------------------------------------------------------------------------
// SHIFT behaviour
// ---------------------------------------------------------------------------
#[test]
fn keyboard_shift_hold_lights_indicator_and_release_restores_mode() {
    let mut trainer = Trainer::new();
    assert!(!trainer.shift_active());
    let state = trainer.set_shift_held(true);
    assert_eq!(state["shift"], true);
    assert_eq!(trainer.press_key("exreg")["state"], "exreg"); // upper function EXREG
    assert!(trainer.shift_active());
    let state = trainer.set_shift_held(false);
    assert_eq!(state["shift"], false);
    trainer.reset();
    trainer.press_key("exreg");
    assert_eq!(trainer.state, "si_addr"); // lower function SI again
    assert_eq!(trainer.display.summary, "---- --");
}

#[test]
fn physical_shift_key_latches_and_is_consumed_by_next_key() {
    let mut trainer = Trainer::new();
    let state = trainer.press_key("shift");
    assert_eq!(state["shift"], true);
    assert_eq!(state["shift_latched"], true);
    let state = trainer.press_key("exreg");
    assert_eq!(state["state"], "exreg");
    assert_eq!(state["shift"], false);
    assert_eq!(state["shift_latched"], false);
    // SHIFT pressed twice cancels the latch.
    trainer.press_key("shift");
    let state = trainer.press_key("shift");
    assert_eq!(state["shift"], false);
    // RESET clears a latched SHIFT.
    trainer.press_key("shift");
    let state = trainer.press_key("reset");
    assert_eq!(state["shift"], false);
    assert_eq!(state["state"], "ready");
}

#[test]
fn shift_changes_command_for_every_dual_function_key() {
    for key in ["rel", "ins", "del", "strng", "memc", "insd", "deld"] {
        let mut trainer = Trainer::new();
        let state = press(&mut trainer, &["shift", key]);
        assert_eq!(state["state"], "cmd", "{key}");
        let shifted_cmd = trainer.cmd_name.clone();
        assert!(shifted_cmd.is_some());
        let mut direct = Trainer::new();
        press(&mut direct, &[key]);
        assert!(direct.state != "cmd" || direct.cmd_name != shifted_cmd, "{key}");
    }
    let mut trainer = Trainer::new();
    press(&mut trainer, &["shift", "vct"]);
    assert!(trainer.cpu.pending.rst75);
    let mut direct = Trainer::new();
    press(&mut direct, &["vct"]);
    assert!(direct.cpu.pending.intr);
    // SHIFT + hex keys still type the upper-label digits while the key is held.
    let mut trainer = Trainer::new();
    press(&mut trainer, &["rel"]);
    trainer.set_shift_held(true);
    for ch in ["2", "0", "0", "5"] {
        trainer.press_key(ch);
    }
    trainer.set_shift_held(false);
    assert_eq!(trainer.current_addr, 0x2005);
    assert_eq!(trainer.state, "exmem");
}

#[test]
fn shift_and_hex_keys_still_type_digits_while_held() {
    let mut trainer = Trainer::new();
    press(&mut trainer, &["rel"]);
    trainer.set_shift_held(true);
    for ch in ["2", "0", "4", "0"] {
        trainer.press_key(ch);
    }
    trainer.set_shift_held(false);
    assert_eq!(trainer.current_addr, 0x2040);
    assert_eq!(trainer.state, "exmem");
}

// ---------------------------------------------------------------------------
// EXMEM / DATA / PRE / NEXT
// ---------------------------------------------------------------------------
#[test]
fn exmem_sequence_address_next_data_next() {
    let mut trainer = Trainer::new();
    press(&mut trainer, &["rel"]);
    assert_eq!(trainer.state, "exmem_addr");
    type_hex(&mut trainer, "2000");
    assert_eq!(trainer.state, "exmem");
    assert_eq!(trainer.display.summary, "2000 00");
    assert!(trainer.fresh_addr);
    press(&mut trainer, &["memc"]); // documented NEXT after the address
    assert_eq!(trainer.current_addr, 0x2000);
    assert_eq!(trainer.state, "exmem");
    assert!(!trainer.fresh_addr);
    assert_eq!(trainer.display.summary, "2000 00");
    type_hex(&mut trainer, "3E");
    assert_eq!(trainer.display.summary, "2000 3E");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.cpu.mem.read(0x2000), 0x3E);
    assert_eq!(trainer.current_addr, 0x2001);
    assert_eq!(trainer.display.summary, "2001 00");
    assert!(trainer.status.contains("Wrote 3EH"));
    type_hex(&mut trainer, "12");
    press(&mut trainer, &["strng"]); // PRE writes and moves back
    assert_eq!(trainer.cpu.mem.read(0x2001), 0x12);
    assert_eq!(trainer.current_addr, 0x2000);
    assert_eq!(trainer.display.summary, "2000 3E");
}

#[test]
fn exmem_typing_data_without_confirm_next_writes_at_address() {
    let mut trainer = Trainer::new();
    press(&mut trainer, &["rel"]);
    type_hex(&mut trainer, "2100");
    type_hex(&mut trainer, "AA");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.cpu.mem.read(0x2100), 0xAA);
    assert_eq!(trainer.current_addr, 0x2101);
}

#[test]
fn exmem_partial_and_invalid_inputs() {
    let mut trainer = Trainer::new();
    press(&mut trainer, &["rel"]);
    type_hex(&mut trainer, "2000");
    type_hex(&mut trainer, "A");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.cpu.mem.read(0x2000), 0x00); // one digit is not written
    assert!(trainer.status.contains("both hex digits"));
    type_hex(&mut trainer, "B");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.cpu.mem.read(0x2000), 0xAB);
    // Typing hex at the initial prompt does not modify anything.
    let mut fresh = Trainer::new();
    press(&mut fresh, &["A", "B"]);
    assert_eq!(fresh.state, "ready");
    assert_eq!(fresh.cpu.mem.read(0), 0);
    assert!(fresh.status.contains("EXMEM"));
    // Data key enters the same memory mode.
    press(&mut fresh, &["insd"]);
    assert_eq!(fresh.state, "exmem_addr");
}

#[test]
fn exmem_start_uses_direct_key_and_pre_goes_back() {
    let mut trainer = Trainer::new();
    press(&mut trainer, &["rel"]);
    type_hex(&mut trainer, "0000");
    press(&mut trainer, &["strng"]); // PRE from fresh address moves to FFFFH
    assert_eq!(trainer.current_addr, 0xFFFF);
    assert_eq!(trainer.display.summary, "FFFF 00");
}

// ---------------------------------------------------------------------------
// GO and single step
// ---------------------------------------------------------------------------
#[test]
fn go_address_fill_runs_program_and_halts() {
    let mut trainer = Trainer::new();
    setup_add_program(&mut trainer);
    press(&mut trainer, &["del"]);
    assert_eq!(trainer.state, "go_addr");
    assert_eq!(trainer.display.summary, "---- --");
    type_hex(&mut trainer, "2000");
    let state = trainer.state_dict();
    assert_eq!(state["state"], "go_ready");
    assert_eq!(state["display_text"], "2000 21");
    assert!(s(&state, "status").contains("FILL"));
    let state = trainer.press_key("fill");
    assert_eq!(state["state"], "halted");
    assert_eq!(state["halted"], true);
    assert_eq!(reg(&state, "A"), 0x9F);
    assert_eq!(reg(&state, "PC"), 0x2009);
    assert_eq!(trainer.cpu.mem.read(0x2052), 0x9F);
    assert_eq!(state["display_text"], "2009 9F");
    assert!(s(&state, "status").contains("HALTED"));
    assert_eq!(state["last_instruction"], "HLT");
    assert_eq!(state["cycles"], 48); // 10 + 7 + 6 + 7 + 6 + 7 + 5
    assert_eq!(state["last_run"]["reason"], "halted");
    assert_eq!(state["last_run"]["steps"], 7);
    // Memory panel follows the program area during execution.
    assert_eq!(state["memory"]["base"], 0x1FF0);
}

#[test]
fn go_fill_path_is_also_used_with_direct_fill_command_rules() {
    let mut trainer = Trainer::new();
    press(&mut trainer, &["del"]);
    type_hex(&mut trainer, "20");
    // Before the GO address is complete, FILL starts the FILL command, not GO.
    press(&mut trainer, &["fill"]);
    assert_eq!(trainer.state, "cmd");
    assert_eq!(trainer.cmd_name.as_deref(), Some("fill"));
}

#[test]
fn rst5_returns_to_monitor_instead_of_running_vectors() {
    let mut trainer = Trainer::new();
    enter_bytes(&mut trainer, 0x2000, &[0x3E, 0x55, 0xEF, 0x00]);
    press(&mut trainer, &["del"]);
    type_hex(&mut trainer, "2000");
    let state = trainer.press_key("fill");
    assert_eq!(state["state"], "stopped");
    assert_eq!(reg(&state, "A"), 0x55);
    assert_eq!(reg(&state, "PC"), 0x2003);
    assert!(s(&state, "status").contains("RST 5"));
    assert_eq!(state["halted"], false);
}

#[test]
fn single_step_sequence_and_pc_use() {
    let mut trainer = Trainer::new();
    setup_add_program(&mut trainer);
    press(&mut trainer, &["exreg"]); // direct SI
    assert_eq!(trainer.state, "si_addr");
    type_hex(&mut trainer, "2000");
    let state = trainer.state_dict();
    assert_eq!(state["state"], "step");
    assert_eq!(reg(&state, "PC"), 0x2003);
    assert_eq!(reg(&state, "HL"), 0x2050);
    assert_eq!(state["display_text"], "2003 7E");
    assert!(s(&state, "status").contains("LXI H,2050H"));
    let state = trainer.press_key("exreg");
    assert_eq!(reg(&state, "PC"), 0x2004);
    assert_eq!(reg(&state, "A"), 0x49);
    assert_eq!(state["display_text"], "2004 23");
    // SI from step mode no longer asks for an address.
    let state = trainer.press_key("exreg");
    assert_eq!(reg(&state, "HL"), 0x2051);
    assert_eq!(state["state"], "step");
    // RST 5 in single-step mode returns to the monitor.
    let mut trainer2 = Trainer::new();
    enter_bytes(&mut trainer2, 0x2000, &[0xEF]);
    press(&mut trainer2, &["exreg"]);
    type_hex(&mut trainer2, "2000");
    assert_eq!(trainer2.state, "step");
    assert_eq!(trainer2.cpu.regs.pc, 0x2001);
    assert!(trainer2.status.contains("RST 5"));
}

#[test]
fn illegal_opcode_in_go_reports_error_without_crashing() {
    let mut trainer = Trainer::new();
    enter_bytes(&mut trainer, 0x2000, &[0xCB, 0x76]);
    press(&mut trainer, &["del"]);
    type_hex(&mut trainer, "2000");
    let state = trainer.press_key("fill");
    assert_eq!(state["state"], "stopped");
    assert_eq!(display_chars(&trainer), chars("2000CB"));
    assert!(s(&state, "status").contains("Illegal opcode CBH at 2000H"));
    assert_eq!(state["last_run"]["reason"], "illegal");
}

// ---------------------------------------------------------------------------
// EXREG
// ---------------------------------------------------------------------------
#[test]
fn exreg_cycles_registers_and_writes_values() {
    let mut trainer = Trainer::new();
    press(&mut trainer, &["shift", "exreg"]);
    assert_eq!(trainer.state, "exreg");
    assert_eq!(trainer.display.summary, "A 00");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.display.summary, "B 00");
    type_hex(&mut trainer, "06");
    assert_eq!(trainer.display.summary, "B 06");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.cpu.regs.b, 0x06);
    assert_eq!(trainer.display.summary, "C 00");
    assert_eq!(trainer.reg_index, 2);
    press(&mut trainer, &["strng"]);
    assert_eq!(trainer.display.summary, "B 06");
    assert_eq!(trainer.reg_index, 1);
    // Incomplete writes are rejected.
    type_hex(&mut trainer, "A");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.cpu.regs.b, 0x06);
    assert_eq!(trainer.entry, "A");
    assert!(trainer.status.contains("both") || trainer.status.contains("Enter all"));
    type_hex(&mut trainer, "F");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.cpu.regs.b, 0xAF);
    // Wrap-around from A with PRE: I (interrupt mask) then SP, then NEXT wraps to A.
    press(&mut trainer, &["shift", "exreg"]);
    press(&mut trainer, &["strng"]);
    assert!(trainer.display.summary.starts_with("I "));
    press(&mut trainer, &["strng"]);
    assert!(trainer.display.summary.starts_with("SP FFFF"));
    press(&mut trainer, &["memc"]);
    assert!(trainer.display.summary.starts_with("I "));
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.reg_index, 0);
    assert_eq!(trainer.display.summary, "A 00");
}

#[test]
fn exreg_16bit_pc_sp_f_and_interrupt_mask() {
    let mut trainer = Trainer::new();
    press(&mut trainer, &["shift", "exreg"]);
    press(&mut trainer, &["shift", "4"]); // PH alias selects PC
    assert_eq!(trainer.display.summary, "PC 0000");
    type_hex(&mut trainer, "2000");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.cpu.regs.pc, 0x2000);
    assert_eq!(trainer.display.summary, "SP FFFF");
    type_hex(&mut trainer, "FFFE");
    press(&mut trainer, &["strng"]);
    assert_eq!(trainer.cpu.regs.sp, 0xFFFE);
    assert_eq!(trainer.display.summary, "PC 2000");
    // Select F by cycling: A B C D E H L F
    press(&mut trainer, &["shift", "exreg"]);
    for _ in 0..7 {
        press(&mut trainer, &["memc"]);
    }
    assert!(trainer.display.summary.starts_with("F 02"));
    type_hex(&mut trainer, "C5");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.cpu.regs.flags.to_byte(), 0xC7);
    // SHIFT + 3 selects the interrupt mask / IEN pseudo register.
    press(&mut trainer, &["shift", "exreg"]);
    press(&mut trainer, &["shift", "3"]);
    assert!(trainer.display.summary.starts_with("I "));
    type_hex(&mut trainer, "07");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.cpu.interrupt_mask, 0x07);
    // SHIFT + 8 and 9 select H and L.
    press(&mut trainer, &["shift", "exreg"]);
    press(&mut trainer, &["shift", "8"]);
    assert_eq!(trainer.display.summary, "H 00");
    type_hex(&mut trainer, "12");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.cpu.regs.h, 0x12);
    assert_eq!(trainer.display.summary, "L 00");
    // Unshifted keys in EXREG still type hex digits.
    type_hex(&mut trainer, "34");
    press(&mut trainer, &["memc"]);
    assert_eq!(trainer.cpu.regs.l, 0x34);
}

#[test]
fn exreg_switching_to_other_command_works() {
    let mut trainer = Trainer::new();
    press(&mut trainer, &["shift", "exreg"]);
    press(&mut trainer, &["shift", "memc"]); // MEMC command
    assert_eq!(trainer.state, "cmd");
    assert_eq!(trainer.cmd_name.as_deref(), Some("memc"));
}

// ---------------------------------------------------------------------------
// FILL, B.M., REL, MEMC, INS/INSD, DEL/DELD, STRNG
// ---------------------------------------------------------------------------
#[test]
fn fill_command_fills_inclusive_range() {
    let mut trainer = Trainer::new();
    press(&mut trainer, &["fill"]);
    assert_eq!(trainer.state, "cmd");
    assert_eq!(trainer.cmd_name.as_deref(), Some("fill"));
    type_hex(&mut trainer, "2000");
    assert_eq!(trainer.state, "cmd");
    type_hex(&mut trainer, "200F");
    type_hex(&mut trainer, "AA");
    assert_eq!(trainer.state, "ready");
    assert_eq!(trainer.cpu.mem.read(0x2000), 0xAA);
    assert_eq!(trainer.cpu.mem.read(0x200F), 0xAA);
    assert_eq!(trainer.cpu.mem.read(0x2010), 0x00);
    assert_eq!(trainer.display.summary, "2000 AA");
    assert!(trainer.status.contains("wrote AAH to 16 byte"));
}

#[test]
fn block_move_and_relocate_are_overlap_safe() {
    let mut trainer = Trainer::new();
    for (i, value) in [1u8, 2, 3, 4, 5, 6].iter().enumerate() {
        trainer.cpu.mem.write(0x2000 + i as u16, *value);
    }
    press(&mut trainer, &["ins"]); // direct B.M.
    assert_eq!(trainer.state, "cmd");
    assert_eq!(trainer.cmd_name.as_deref(), Some("bm"));
    type_hex(&mut trainer, "2000");
    type_hex(&mut trainer, "2005");
    type_hex(&mut trainer, "2002"); // overlaps the source
    let moved: Vec<u8> = (0..6).map(|i| trainer.cpu.mem.read(0x2002 + i)).collect();
    assert_eq!(moved, vec![1, 2, 3, 4, 5, 6]);
    assert!(trainer.status.contains("B.M."));
    assert_eq!(trainer.state, "ready");
    // SHIFT + REL moves a block to a new area.
    for (i, value) in [0xA1u8, 0xA2, 0xA3].iter().enumerate() {
        trainer.cpu.mem.write(0x2100 + i as u16, *value);
    }
    press(&mut trainer, &["shift", "rel"]);
    assert_eq!(trainer.cmd_name.as_deref(), Some("rel"));
    type_hex(&mut trainer, "2100");
    type_hex(&mut trainer, "2102");
    type_hex(&mut trainer, "2200");
    let relocated: Vec<u8> = (0..3).map(|i| trainer.cpu.mem.read(0x2200 + i)).collect();
    assert_eq!(relocated, vec![0xA1, 0xA2, 0xA3]);
    assert_eq!(trainer.display.summary, "2200 A1");
}

#[test]
fn memc_pass_and_fail_with_partial_diagnostics() {
    let mut trainer = Trainer::new();
    for (i, value) in [0x10u8, 0x20, 0x30].iter().enumerate() {
        trainer.cpu.mem.write(0x2000 + i as u16, *value);
        trainer.cpu.mem.write(0x2100 + i as u16, *value);
    }
    press(&mut trainer, &["shift", "memc"]);
    type_hex(&mut trainer, "2000");
    type_hex(&mut trainer, "2002");
    type_hex(&mut trainer, "2100");
    assert_eq!(display_chars(&trainer), chars("PASS  "));
    assert!(trainer.status.contains("PASS"));
    assert_eq!(trainer.state, "ready");
    trainer.cpu.mem.write(0x2101, 0xFF);
    press(&mut trainer, &["shift", "memc"]);
    type_hex(&mut trainer, "2000");
    type_hex(&mut trainer, "2002");
    type_hex(&mut trainer, "2100");
    assert_eq!(display_chars(&trainer), chars("FAIL  "));
    assert!(trainer.status.contains("First mismatch at 2001H"));
    assert!(trainer.status.contains("source 20H, destination FFH"));
}

#[test]
fn ins_and_insd_grow_block_with_relocation() {
    for command_key in ["ins", "insd"] {
        let mut trainer = Trainer::new();
        for (i, value) in [0x11u8, 0x22, 0x33].iter().enumerate() {
            trainer.cpu.mem.write(0x2030 + i as u16, *value);
        }
        press(&mut trainer, &["shift", command_key]);
        type_hex(&mut trainer, "2030");
        type_hex(&mut trainer, "2032");
        type_hex(&mut trainer, "2031");
        type_hex(&mut trainer, "02");
        assert_eq!(trainer.state, "bytes");
        type_hex(&mut trainer, "AB");
        type_hex(&mut trainer, "CD");
        assert_eq!(trainer.state, "ready");
        let memory: Vec<u8> = (0..5).map(|i| trainer.cpu.mem.read(0x2030 + i)).collect();
        assert_eq!(memory, vec![0x11, 0xAB, 0xCD, 0x22, 0x33]);
        assert!(trainer.status.contains("inserted 2 byte"));
        assert!(trainer.status.contains("2030H-2034H"));
    }
}

#[test]
fn del_and_deld_shrink_block_and_zero_pad() {
    for command_key in ["del", "deld"] {
        let mut trainer = Trainer::new();
        for (i, value) in [0x10u8, 0x20, 0x30, 0x40, 0x50, 0x60].iter().enumerate() {
            trainer.cpu.mem.write(0x2040 + i as u16, *value);
        }
        press(&mut trainer, &["shift", command_key]);
        type_hex(&mut trainer, "2040");
        type_hex(&mut trainer, "2045");
        type_hex(&mut trainer, "2041");
        type_hex(&mut trainer, "2043");
        assert_eq!(trainer.state, "ready");
        let memory: Vec<u8> = (0..6).map(|i| trainer.cpu.mem.read(0x2040 + i)).collect();
        assert_eq!(memory, vec![0x10, 0x50, 0x60, 0x00, 0x00, 0x00]);
        assert!(trainer.status.contains("deleted 3 byte"));
    }
}

#[test]
fn strng_finds_pattern_and_reports_not_found() {
    let mut trainer = Trainer::new();
    let block = [0x01u8, 0x34, 0x56, 0x78, 0x34, 0x56, 0x99];
    for (i, value) in block.iter().enumerate() {
        trainer.cpu.mem.write(0x2050 + i as u16, *value);
    }
    press(&mut trainer, &["shift", "strng"]);
    type_hex(&mut trainer, "2050");
    type_hex(&mut trainer, "2056");
    type_hex(&mut trainer, "02");
    type_hex(&mut trainer, "34");
    type_hex(&mut trainer, "56");
    assert_eq!(trainer.state, "ready");
    assert_eq!(trainer.display.summary, "2051 34");
    assert!(trainer.status.contains("found at 2051H"));
    // Pattern that does not exist.
    press(&mut trainer, &["shift", "strng"]);
    for part in ["2050", "2056", "02", "56", "34"] {
        type_hex(&mut trainer, part);
    }
    assert_eq!(trainer.display.summary, "Not found");
    assert!(trainer.status.contains("not found"));
}

#[test]
fn command_validation_errors_are_reported() {
    let mut trainer = Trainer::new();
    // Delete range outside the block.
    press(&mut trainer, &["shift", "del"]);
    for part in ["2040", "2045", "2046", "2047"] {
        type_hex(&mut trainer, part);
    }
    assert_eq!(trainer.state, "ready");
    assert_eq!(trainer.display.summary, "Error");
    assert!(trainer.status.contains("outside"));
    // Zero count for an insert.
    press(&mut trainer, &["shift", "ins"]);
    for part in ["2030", "2032", "2031", "00"] {
        type_hex(&mut trainer, part);
    }
    assert_eq!(trainer.display.summary, "Error");
    assert!(trainer.status.contains("greater than zero"));
    // Search pattern longer than the block.
    press(&mut trainer, &["shift", "strng"]);
    for part in ["2000", "2000", "02", "11", "22"] {
        type_hex(&mut trainer, part);
    }
    assert_eq!(trainer.display.summary, "Error");
    assert!(trainer.status.contains("longer than"));
}

// ---------------------------------------------------------------------------
// Front-panel methods, program loading, memory window, clock
// ---------------------------------------------------------------------------
#[test]
fn panel_execution_run_step_halt_reset() {
    let mut trainer = Trainer::new();
    press(&mut trainer, &["reset"]);
    let source = examples()[0].code;
    let payload = trainer.assemble_and_load(source, 0x2000).unwrap();
    assert_eq!(payload["ok"], true);
    let state = &payload["state"];
    assert_eq!(reg(state, "PC"), 0x2000);
    assert_eq!(state["display_text"], "2000 21");
    assert_eq!(state["memory"]["base"], 0x1FF0);
    assert_eq!(trainer.cpu.mem.read(0x2050), 0x49);
    // Step from the front panel executes the LXI H at PC.
    let state = trainer.step_from_pc().unwrap();
    assert_eq!(state["state"], "step");
    assert_eq!(reg(&state, "PC"), 0x2003);
    // Reset returns PC to 0000 but keeps RAM; load again, then Run (F9).
    trainer.reset();
    assert_eq!(trainer.cpu.regs.pc, 0);
    assert_eq!(trainer.cpu.mem.read(0x2000), 0x21);
    trainer.assemble_and_load(source, 0x2000).unwrap();
    let state = trainer.run_from_pc().unwrap();
    assert_eq!(state["state"], "halted");
    assert_eq!(reg(&state, "A"), 0x9F);
    assert_eq!(trainer.cpu.mem.read(0x2052), 0x9F);
    // Halt marks the CPU halted without changing registers.
    trainer.reset();
    trainer.cpu.regs.pc = 0x2000;
    let state = trainer.halt_cpu().unwrap();
    assert_eq!(state["halted"], true);
    assert_eq!(state["state"], "halted");
    assert_eq!(reg(&state, "PC"), 0x2000);
    // Initialize clears RAM and resets CPU/trainer.
    let state = trainer.reset_all();
    assert_eq!(state["state"], "ready");
    assert_eq!(state["display_text"], "C 08");
    assert_eq!(trainer.cpu.mem.read(0x2000), 0);
    assert_eq!(state["memory"]["base"], 0);
}

#[test]
fn assembler_errors_do_not_load_partial_program() {
    let mut trainer = Trainer::new();
    let payload = trainer
        .assemble_and_load("LXI H, 2050H\nFOO A, B\nHLT", 0x2000)
        .unwrap();
    assert_eq!(payload["ok"], false);
    assert!(!payload["errors"].as_array().unwrap().is_empty());
    assert!(payload.get("state").is_some());
    assert_eq!(trainer.cpu.mem.read(0x2000), 0);
    assert_eq!(trainer.state, "ready");
}

#[test]
fn all_examples_assemble_and_produce_known_results() {
    let expected: [(&str, u8, &[(u16, u8)]); 6] = [
        ("addition8", 0x9F, &[(0x2052, 0x9F)]),
        ("subtract8", 0x4D, &[(0x2052, 0x4D)]),
        ("twos_complement", 0x96, &[(0x2051, 0x96)]),
        ("largest", 0x7F, &[(0x2070, 0x7F)]),
        ("sum_array", 0xA0, &[(0x2070, 0xA0)]),
        ("multiply8", 0x09, &[(0x2070, 0x3F), (0x2071, 0x00)]),
    ];
    let all = examples();
    assert_eq!(all.len(), expected.len());
    for example in &all {
        let (_, a_value, memory_checks) = expected
            .iter()
            .find(|(id, _, _)| *id == example.id)
            .unwrap_or_else(|| panic!("unexpected example {}", example.id));
        let mut trainer = Trainer::new();
        let payload = trainer.assemble_and_load(example.code, 0x2000).unwrap();
        assert_eq!(payload["ok"], true, "{}: {:?}", example.id, payload["errors"]);
        let state = trainer.run_from_pc().unwrap();
        assert_eq!(state["state"], "halted", "{}: {}", example.id, state["status"]);
        assert_eq!(reg(&state, "A"), *a_value as i64, "{}", example.id);
        for (address, value) in *memory_checks {
            assert_eq!(trainer.cpu.mem.read(*address), *value, "{} at {address:04X}", example.id);
        }
        if example.id == "multiply8" {
            assert_eq!(reg(&state, "HL"), 0x003F);
        }
    }
}

#[test]
fn memory_window_scroll_base_and_rows_reflect_changes() {
    let mut trainer = Trainer::new();
    let state = trainer.set_memory_base(0x2004);
    assert_eq!(state["memory"]["base"], 0x2000);
    assert_eq!(state["memory"]["rows"][0]["addr"], 0x2000);
    assert_eq!(state["memory"]["rows"].as_array().unwrap().len(), 32);
    let state = trainer.set_memory_base(0xFFFF);
    assert_eq!(state["memory"]["base"], 0xFF00);
    assert_eq!(state["memory"]["rows"][31]["addr"], 0xFFF8);
    assert_eq!(state["memory"]["rows"][31]["bytes"].as_array().unwrap().len(), 8);
    let state = trainer.set_memory_base(-5);
    assert_eq!(state["memory"]["base"], 0);
    trainer.cpu.mem.write(0x2007, 0xAB);
    let state = trainer.set_memory_base(0x2000);
    assert_eq!(state["memory"]["rows"][0]["bytes"][7], 0xAB);
    // EXMEM auto-centres the panel on the examined address.
    press(&mut trainer, &["rel"]);
    type_hex(&mut trainer, "2050");
    assert_eq!(trainer.state_dict()["memory"]["base"], 0x2040);
}

#[test]
fn clock_configuration_and_revision_updates() {
    let mut trainer = Trainer::new();
    let rev = trainer.revision;
    let state = trainer.set_clock(6_144_000).unwrap();
    assert_eq!(state["clock_hz"], 6_144_000);
    assert_eq!(trainer.revision, rev + 1);
    for hz in [500_000, 1_000_000, 2_000_000, 3_072_000] {
        assert_eq!(trainer.set_clock(hz).unwrap()["clock_hz"], hz);
    }
    assert!(trainer.set_clock(0).is_err());
    assert!(trainer.set_clock(100_000_000).is_err());
}

#[test]
fn panel_controls_are_blocked_while_an_exam_is_active() {
    let mut trainer = Trainer::new();
    enter_bytes(&mut trainer, 0x2000, &[0x76]);
    trainer.exam_active = true;
    assert!(trainer.run_from_pc().is_err());
    assert!(trainer.step_from_pc().is_err());
    assert!(trainer.halt_cpu().is_err());
    let mut code = std::collections::BTreeMap::new();
    code.insert(0x2000u16, 0x76u8);
    assert!(trainer.load_program(&code, 0x2000).is_err());
    assert!(trainer.assemble_and_load("HLT", 0x2000).is_err());
    assert!(trainer.set_clock(1_000_000).is_err());
    // The physical keypad still works.
    let state = trainer.press_key("rel");
    assert_eq!(state["state"], "exmem_addr");
    assert!(state.get("registers").is_none());
    assert!(state.get("memory").is_none());
}

#[test]
fn reset_keeps_ram_while_initialize_clears_it() {
    let mut trainer = Trainer::new();
    trainer.cpu.mem.write(0x2000, 0x76);
    trainer.cpu.regs.pc = 0x2000;
    press(&mut trainer, &["reset"]);
    assert_eq!(trainer.cpu.mem.read(0x2000), 0x76);
    assert_eq!(trainer.cpu.regs.pc, 0);
    // Initialize via panel clears memory.
    trainer.reset_all();
    assert_eq!(trainer.cpu.mem.read(0x2000), 0);
}

#[test]
fn instruction_disassembly_helper() {
    let mut trainer = Trainer::new();
    trainer.cpu.mem.load(0x2000, &[0x21, 0x50, 0x20]);
    let (text, size) = trainer.instruction_at(0x2000);
    assert_eq!(text, "LXI H,2050H");
    assert_eq!(size, 3);
}
