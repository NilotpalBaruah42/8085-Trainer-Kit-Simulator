"""Examination evaluator.

Marks are awarded only from the resulting CPU register and memory state.
Key sequences are never inspected, so a student cannot earn marks just by
pressing a particular sequence of buttons.
"""


def _actual_value(check, cpu):
    if check.kind == "memory":
        return cpu.mem.read(check.target)
    regs = cpu.regs.to_dict()
    if check.kind == "register":
        return regs[check.target.upper()]
    if check.kind == "flag":
        return regs["flags"][check.target.upper()]
    raise ValueError(f"Unknown check kind: {check.kind}")


def _target_text(check) -> str:
    if check.kind == "memory":
        return f"Memory[{check.target:04X}H]"
    if check.kind == "register":
        return f"Register {check.target}"
    return f"Flag {check.target}"


def _format_value(check, value) -> str:
    if check.kind == "register" and check.target.upper() in ("PC", "SP", "BC", "DE", "HL"):
        return f"{value:04X}H"
    if check.kind == "memory":
        return f"{value:02X}H"
    if check.kind == "flag":
        return "1" if value else "0"
    return f"{value:02X}H"


def evaluate_question(question, cpu) -> dict:
    """Evaluate one question against the live CPU/memory state."""
    results = []
    score = 0
    total = 0
    for check in question.checks:
        actual = _actual_value(check, cpu)
        passed = actual == check.expected
        awarded = check.marks if passed else 0
        score += awarded
        total += check.marks
        if passed:
            message = f"Correct: {_format_value(check, actual)}."
        else:
            message = (f"Not correct. Expected {_format_value(check, check.expected)}, "
                       f"found {_format_value(check, actual)}.")
        results.append({
            "label": check.label,
            "kind": check.kind,
            "target": _target_text(check),
            "passed": passed,
            "marks": check.marks,
            "marks_awarded": awarded,
            "expected": _format_value(check, check.expected),
            "actual": _format_value(check, actual),
            "message": message,
        })

    if score == total and total > 0:
        status = "correct"
        feedback = f"Correct. Full marks: {score} of {total}."
    elif score > 0:
        status = "partial"
        feedback = f"Partially correct: {score} of {total} marks. Review the checks below."
    else:
        status = "incorrect"
        feedback = f"Incorrect: 0 of {total} marks. Check the program and try the next question."

    return {
        "question_id": question.id,
        "score": score,
        "total": total,
        "correct": score == total and total > 0,
        "status": status,
        "checks": results,
        "feedback": feedback,
    }
