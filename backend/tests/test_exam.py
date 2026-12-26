"""Examination workflow and evaluation tests."""

import json

import pytest

from backend.emulator import CPU
from backend.exam import question_bank as bank
from backend.exam.evaluator import evaluate_question
from backend.exam.exam_manager import ExamError, ExamManager
from backend.trainer.operations import Trainer
from backend.tests.helpers import enter_bytes, press, type_hex


FORBIDDEN_BEFORE_SUBMIT = {"expected", "actual", "checks", "result", "feedback"}


def find_keys(obj, found=None):
    found = set() if found is None else found
    if isinstance(obj, dict):
        for key, value in obj.items():
            found.add(key)
            find_keys(value, found)
    elif isinstance(obj, list):
        for item in obj:
            find_keys(item, found)
    return found


def apply_expected_state(trainer, question):
    """Test helper: set CPU/memory to the correct result without key sequences."""
    for check in question.checks:
        if check.kind == "memory":
            trainer.memory.write(check.target, check.expected)
        elif check.kind == "register":
            if check.target == "HL":
                trainer.cpu.regs.hl = check.expected
            elif check.target in ("BC", "DE"):
                trainer.cpu.regs.set_pair(check.target, check.expected)
            elif check.target in ("PC", "SP"):
                setattr(trainer.cpu.regs, check.target.lower(), check.expected)
            else:
                trainer.cpu.regs.set8(check.target.lower(), check.expected)
        elif check.kind == "flag":
            setattr(trainer.cpu.regs.flags, check.target.lower(), bool(check.expected))


# ---------------------------------------------------------------------------
# Question bank
# ---------------------------------------------------------------------------
def test_question_bank_marks_and_setup():
    assert len(bank.QUESTIONS) == 6
    assert bank.question_count() == 6
    assert [q.marks for q in bank.QUESTIONS] == [4, 5, 4, 5, 5, 6]
    assert bank.TOTAL_MARKS == 29 == sum(q.marks for q in bank.QUESTIONS)
    for question in bank.QUESTIONS:
        assert question.marks == sum(c.marks for c in question.checks)
        assert question.setup, question.id
        for check in question.checks:
            if check.kind == "memory":
                # A correct result must never already exist in the setup data.
                assert check.target not in question.setup or question.setup[check.target] != check.expected
        assert question.id not in json.dumps(question.setup_text())


# ---------------------------------------------------------------------------
# Evaluator
# ---------------------------------------------------------------------------
def test_evaluator_awards_zero_for_untouched_memory():
    cpu = CPU()
    q1 = bank.QUESTIONS[0]
    cpu.mem.write(0x2050, 0x49)
    cpu.mem.write(0x2051, 0x56)
    result = evaluate_question(q1, cpu)
    assert result["score"] == 0 and result["total"] == 4
    assert result["status"] == "incorrect" and result["correct"] is False
    assert len(result["checks"]) == 2
    assert all(not c["passed"] for c in result["checks"])
    assert result["checks"][0]["actual"] == "00H" and result["checks"][0]["expected"] == "9FH"


def test_evaluator_partial_and_full_marks_from_actual_state():
    cpu = CPU()
    q1 = bank.QUESTIONS[0]
    cpu.mem.write(0x2052, 0x9F)
    cpu.regs.a = 0x00
    result = evaluate_question(q1, cpu)
    assert result["score"] == 3 and result["status"] == "partial" and not result["correct"]
    assert result["checks"][0]["passed"] and not result["checks"][1]["passed"]
    cpu.regs.a = 0x9F
    result = evaluate_question(q1, cpu)
    assert result["score"] == 4 and result["status"] == "correct" and result["correct"]
    assert result["feedback"].startswith("Correct")


def test_evaluator_register_pair_and_multi_byte_partial_marks():
    cpu = CPU()
    q6 = bank.QUESTIONS[5]
    cpu.mem.write(0x2070, 0x3F)
    cpu.mem.write(0x2071, 0x01)
    cpu.regs.hl = 0x1234
    result = evaluate_question(q6, cpu)
    assert result["score"] == 2 and result["total"] == 6
    assert result["status"] == "partial"
    assert [c["passed"] for c in result["checks"]] == [True, False, False]
    cpu.mem.write(0x2071, 0x00)
    cpu.regs.hl = 0x003F
    result = evaluate_question(q6, cpu)
    assert result["score"] == 6 and result["correct"] is True


