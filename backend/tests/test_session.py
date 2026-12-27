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
        root_health = client.get("/health")
        assert root_health.status_code == 200 and root_health.json()["status"] == "ok"
        assert root_health.json()["name"] == "8085 Trainer Kit Simulator"
        assert client.get("/health").headers["content-type"].startswith("application/json")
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


def test_websocket_handles_invalid_json_and_reconnect_starts_fresh_session():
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
        # A new connection gets its own fresh session; it does not see the old one.
        with client.websocket_connect("/ws") as ws2:
            init = ws2.receive_json()
            assert init["type"] == "init"
            assert init["state"]["state"] == "ready"
            assert init["state"]["display_text"] == "C 08"
            assert init["state"]["registers"]["SP"] == 0xFFFF
            assert init["exam"]["active"] is False


def test_websocket_sessions_are_isolated_between_visitors():
    app = create_app()
    with TestClient(app) as client:
        with client.websocket_connect("/ws") as first:
            init_a = first.receive_json()
            assert init_a["state"]["state"] == "ready"
            with client.websocket_connect("/ws") as second:
                init_b = second.receive_json()
                assert init_b["state"]["state"] == "ready"
                assert init_b["state"]["display_text"] == "C 08"

                # Visitor A loads a program and runs it; visitor B must not change.
                source = "ORG 2000H\nLXI H, 2050H\nMOV A, M\nHLT\nORG 2050H\nDB 77H\n"
                first.send_json({"type": "panel", "action": "load_asm", "source": source})
                assert first.receive_json()["ok"] is True
                first.send_json({"type": "panel", "action": "run"})
                run_a = first.receive_json()
                assert run_a["state"]["registers"]["A"] == 0x77

                # Visitor B still has a clean CPU, memory and display.
                second.send_json({"type": "key", "key": "rel"})
                b_state = second.receive_json()["state"]
                assert b_state["state"] == "exmem_addr"
                assert b_state["registers"]["A"] == 0x00
                assert b_state["registers"]["PC"] == 0x0000
                assert b_state["registers"]["SP"] == 0xFFFF
                assert b_state["memory"]["rows"][0]["addr"] == 0
                assert b_state["memory"]["rows"][0]["bytes"] == [0] * 8
                assert b_state["display_text"] == "---- --"

                # Visitor B writes 99H to the same address. A's memory keeps 77H.
                second.send_json({"type": "panel", "action": "load_asm", "source": "ORG 2050H\nDB 99H\n"})
                assert second.receive_json()["ok"] is True

                def byte_at(state, addr):
                    row = next(r for r in state["memory"]["rows"] if r["addr"] <= addr < r["addr"] + len(r["bytes"]))
                    return row["bytes"][addr - row["addr"]]

                first.send_json({"type": "panel", "action": "reset"})
                a_reset = first.receive_json()["state"]
                assert a_reset["state"] == "ready"
                second.send_json({"type": "panel", "action": "reset"})
                b_reset = second.receive_json()["state"]
                assert byte_at(a_reset, 0x2050) == 0x77
                assert byte_at(b_reset, 0x2050) == 0x99
                # A's program bytes at 2000H exist; B never loaded them.
                assert a_reset["memory"]["base"] == 0x1FF0
                assert byte_at(a_reset, 0x2000) == 0x21
                assert b_reset["memory"]["base"] == 0x2040

                # Visitor A's exam session is separate from visitor B's.
                first.send_json({"type": "exam_start"})
                assert first.receive_json()["exam"]["active"] is True
                second.send_json({"type": "ping"})
                assert second.receive_json() == {"type": "pong"}
                second.send_json({"type": "panel", "action": "initialize"})
                b_reset = second.receive_json()
                assert b_reset["type"] == "state" and "registers" in b_reset["state"]
                first.send_json({"type": "exam_exit"})
                assert first.receive_json()["type"] == "exam_exit"

