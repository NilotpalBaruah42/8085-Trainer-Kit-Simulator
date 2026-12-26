"""Session message handling and end-to-end WebSocket tests."""

import pytest
from fastapi.testclient import TestClient

from backend.main import create_app
from backend.session import AppSession, handle_message


# ---------------------------------------------------------------------------
# Direct session handler tests
# ---------------------------------------------------------------------------
def test_session_exam_mode_blocks_every_debug_message_but_allows_keys():
    session = AppSession()
    response = handle_message(session, {"type": "exam_start"})
    assert response["type"] == "exam" and response["exam"]["active"] is True
    assert "registers" not in response["state"] and "memory" not in response["state"]
    assert response["state"]["exam_active"] is True

    blocked = [
        {"type": "panel", "action": "initialize"},
        {"type": "panel", "action": "reset"},
        {"type": "panel", "action": "run"},
        {"type": "panel", "action": "step"},
        {"type": "panel", "action": "halt"},
        {"type": "panel", "action": "set_clock", "hz": 6_144_000},
        {"type": "panel", "action": "load_asm", "source": "HLT"},
        {"type": "set_memory_base", "base": 0x2000},
    ]
    for message in blocked:
        with pytest.raises(PermissionError):
            handle_message(session, message)

    # Physical keypad keys are accepted and the exam state comes back with each key.
    response = handle_message(session, {"type": "key", "key": "rel"})
    assert response["type"] == "state"
    assert response["state"]["state"] == "exmem_addr"
    assert response["exam"]["active"] is True
    assert "registers" not in response["state"]

    # SHIFT messages work while the question is answerable.
    response = handle_message(session, {"type": "shift", "down": True})
    assert response["state"]["shift"] is True
    response = handle_message(session, {"type": "shift", "down": False})
    assert response["state"]["shift"] is False


def test_session_rejects_keys_after_submission_until_next_question():
    session = AppSession()
    handle_message(session, {"type": "exam_start"})
    response = handle_message(session, {"type": "exam_submit"})
    assert response["exam"]["current"]["status"] == "submitted"
    assert response["exam"]["keypad_locked"] is True
    # A key now returns an exam message with an error and does not change hardware.
    response = handle_message(session, {"type": "key", "key": "rel"})
    assert response["type"] == "exam" and "error" in response
    assert response["state"]["state"] == "ready"
    # Moving to the next question unlocks the keypad.
    response = handle_message(session, {"type": "exam_goto", "index": 1})
    assert response["exam"]["current"]["number"] == 2
    response = handle_message(session, {"type": "key", "key": "rel"})
    assert response["type"] == "state" and response["state"]["state"] == "exmem_addr"


def test_session_unknown_messages_and_bad_keys_raise_value_error():
    session = AppSession()
    for message in [
        {"type": "nope"}, {"type": "key", "key": "not-a-key"}, {"type": "key"},
        {"type": "panel", "action": "delete_everything"}, {"type": "set_memory_base", "base": "x"},
        {"type": "exam_goto", "index": 99}, {"type": "exam_submit"},
    ]:
        with pytest.raises(ValueError):
            handle_message(session, message)


def test_session_ping_and_exit_flow():
    session = AppSession()
    assert handle_message(session, {"type": "ping"}) == {"type": "pong"}
    handle_message(session, {"type": "exam_start"})
    response = handle_message(session, {"type": "exam_exit"})
    assert response["type"] == "exam_exit"
    assert response["exam"]["active"] is False
    assert "registers" in response["state"] and "memory" in response["state"]
    # Normal debug controls return after the exam.
    response = handle_message(session, {"type": "panel", "action": "set_clock", "hz": 1_000_000})
    assert response["state"]["clock_hz"] == 1_000_000


# ---------------------------------------------------------------------------
# End-to-end WebSocket tests through FastAPI TestClient
# ---------------------------------------------------------------------------
def test_http_health_examples_and_index():
    app = create_app()
    with TestClient(app) as client:
        health = client.get("/api/health")
        assert health.status_code == 200 and health.json()["status"] == "ok"
        examples = client.get("/api/examples").json()["examples"]
        assert len(examples) == 6 and all({"id", "name", "code"} <= set(e) for e in examples)
        index = client.get("/")
        assert index.status_code == 200
        html = index.text
        assert "8085 Trainer Kit Simulator" in html
        assert html.count('class="nav-btn') == 2
        assert "Trainer Kit" in html and "Exam Mode" in html
        for expected_static in ("css/main.css", "css/trainer.css", "css/exam.css", "js/app.js"):
            assert expected_static in html


