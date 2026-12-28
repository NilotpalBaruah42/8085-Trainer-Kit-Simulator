//! Examination question bank.
//!
//! Expected results live only here in the backend. The frontend receives the
//! prompt and input data, but never the checks or expected values before the
//! student submits a question.

#[derive(Clone, Copy, Debug)]
pub enum Target {
    Memory(u16),
    Register(&'static str),
    Flag(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub struct Check {
    pub kind: &'static str, // "memory", "register" or "flag"
    pub target: Target,
    pub expected: u16,
    pub marks: u32,
    pub label: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct ExamQuestion {
    pub id: &'static str,
    pub title: &'static str,
    pub prompt: &'static str,
    pub setup: &'static [(u16, u8)],
    pub checks: &'static [Check],
}

impl ExamQuestion {
    pub fn marks(&self) -> u32 {
        self.checks.iter().map(|check| check.marks).sum()
    }

    pub fn setup_text(&self) -> String {
        let mut setup: Vec<(u16, u8)> = self.setup.to_vec();
        setup.sort_by_key(|(addr, _)| *addr);
        setup
            .iter()
            .map(|(addr, value)| format!("{addr:04X}H = {value:02X}H"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

const fn mem(address: u16, expected: u16, marks: u32, label: &'static str) -> Check {
    Check {
        kind: "memory",
        target: Target::Memory(address),
        expected,
        marks,
        label,
    }
}

const fn reg(name: &'static str, expected: u16, marks: u32, label: &'static str) -> Check {
    Check {
        kind: "register",
        target: Target::Register(name),
        expected,
        marks,
        label,
    }
}

const fn flag(name: &'static str, expected: u16, marks: u32, label: &'static str) -> Check {
    Check {
        kind: "flag",
        target: Target::Flag(name),
        expected,
        marks,
        label,
    }
}

static QUESTIONS: [ExamQuestion; 6] = [
    ExamQuestion {
        id: "q1",
        title: "8-bit addition",
        prompt: "Add the two 8-bit numbers stored at 2050H and 2051H. Write a program starting at 2000H, store the 8-bit sum at 2052H, and stop the program with HLT.",
        setup: &[(0x2050, 0x49), (0x2051, 0x56)],
        checks: &[
            mem(0x2052, 0x9F, 3, "Memory[2052H] holds the sum 9FH"),
            reg("A", 0x9F, 1, "Register A holds the sum 9FH"),
        ],
    },
    ExamQuestion {
        id: "q2",
        title: "8-bit subtraction",
        prompt: "Subtract the byte at 2051H from the byte at 2050H. Write a program starting at 2000H, store the 8-bit result at 2052H, and stop with HLT. Leave the carry flag clear when no borrow occurs.",
        setup: &[(0x2050, 0x84), (0x2051, 0x37)],
        checks: &[
            mem(0x2052, 0x4D, 3, "Memory[2052H] holds the difference 4DH"),
            reg("A", 0x4D, 1, "Register A holds the difference 4DH"),
            flag("CY", 0, 1, "Carry flag is clear (no borrow)"),
        ],
    },
    ExamQuestion {
        id: "q3",
        title: "2's complement",
        prompt: "Find the 2's complement of the byte stored at 2050H. Write a program starting at 2000H, store the result at 2051H, and stop with HLT.",
        setup: &[(0x2050, 0x6A)],
        checks: &[
            mem(0x2051, 0x96, 3, "Memory[2051H] holds the 2's complement 96H"),
            reg("A", 0x96, 1, "Register A holds the result 96H"),
        ],
    },
    ExamQuestion {
        id: "q4",
        title: "Largest number in an array",
        prompt: "The count is at 2060H and the array starts at 2061H. Find the largest array element. Write a program starting at 2000H, store the largest element at 2070H, and stop with HLT. Leave the largest element in register A.",
        setup: &[
            (0x2060, 0x04),
            (0x2061, 0x12),
            (0x2062, 0x7F),
            (0x2063, 0x45),
            (0x2064, 0x23),
        ],
        checks: &[
            mem(0x2070, 0x7F, 4, "Memory[2070H] holds the largest element 7FH"),
            reg("A", 0x7F, 1, "Register A holds the largest element 7FH"),
        ],
    },
    ExamQuestion {
        id: "q5",
        title: "Sum of an array",
        prompt: "The count is at 2060H and the array starts at 2061H. Find the 8-bit sum of all elements. Write a program starting at 2000H, store the sum at 2070H, and stop with HLT. Leave the sum in register A; the sum must not generate a carry.",
        setup: &[
            (0x2060, 0x04),
            (0x2061, 0x10),
            (0x2062, 0x20),
            (0x2063, 0x30),
            (0x2064, 0x40),
        ],
        checks: &[
            mem(0x2070, 0xA0, 3, "Memory[2070H] holds the sum A0H"),
            reg("A", 0xA0, 1, "Register A holds the sum A0H"),
            flag("CY", 0, 1, "Carry flag is clear"),
        ],
    },
    ExamQuestion {
        id: "q6",
        title: "8-bit multiplication",
        prompt: "Multiply the byte at 2050H by the byte at 2051H using repeated addition. Write a program starting at 2000H. Store the low byte of the 16-bit product at 2070H and the high byte at 2071H (low byte first). Leave the 16-bit product in register pair HL and stop with HLT.",
        setup: &[(0x2050, 0x07), (0x2051, 0x09)],
        checks: &[
            mem(0x2070, 0x3F, 2, "Memory[2070H] holds the low product byte 3FH"),
            mem(0x2071, 0x00, 2, "Memory[2071H] holds the high product byte 00H"),
            reg("HL", 0x003F, 2, "Register pair HL holds the product 003FH"),
        ],
    },
];

pub fn questions() -> &'static [ExamQuestion] {
    &QUESTIONS
}

pub fn total_marks() -> u32 {
    QUESTIONS.iter().map(|q| q.marks()).sum()
}

pub fn question_count() -> usize {
    QUESTIONS.len()
}
