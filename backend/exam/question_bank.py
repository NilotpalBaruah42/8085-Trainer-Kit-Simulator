"""Examination question bank.

Expected results live only here on the backend.  The frontend receives the
prompt and input data, but never the checks or expected values before the
student submits a question.
"""

from dataclasses import dataclass, field


@dataclass(frozen=True)
class Check:
    kind: str          # "memory", "register" or "flag"
    target: object     # address, register name or flag name
    expected: int
    marks: int
    label: str


@dataclass(frozen=True)
class ExamQuestion:
    id: str
    title: str
    prompt: str
    setup: dict
    checks: tuple = field(default_factory=tuple)

    @property
    def marks(self) -> int:
        return sum(check.marks for check in self.checks)

    def setup_text(self) -> str:
        return ", ".join(f"{addr:04X}H = {value:02X}H" for addr, value in sorted(self.setup.items()))


def _mem(address, expected, marks, label):
    return Check("memory", address, expected, marks, label)


def _reg(name, expected, marks, label):
    return Check("register", name, expected, marks, label)


def _flag(name, expected, marks, label):
    return Check("flag", name, expected, marks, label)


QUESTIONS = [
    ExamQuestion(
        id="q1",
        title="8-bit addition",
        prompt=("Add the two 8-bit numbers stored at 2050H and 2051H. "
                "Write a program starting at 2000H, store the 8-bit sum at 2052H, "
                "and stop the program with HLT."),
        setup={0x2050: 0x49, 0x2051: 0x56},
        checks=(
            _mem(0x2052, 0x9F, 3, "Memory[2052H] holds the sum 9FH"),
            _reg("A", 0x9F, 1, "Register A holds the sum 9FH"),
        ),
    ),
    ExamQuestion(
        id="q2",
        title="8-bit subtraction",
        prompt=("Subtract the byte at 2051H from the byte at 2050H. "
                "Write a program starting at 2000H, store the 8-bit result at 2052H, "
                "and stop with HLT. Leave the carry flag clear when no borrow occurs."),
        setup={0x2050: 0x84, 0x2051: 0x37},
        checks=(
            _mem(0x2052, 0x4D, 3, "Memory[2052H] holds the difference 4DH"),
            _reg("A", 0x4D, 1, "Register A holds the difference 4DH"),
            _flag("CY", 0, 1, "Carry flag is clear (no borrow)"),
        ),
    ),
    ExamQuestion(
        id="q3",
        title="2's complement",
        prompt=("Find the 2's complement of the byte stored at 2050H. "
                "Write a program starting at 2000H, store the result at 2051H, "
                "and stop with HLT."),
        setup={0x2050: 0x6A},
        checks=(
            _mem(0x2051, 0x96, 3, "Memory[2051H] holds the 2's complement 96H"),
            _reg("A", 0x96, 1, "Register A holds the result 96H"),
        ),
    ),
    ExamQuestion(
        id="q4",
        title="Largest number in an array",
        prompt=("The count is at 2060H and the array starts at 2061H. "
                "Find the largest array element. Write a program starting at 2000H, "
                "store the largest element at 2070H, and stop with HLT. "
                "Leave the largest element in register A."),
        setup={0x2060: 0x04, 0x2061: 0x12, 0x2062: 0x7F, 0x2063: 0x45, 0x2064: 0x23},
        checks=(
            _mem(0x2070, 0x7F, 4, "Memory[2070H] holds the largest element 7FH"),
            _reg("A", 0x7F, 1, "Register A holds the largest element 7FH"),
        ),
    ),
    ExamQuestion(
        id="q5",
        title="Sum of an array",
        prompt=("The count is at 2060H and the array starts at 2061H. "
                "Find the 8-bit sum of all elements. Write a program starting at 2000H, "
                "store the sum at 2070H, and stop with HLT. Leave the sum in register A; "
                "the sum must not generate a carry."),
        setup={0x2060: 0x04, 0x2061: 0x10, 0x2062: 0x20, 0x2063: 0x30, 0x2064: 0x40},
        checks=(
            _mem(0x2070, 0xA0, 3, "Memory[2070H] holds the sum A0H"),
            _reg("A", 0xA0, 1, "Register A holds the sum A0H"),
            _flag("CY", 0, 1, "Carry flag is clear"),
        ),
    ),
    ExamQuestion(
        id="q6",
        title="8-bit multiplication",
        prompt=("Multiply the byte at 2050H by the byte at 2051H using repeated "
                "addition. Write a program starting at 2000H. Store the low byte of the "
                "16-bit product at 2070H and the high byte at 2071H (low byte first). "
                "Leave the 16-bit product in register pair HL and stop with HLT."),
        setup={0x2050: 0x07, 0x2051: 0x09},
        checks=(
            _mem(0x2070, 0x3F, 2, "Memory[2070H] holds the low product byte 3FH"),
            _mem(0x2071, 0x00, 2, "Memory[2071H] holds the high product byte 00H"),
            _reg("HL", 0x003F, 2, "Register pair HL holds the product 003FH"),
        ),
    ),
]

TOTAL_MARKS = sum(question.marks for question in QUESTIONS)


def get_question(index: int) -> ExamQuestion:
    return QUESTIONS[index]


def question_count() -> int:
    return len(QUESTIONS)