def test_websocket_full_trainer_and_exam_flow():
    app = create_app()
    with TestClient(app) as client:
        with client.websocket_connect("/ws") as ws:
            init = ws.receive_json()
            assert init["type"] == "init"
            assert len(init["keypad"]["rows"]) == 4
            assert all(len(row) == 7 for row in init["keypad"]["rows"])
            assert init["state"]["display_text"] == "C 08"
            assert init["state"]["registers"]["SP"] == 0xFFFF
            assert init["exam"]["active"] is False

            # Trainer: REL = EXMEM, then keys arrive in order over the WebSocket.
            ws.send_json({"type": "key", "key": "rel"})
            response = ws.receive_json()
            assert response["type"] == "state"
            assert response["state"]["state"] == "exmem_addr"
            assert "".join(response["state"]["display"]) == "------"

            # Load assembly through the panel and run it from the front panel.
            source = "ORG 2000H\nLXI H, 2050H\nMOV A, M\nHLT\nORG 2050H\nDB 77H\n"
            ws.send_json({"type": "panel", "action": "load_asm", "source": source})
            response = ws.receive_json()
            assert response["type"] == "assembled" and response["ok"] is True
            assert response["state"]["registers"]["PC"] == 0x2000
            assert response["state"]["memory"]["rows"][0]["addr"] == 0x1FF0

            ws.send_json({"type": "panel", "action": "run"})
            response = ws.receive_json()
            assert response["state"]["state"] == "halted"
            assert response["state"]["registers"]["A"] == 0x77
            assert response["state"]["last_instruction"] == "HLT"

            ws.send_json({"type": "panel", "action": "set_clock", "hz": 6_144_000})
            assert ws.receive_json()["state"]["clock_hz"] == 6_144_000

            ws.send_json({"type": "set_memory_base", "base": 0x2048})
            response = ws.receive_json()
            assert response["state"]["memory"]["base"] == 0x2048

            ws.send_json({"type": "key", "key": "no-such-key"})
            assert ws.receive_json()["type"] == "error"

            # Start the exam: debug messages must be refused.
            ws.send_json({"type": "exam_start"})
            response = ws.receive_json()
            assert response["type"] == "exam" and response["exam"]["active"] is True
            assert "registers" not in response["state"] and "memory" not in response["state"]
            assert "expected" not in response["exam"]["current"]

            ws.send_json({"type": "panel", "action": "set_clock", "hz": 500_000})
            error = ws.receive_json()
            assert error["type"] == "error" and "disabled" in error["message"].lower()

            ws.send_json({"type": "panel", "action": "load_asm", "source": "HLT"})
            assert ws.receive_json()["type"] == "error"

            ws.send_json({"type": "set_memory_base", "base": 0x2000})
            assert ws.receive_json()["type"] == "error"

            # Keys still work in Exam Mode; submit untouched question -> 0 marks.
            ws.send_json({"type": "key", "key": "rel"})
            response = ws.receive_json()
            assert response["type"] == "state" and response["state"]["state"] == "exmem_addr"
            assert response["exam"]["current"]["status"] == "unanswered"

            ws.send_json({"type": "exam_submit"})
            response = ws.receive_json()
            assert response["type"] == "exam" and response["exam"]["current"]["status"] == "submitted"
            assert response["exam"]["current"]["result"]["score"] == 0
            assert response["exam"]["current"]["result"]["total"] == 4
            assert response["exam"]["keypad_locked"] is True

            # Keypad is locked until moving to the next question.
            ws.send_json({"type": "key", "key": "memc"})
            locked = ws.receive_json()
            assert locked["type"] == "exam" and "error" in locked

            ws.send_json({"type": "exam_goto", "index": 1})
            response = ws.receive_json()
            assert response["exam"]["current"]["number"] == 2
            ws.send_json({"type": "key", "key": "rel"})
            response = ws.receive_json()
            assert response["type"] == "state" and response["state"]["state"] == "exmem_addr"

            # Exit exam and confirm the trainer panels are available again.
            ws.send_json({"type": "exam_exit"})
            response = ws.receive_json()
            assert response["type"] == "exam_exit"
            assert response["exam"]["active"] is False
            assert response["summary"]["score"] == 0
            assert "registers" in response["state"]
            ws.send_json({"type": "panel", "action": "set_clock", "hz": 1_000_000})
            response = ws.receive_json()
            assert response["type"] == "state" and response["state"]["clock_hz"] == 1_000_000

            ws.send_json({"type": "ping"})
            assert ws.receive_json() == {"type": "pong"}


def test_websocket_handles_invalid_json_and_reconnects_with_shared_state():
    app = create_app()
    with TestClient(app) as client:
        with client.websocket_connect("/ws") as ws:
            ws.receive_json()
            ws.send_text("{not json")
            error = ws.receive_json()
            assert error["type"] == "error"
            ws.send_json({"type": "key", "key": "rel"})
            assert ws.receive_json()["state"]["state"] == "exmem_addr"
            last = None
            for digit in ("2", "0", "0"):
                ws.send_json({"type": "key", "key": digit})
                last = ws.receive_json()
            assert last["state"]["display_text"] == "200- --"
        # State is shared: a new connection resumes the same session.
        with client.websocket_connect("/ws") as ws2:
            init = ws2.receive_json()
            assert init["type"] == "init"
            assert init["state"]["state"] == "exmem_addr"
            assert init["state"]["display_text"] == "200- --"
