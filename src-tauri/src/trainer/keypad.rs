//! Physical keypad layout and configurable button-to-operation mapping.
//!
//! Boards of this type have two levels:
//!   * Direct (lower) functions: the bottom label on the key.
//!   * Shifted (upper) functions: the top label on the key.

use serde_json::{json, Value};

#[derive(Clone, Copy, Debug)]
pub struct KeyDef {
    pub id: &'static str,
    pub row: u8,
    pub col: u8,
    pub top: &'static str,
    pub bottom: &'static str,
    pub kind: &'static str, // "function" or "hex"
    pub fill_dot: bool,
}

pub const KEY_ROWS: [[&str; 7]; 4] = [
    ["reset", "vct", "shift", "C", "D", "E", "F"],
    ["exreg", "insd", "deld", "8", "9", "A", "B"],
    ["rel", "ins", "del", "4", "5", "6", "7"],
    ["strng", "memc", "fill", "0", "1", "2", "3"],
];

pub const HEX_DIGITS: &str = "0123456789ABCDEF";

pub fn is_hex_digit(key: &str) -> bool {
    key.len() == 1 && HEX_DIGITS.contains(key)
}

pub fn is_key(key: &str) -> bool {
    KEY_ROWS.iter().flatten().any(|id| *id == key)
}

fn key_def(id: &str) -> Option<KeyDef> {
    let mut row = 0u8;
    let mut col = 0u8;
    let mut found = false;
    for (r, keys) in KEY_ROWS.iter().enumerate() {
        for (c, key) in keys.iter().enumerate() {
            if *key == id {
                row = r as u8;
                col = c as u8;
                found = true;
            }
        }
    }
    if !found {
        return None;
    }
    // id: (top label, bottom label, fill dot)
    let (top, bottom, fill_dot, kind): (&'static str, &'static str, bool, &'static str) =
        match id {
            "reset" => ("", "RESET", false, "function"),
            "vct" => ("VCT", "INT", false, "function"),
            "shift" => ("SHIFT", "", false, "function"),
            "exreg" => ("EXREG", "SI", false, "function"),
            "insd" => ("INSD", "DATA", false, "function"),
            "deld" => ("DELD", "DATA", false, "function"),
            "rel" => ("REL", "EXMEM", false, "function"),
            "ins" => ("INS", "B.M.", false, "function"),
            "del" => ("DEL", "GO", false, "function"),
            "strng" => ("STRNG", "PRE", false, "function"),
            "memc" => ("MEMC", "NEXT", false, "function"),
            "fill" => ("", "", true, "function"),
            _ => {
                // Hex keys: the top label is the digit; the bottom is the
                // EXREG register identifier printed on the key.
                let bottom = match id {
                    "8" => "H",
                    "9" => "L",
                    "4" => "PCH",
                    "5" => "PCL",
                    "6" => "SPH",
                    "7" => "SPL",
                    "2" => "CRT",
                    "3" => "I",
                    _ => "",
                };
                (static_id(id), bottom, false, "hex")
            }
        };
    Some(KeyDef {
        id: static_id(id),
        row,
        col,
        top,
        bottom,
        kind,
        fill_dot,
    })
}

/// Key ids are the static strings used by KEY_ROWS.
fn static_id(id: &str) -> &'static str {
    for row in KEY_ROWS.iter() {
        for key in row.iter() {
            if *key == id {
                return key;
            }
        }
    }
    ""
}

/// Layout sent to the frontend. Both modes render this same layout.
pub fn keypad_payload() -> Value {
    let mut rows = Vec::new();
    for row in KEY_ROWS.iter() {
        let mut out_row = Vec::new();
        for id in row.iter() {
            let def = key_def(id).expect("key exists");
            out_row.push(json!({
                "id": def.id,
                "row": def.row,
                "col": def.col,
                "top": def.top,
                "bottom": def.bottom,
                "kind": def.kind,
                "fill_dot": def.fill_dot,
            }));
        }
        rows.push(Value::Array(out_row));
    }
    json!({ "rows": rows, "rows_count": KEY_ROWS.len(), "cols_count": 7 })
}

/// Resolve a physical key to a monitor operation.
pub fn operation_for(key_id: &str, shifted: bool) -> Option<&'static str> {
    let (default, shift) = match key_id {
        "reset" => ("RESET", "RESET"),
        "vct" => ("INT", "VCT"),
        "shift" => ("SHIFT", "SHIFT"),
        "exreg" => ("SI", "EXREG"),
        "insd" => ("DATA", "INSD"),
        "deld" => ("DATA", "DELD"),
        "rel" => ("EXMEM", "REL"),
        "ins" => ("BM", "INS"),
        "del" => ("GO", "DEL"),
        "strng" => ("PRE", "STRNG"),
        "memc" => ("NEXT", "MEMC"),
        "fill" => ("FILL", "FILL"),
        _ if is_hex_digit(key_id) => ("HEX", "HEX"),
        _ => return None,
    };
    Some(if shifted { shift } else { default })
}
