"""Examination session manager.

The manager owns the exam workflow (start, navigation, submission, timer)
and delegates marking to evaluator.py.  It uses the same Trainer instance
and the same physical keypad as Trainer Kit mode.
"""

import math
import time

from . import question_bank as bank
from .evaluator import evaluate_question


class ExamError(Exception):
    """Raised for invalid examination actions."""


class ExamManager:
    def __init__(self, trainer, duration_seconds: float = 20 * 60, questions=None, now=None):
        self.trainer = trainer
        self.duration_seconds = float(duration_seconds)
        self.questions = list(questions) if questions is not None else list(bank.QUESTIONS)
        self._now = now or time.time
        self.active = False
        self.finished = False
        self.current_index = 0
        self.started_at = None
        self.deadline = None
        self.finished_at = None
        self.records: dict[str, dict] = {}

    # ------------------------------------------------------------------
    # Properties
    # ------------------------------------------------------------------
    @property
    def total_marks(self) -> int:
        return sum(q.marks for q in self.questions)

    @property
    def current_question(self):
        return self.questions[self.current_index]

    def _score(self) -> int:
        return sum(result["score"] for result in self.records.values())

    def _summary(self) -> dict:
        rows = []
        for index, question in enumerate(self.questions):
            record = self.records.get(question.id)
            rows.append({
                "number": index + 1,
                "id": question.id,
                "title": question.title,
                "marks": question.marks,
                "score": record["score"] if record else 0,
                "status": record["status"] if record else "unanswered",
            })
        score = self._score()
        total = self.total_marks
        return {
            "score": score,
            "total": total,
            "percentage": round((score / total) * 100) if total else 0,
            "correct_count": sum(1 for r in rows if r["status"] == "correct"),
            "partial_count": sum(1 for r in rows if r["status"] == "partial"),
            "incorrect_count": sum(1 for r in rows if r["status"] == "incorrect"),
            "unanswered_count": sum(1 for r in rows if r["status"] == "unanswered"),
            "questions": rows,
        }

    # ------------------------------------------------------------------
    # Workflow
    # ------------------------------------------------------------------
    def _load_question(self, index: int) -> None:
        self.current_index = index
        question = self.questions[index]
        # Fresh 64 KB memory for every question; the same trainer hardware is used.
        self.trainer.reset_all()
        for address, value in question.setup.items():
            self.trainer.memory.write(address, value)
        self.trainer.status = f"Question {index + 1}: input data loaded. Program through the keypad."
        self.trainer.revision += 1

    def start_exam(self) -> dict:
        if self.active:
            self._check_timeout()
            return self.state()
        self.active = True
        self.finished = False
        self.records = {}
        self.finished_at = None
        self.started_at = self._now()
        self.deadline = self.started_at + self.duration_seconds
        self.trainer.exam_active = True
        self._load_question(0)
        return self.state()

    def _check_timeout(self) -> bool:
        """Finish the exam automatically when the timer reaches zero."""
        if not self.active or self.finished:
            return False
        if self._now() < self.deadline:
            return False
        question = self.current_question
        if question.id not in self.records:
            self.records[question.id] = evaluate_question(question, self.trainer.cpu)
        self.finished = True
        self.finished_at = self.deadline
        return True

    def accepts_keypad(self) -> bool:
        """True only while the current question is still answerable."""
        self._check_timeout()
        if not self.active or self.finished:
            return False
        return self.current_question.id not in self.records

    def goto(self, index: int) -> dict:
        self._check_timeout()
        if not self.active:
            raise ExamError("No examination is active.")
        if self.finished:
            raise ExamError("The examination is finished.")
        try:
            index = int(index)
        except (TypeError, ValueError) as exc:
            raise ExamError("Invalid question number.") from exc
        if index < 0 or index >= len(self.questions):
            raise ExamError("Question number is out of range.")
        if index == self.current_index:
            return self.state()
        target = self.questions[index]
        if target.id in self.records:
            # Review a submitted question.  The keypad stays locked because
            # the current question is already submitted.
            self.current_index = index
        else:
            self._load_question(index)
        return self.state()

    def submit_current(self) -> dict:
        self._check_timeout()
        if not self.active:
            raise ExamError("No examination is active.")
        if self.finished:
            return self.state()
        question = self.current_question
        if question.id not in self.records:
            self.records[question.id] = evaluate_question(question, self.trainer.cpu)
        if len(self.records) == len(self.questions):
            self.finished = True
            self.finished_at = self._now()
        return self.state()

    def exit_exam(self) -> dict:
        """Leave examination mode and return to normal trainer controls."""
        self._check_timeout()
        summary = self._summary() if self.active else None
        was_active = self.active
        was_finished = self.finished
        self.active = False
        self.finished = False
        self.current_index = 0
        self.records = {}
        self.started_at = None
        self.deadline = None
        self.finished_at = None
        self.trainer.exam_active = False
        state = self.trainer.reset_all()
        return {"summary": summary, "was_active": was_active, "was_finished": was_finished, "state": state}

    # ------------------------------------------------------------------
    # Sanitised state for the frontend
    # ------------------------------------------------------------------
    def state(self) -> dict:
        if not self.active:
            return {
                "active": False,
                "finished": False,
                "questions": [],
                "current": None,
                "current_index": 0,
                "total_questions": len(self.questions),
                "total_marks": self.total_marks,
                "duration": int(self.duration_seconds),
            }

        self._check_timeout()
        question = self.current_question
        record = self.records.get(question.id)
        current = {
            "index": self.current_index,
            "number": self.current_index + 1,
            "id": question.id,
            "title": question.title,
            "prompt": question.prompt,
            "marks": question.marks,
            "setup_text": question.setup_text(),
            "status": "submitted" if record else "unanswered",
        }
        # Expected answers and checks are only included after submission.
        if record is not None:
            current["result"] = record

        remaining = max(0.0, self.deadline - self._now()) if self.deadline is not None else 0.0
        questions = []
        for index, q in enumerate(self.questions):
            rec = self.records.get(q.id)
            questions.append({
                "index": index,
                "number": index + 1,
                "id": q.id,
                "title": q.title,
                "marks": q.marks,
                "status": "submitted" if rec else "unanswered",
                "score": rec["score"] if rec else None,
            })

        return {
            "active": True,
            "finished": self.finished,
            "current_index": self.current_index,
            "current": current,
            "questions": questions,
            "total_questions": len(self.questions),
            "total_marks": self.total_marks,
            "score": self._score(),
            "time_remaining": int(math.ceil(remaining)),
            "duration": int(self.duration_seconds),
            "progress": {"answered": len(self.records), "total": len(self.questions)},
            "keypad_locked": self.finished or record is not None,
            "summary": self._summary() if self.finished else None,
        }
