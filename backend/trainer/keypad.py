"""Physical keypad layout and configurable button-to-operation mapping.

Boards of this type have two levels:
  * Direct (lower) functions: the bottom label on the key.
  * Shifted (upper) functions: the top label on the key.

Direct commands therefore include INT, DATA, SI, EXMEM, B.M., GO, PRE and
NEXT.  Hold SHIFT (or latch the SHIFT key) to use VCT, INSD, DELD, EXREG,
REL, INS, DEL, STRNG and MEMC.  Hex keys always type their digit.
"""

from dataclasses import asdict, dataclass


@dataclass(frozen=True)
class KeyDef:
    id: str
    row: int
    col: int
    top: str
    bottom: str
    kind: str          # "function" or "hex"
    fill_dot: bool = False


KEY_ROWS = [
    ["reset", "vct", "shift", "C", "D", "E", "F"],
    ["exreg", "insd", "deld", "8", "9", "A", "B"],
    ["rel", "ins", "del", "4", "5", "6", "7"],
    ["strng", "memc", "fill", "0", "1", "2", "3"],
]

HEX_DIGITS = set("0123456789ABCDEF")

# id: (top label, bottom label, fill dot)
FUNCTION_LABELS = {
    "reset": ("", "RESET", False),
    "vct": ("VCT", "INT", False),
    "shift": ("SHIFT", "", False),
    "exreg": ("EXREG", "SI", False),
    "insd": ("INSD", "DATA", False),
    "deld": ("DELD", "DATA", False),
    "rel": ("REL", "EXMEM", False),
    "ins": ("INS", "B.M.", False),
    "del": ("DEL", "GO", False),
    "strng": ("STRNG", "PRE", False),
    "memc": ("MEMC", "NEXT", False),
    "fill": ("", "", True),
}

# Bottom labels printed on the hexadecimal keys.  They are register
# identifiers for EXREG (plus CRT and I).  Hex keys still type digits in
# normal operation.
HEX_ALT_LABELS = {
    "8": "H", "9": "L", "4": "PCH", "5": "PCL", "6": "SPH", "7": "SPL",
    "2": "CRT", "3": "I",
}


def _build_keys():
    keys = {}
    for row_index, row in enumerate(KEY_ROWS):
        for col_index, key_id in enumerate(row):
            if key_id in FUNCTION_LABELS:
                top, bottom, dot = FUNCTION_LABELS[key_id]
                kind = "function"
            else:
                top, bottom, dot = key_id, HEX_ALT_LABELS.get(key_id, ""), False
                kind = "hex"
            keys[key_id] = KeyDef(key_id, row_index, col_index, top, bottom, kind, dot)
    return keys


KEYS = _build_keys()

# Configurable button-to-operation mapping.  Keep operating logic here so
# that a different trainer monitor can be supported by changing this table.
KEY_OPERATIONS = {
    "reset": {"default": "RESET", "shift": "RESET"},
    "vct": {"default": "INT", "shift": "VCT"},
    "shift": {"default": "SHIFT", "shift": "SHIFT"},
    "exreg": {"default": "SI", "shift": "EXREG"},
    "insd": {"default": "DATA", "shift": "INSD"},
    "deld": {"default": "DATA", "shift": "DELD"},
    "rel": {"default": "EXMEM", "shift": "REL"},
    "ins": {"default": "BM", "shift": "INS"},
    "del": {"default": "GO", "shift": "DEL"},
    "strng": {"default": "PRE", "shift": "STRNG"},
    "memc": {"default": "NEXT", "shift": "MEMC"},
    "fill": {"default": "FILL", "shift": "FILL"},
}
for _digit in HEX_DIGITS:
    KEY_OPERATIONS[_digit] = {"default": "HEX", "shift": "HEX"}

# Keys whose shifted function is a different command (for the UI help text).
SHIFTED_KEYS = [key for key in KEY_OPERATIONS if key not in HEX_DIGITS and key not in ("reset", "shift", "fill")]


def keypad_payload() -> dict:
    """Layout sent to the frontend.  Both modes render this same layout."""
    rows = []
    for row in KEY_ROWS:
        rows.append([asdict(KEYS[key_id]) for key_id in row])
    return {"rows": rows, "rows_count": len(KEY_ROWS), "cols_count": 7}


def operation_for(key_id: str, shifted: bool) -> str | None:
    """Resolve a physical key to a monitor operation."""
    entry = KEY_OPERATIONS.get(key_id)
    if entry is None:
        return None
    return entry["shift"] if shifted else entry["default"]