def test_evaluator_flag_check_and_wrong_carry():
    cpu = CPU()
    q2 = bank.QUESTIONS[1]
    cpu.mem.write(0x2052, 0x4D)
    cpu.regs.a = 0x4D
    cpu.regs.flags.cy = True
    result = evaluate_question(q2, cpu)
    assert result["score"] == 4 and result["total"] == 5 and result["status"] == "partial"
    assert result["checks"][2]["target"] == "Flag CY"
    assert result["checks"][2]["actual"] == "1" and result["checks"][2]["expected"] == "0"
    cpu.regs.flags.cy = False
    assert evaluate_question(q2, cpu)["score"] == 5


# ---------------------------------------------------------------------------
# Exam manager workflow
# ---------------------------------------------------------------------------
def test_exam_start_sanitises_state_and_prepares_question():
    trainer = Trainer()
    manager = ExamManager(trainer, duration_seconds=600)
    assert manager.state()["active"] is False
    state = manager.start_exam()
    assert state["active"] is True and state["finished"] is False
    assert state["current"]["number"] == 1
    assert state["current"]["status"] == "unanswered"
    assert "result" not in state["current"]
    assert not (FORBIDDEN_BEFORE_SUBMIT & find_keys(state)), FORBIDDEN_BEFORE_SUBMIT & find_keys(state)
    raw = json.dumps(state)
    assert "9FH" not in raw.replace("49FH", "")  # expected answer is not sent
    assert trainer.exam_active is True
    assert trainer.memory.read(0x2050) == 0x49 and trainer.memory.read(0x2051) == 0x56
    assert trainer.memory.read(0x2000) == 0x00 and trainer.memory.read(0x2052) == 0x00
    assert trainer.display.summary == "C 08"
    assert trainer.cpu.regs.pc == 0
    assert state["total_marks"] == 29 and state["score"] == 0
    assert state["progress"] == {"answered": 0, "total": 6}
    assert len(state["questions"]) == 6
    assert all(q["status"] == "unanswered" for q in state["questions"])
    # Starting again while active does not reset the session.
    again = manager.start_exam()
    assert again["current"]["number"] == 1 and again["time_remaining"] <= 600


def test_exam_q1_solved_through_physical_keypad_flow():
    trainer = Trainer()
    manager = ExamManager(trainer, duration_seconds=600)
    manager.start_exam()
    # MVI A,49H; ADI 56H; STA 2052H; HLT, entered entirely with trainer keys.
    enter_bytes(trainer, 0x2000, [0x3E, 0x49, 0xC6, 0x56, 0x32, 0x52, 0x20, 0x76])
    press(trainer, "del")
    type_hex(trainer, "2000")
    press(trainer, "fill")
    assert trainer.state == "halted" and trainer.cpu.regs.a == 0x9F
    assert trainer.memory.read(0x2052) == 0x9F
    state = manager.submit_current()
    current = state["current"]
    assert current["status"] == "submitted"
    result = current["result"]
    assert result["score"] == 4 and result["total"] == 4 and result["correct"] is True
    assert state["score"] == 4
    assert state["progress"] == {"answered": 1, "total": 6}
    assert state["finished"] is False
    assert state["keypad_locked"] is True
    assert manager.accepts_keypad() is False
    # Submitted feedback now exposes the check details.
    assert all("expected" in c and "actual" in c for c in result["checks"])
    # A different key sequence cannot change the recorded result.
    press(trainer, "reset")
    state = manager.submit_current()
    assert state["current"]["result"]["score"] == 4
    # Next question loads fresh hardware and new setup data.
    state = manager.goto(1)
    assert state["current"]["number"] == 2
    assert state["current"]["status"] == "unanswered"
    assert trainer.memory.read(0x2050) == 0x84 and trainer.memory.read(0x2051) == 0x37
    assert trainer.memory.read(0x2052) == 0x00
    assert trainer.memory.read(0x2000) == 0x00
    assert manager.accepts_keypad() is True
    assert state["score"] == 4


