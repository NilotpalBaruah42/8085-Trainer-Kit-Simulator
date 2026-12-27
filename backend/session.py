"""Application session and WebSocket message handling.

Each WebSocket connection creates its own AppSession, so every visitor gets
an independent trainer, 8085 CPU, 64 KB memory and examination session.
Messages for one connection are handled under that session's asyncio lock in
arrival order, which keeps rapid key presses in sequence with no polling.
"""

import asyncio

from .exam.exam_manager import ExamError, ExamManager
from .trainer.keypad import KEYS, keypad_payload
from .trainer.operations import Trainer


class AppSession:
    def __init__(self):
        self.trainer = Trainer()
        self.exam = ExamManager(self.trainer)
        self.lock = asyncio.Lock()

    def init_payload(self) -> dict:
        return {
            "type": "init",
            "state": self.trainer.state_dict(),
            "exam": self.exam.state(),
            "keypad": keypad_payload(),
        }

def _exam_message(session: AppSession) -> dict:
    return {"type": "exam", "exam": session.exam.state(), "state": session.trainer.state_dict()}


def _state_message(session: AppSession) -> dict:
    message = {"type": "state", "state": session.trainer.state_dict()}
    if session.exam.active:
        message["exam"] = session.exam.state()
    return message


def handle_message(session: AppSession, msg: dict) -> dict:
    """Process one decoded WebSocket message and return the response."""
    if not isinstance(msg, dict):
        raise ValueError("Message must be a JSON object.")
    kind = msg.get("type")

    if kind == "ping":
        return {"type": "pong"}

    # ------------------------------------------------------------- keys
    if kind == "key":
        key = msg.get("key")
        if not isinstance(key, str):
            raise ValueError("A key id is required.")
        if key not in KEYS:
            raise ValueError(f"Unknown key: {key}")
        if session.exam.active and not session.exam.accepts_keypad():
            exam_state = session.exam.state()
            return {
                "type": "exam",
                "exam": exam_state,
                "state": session.trainer.state_dict(),
                "error": "The examination is finished." if exam_state.get("finished")
                else "This question is submitted. Move to the next question to continue.",
            }
        session.trainer.press_key(key)
        return _state_message(session)

    if kind == "shift":
        down = bool(msg.get("down"))
        if session.exam.active and down and not session.exam.accepts_keypad():
            session.trainer.set_shift_held(False)
            return _state_message(session)
        session.trainer.set_shift_held(down)
        return _state_message(session)

    # ---------------------------------------------------- trainer panels
    if kind == "set_memory_base":
        if session.trainer.exam_active:
            raise PermissionError("Debug panels are disabled during an examination.")
        try:
            base = int(msg.get("base", 0))
        except (TypeError, ValueError) as exc:
            raise ValueError("Memory base must be a number.") from exc
        session.trainer.set_memory_base(base)
        return {"type": "state", "state": session.trainer.state_dict()}

    if kind == "panel":
        if session.trainer.exam_active:
            raise PermissionError("Front-panel controls are disabled during an examination. Use the trainer keypad.")
        action = str(msg.get("action", "")).lower()
        if action == "reset":
            return {"type": "state", "state": session.trainer.reset()}
        if action == "initialize":
            return {"type": "state", "state": session.trainer.reset_all()}
        if action == "run":
            return {"type": "state", "state": session.trainer.run_from_pc()}
        if action == "step":
            return {"type": "state", "state": session.trainer.step_from_pc()}
        if action == "halt":
            return {"type": "state", "state": session.trainer.halt_cpu()}
        if action == "set_clock":
            try:
                hz = int(msg.get("hz"))
            except (TypeError, ValueError) as exc:
                raise ValueError("Clock frequency must be a number.") from exc
            return {"type": "state", "state": session.trainer.set_clock(hz)}
        if action == "load_asm":
            source = msg.get("source", "")
            if not isinstance(source, str):
                raise ValueError("Assembly source must be text.")
            origin = msg.get("origin", 0x2000)
            try:
                origin = int(origin)
            except (TypeError, ValueError):
                origin = 0x2000
            payload = session.trainer.assemble_and_load(source, default_origin=origin)
            payload["type"] = "assembled"
            return payload
        raise ValueError(f"Unknown panel action: {action}")

    # ------------------------------------------------------------- exam
    if kind == "exam_start":
        session.exam.start_exam()
        message = _exam_message(session)
        message["event"] = "start"
        return message
    if kind == "exam_goto":
        try:
            session.exam.goto(msg.get("index"))
        except ExamError as exc:
            raise ValueError(str(exc)) from exc
        return _exam_message(session)
    if kind == "exam_submit":
        try:
            session.exam.submit_current()
        except ExamError as exc:
            raise ValueError(str(exc)) from exc
        message = _exam_message(session)
        message["event"] = "submit"
        return message
    if kind == "exam_status":
        session.exam.state()
        return _exam_message(session)
    if kind == "exam_exit":
        result = session.exam.exit_exam()
        return {
            "type": "exam_exit",
            "exam": session.exam.state(),
            "summary": result["summary"],
            "was_finished": result["was_finished"],
            "state": result["state"],
        }

    raise ValueError(f"Unknown message type: {kind}")