def test_exam_q2_solved_through_keypad_and_review_navigation():
    trainer = Trainer()
    manager = ExamManager(trainer, duration_seconds=600)
    manager.start_exam()
    manager.submit_current()  # submit Q1 untouched (0 marks) so it can be reviewed later
    manager.goto(1)  # Q2; hardware is reset for Q2.
    enter_bytes(trainer, 0x2000, [0x3E, 0x84, 0xD6, 0x37, 0x32, 0x52, 0x20, 0x76])
    press(trainer, "del")
    type_hex(trainer, "2000")
    press(trainer, "fill")
    assert trainer.state == "halted" and trainer.cpu.regs.a == 0x4D
    assert trainer.cpu.regs.flags.cy is False
    state = manager.submit_current()
    assert state["current"]["result"]["score"] == 5 and state["current"]["result"]["correct"] is True
    # Review Q1 (submitted): it is locked and its result is shown for review.
    state = manager.goto(0)
    assert state["current"]["number"] == 1 and state["keypad_locked"] is True
    assert state["current"]["result"]["score"] == 0
    assert manager.accepts_keypad() is False
    # Return to unanswered Q3: it is loaded fresh.
    state = manager.goto(2)
    assert state["current"]["number"] == 3 and state["current"]["status"] == "unanswered"
    assert trainer.memory.read(0x2050) == 0x6A
    assert trainer.display.summary == "C 08"
    with pytest.raises(ExamError):
        manager.goto(99)
    with pytest.raises(ExamError):
        manager.goto(-1)


def test_exam_all_questions_correct_summary_and_finish():
    trainer = Trainer()
    manager = ExamManager(trainer, duration_seconds=600)
    manager.start_exam()
    for index, question in enumerate(bank.QUESTIONS):
        if index > 0:
            state = manager.goto(index)
            assert state["current"]["number"] == index + 1
        apply_expected_state(trainer, question)
        state = manager.submit_current()
        assert state["current"]["result"]["score"] == question.marks, question.id
        assert state["current"]["result"]["correct"] is True
    assert state["finished"] is True
    assert state["score"] == 29 and state["progress"] == {"answered": 6, "total": 6}
    summary = state["summary"]
    assert summary["score"] == 29 and summary["total"] == 29 and summary["percentage"] == 100
    assert summary["correct_count"] == 6 and summary["unanswered_count"] == 0
    assert [row["score"] for row in summary["questions"]] == [4, 5, 4, 5, 5, 6]
    assert manager.accepts_keypad() is False
    # Navigation and further submissions do not change a finished exam.
    with pytest.raises(ExamError):
        manager.goto(0)
    again = manager.submit_current()
    assert again["score"] == 29 and again["finished"] is True


def test_exam_partial_marks_and_unanswered_question_do_not_finish():
    trainer = Trainer()
    manager = ExamManager(trainer, duration_seconds=600)
    manager.start_exam()
    manager.goto(5)  # Q6 partial: low byte correct, high byte and HL wrong
    trainer.memory.write(0x2070, 0x3F)
    trainer.memory.write(0x2071, 0x01)
    state = manager.submit_current()
    result = state["current"]["result"]
    assert result["score"] == 2 and result["total"] == 6 and result["status"] == "partial"
    assert state["finished"] is False and state["score"] == 2
    assert state["questions"][5]["status"] == "submitted" and state["questions"][5]["score"] == 2
    assert state["questions"][0]["status"] == "unanswered"


def test_exam_timer_expiry_auto_submits_current_and_finishes():
    clock = [1000.0]
    trainer = Trainer()
    manager = ExamManager(trainer, duration_seconds=10, now=lambda: clock[0])
    state = manager.start_exam()
    assert state["time_remaining"] == 10
    clock[0] = 1004.0
    assert manager.state()["time_remaining"] == 6
    assert manager.state()["finished"] is False
    clock[0] = 1011.0
    state = manager.state()
    assert state["finished"] is True and state["time_remaining"] == 0
    assert state["current"]["status"] == "submitted"
    assert state["current"]["result"]["score"] == 0
    summary = state["summary"]
    assert summary["score"] == 0 and summary["total"] == 29
    assert summary["unanswered_count"] == 5
    assert manager.accepts_keypad() is False


def test_exam_exit_restores_trainer_mode_and_returns_summary():
    trainer = Trainer()
    manager = ExamManager(trainer, duration_seconds=600)
    manager.start_exam()
    apply_expected_state(trainer, bank.QUESTIONS[0])
    manager.submit_current()
    result = manager.exit_exam()
    assert result["summary"]["score"] == 4
    assert result["was_active"] is True and result["was_finished"] is False
    assert trainer.exam_active is False
    assert manager.state()["active"] is False
    assert "registers" in result["state"] and "memory" in result["state"]
    assert trainer.memory.read(0x2000) == 0  # fresh trainer state after exit
    # Trainer controls work again and a new exam starts cleanly.
    assert trainer.set_memory_base(0x2000)["memory"]["base"] == 0x2000
    state = manager.start_exam()
    assert state["score"] == 0 and state["current"]["number"] == 1
    assert trainer.memory.read(0x2000) == 0
    manager.exit_exam()
