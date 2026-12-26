"""FastAPI application for the 8085 Trainer Kit Simulator.

Run locally from the project root:
    python -m uvicorn backend.main:app --host 127.0.0.1 --port 8000
"""

import json
import logging
from pathlib import Path

# Allow direct execution ("py backend/main.py") as well as "py -m uvicorn backend.main:app".
if __package__ in (None, ""):
    import sys

    sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
    __package__ = "backend"

from fastapi import FastAPI, WebSocket, WebSocketDisconnect  # noqa: E402
from fastapi.responses import JSONResponse  # noqa: E402
from fastapi.staticfiles import StaticFiles  # noqa: E402

from .exam.exam_manager import ExamError  # noqa: E402
from .session import AppSession, handle_message
from .trainer.examples import EXAMPLES

logger = logging.getLogger("trainer8085")

BASE_DIR = Path(__file__).resolve().parent.parent
FRONTEND_DIR = BASE_DIR / "frontend"


def create_app() -> FastAPI:
    app = FastAPI(title="8085 Trainer Kit Simulator", version="1.0.0")
    session = AppSession()
    app.state.session = session

    @app.get("/api/health")
    async def health():
        return {"status": "ok", "name": "8085 Trainer Kit Simulator", "version": "1.0.0"}

    @app.get("/api/examples")
    async def examples():
        return {"examples": EXAMPLES}

    @app.websocket("/ws")
    async def websocket_endpoint(websocket: WebSocket):
        await websocket.accept()
        try:
            async with session.lock:
                await websocket.send_json(session.init_payload())
            while True:
                raw = await websocket.receive_text()
                try:
                    message = json.loads(raw)
                except (json.JSONDecodeError, TypeError):
                    await websocket.send_json({"type": "error", "message": "Invalid JSON message."})
                    continue
                try:
                    async with session.lock:
                        response = handle_message(session, message)
                    await websocket.send_json(response)
                except (ValueError, PermissionError, ExamError) as exc:
                    await websocket.send_json({"type": "error", "message": str(exc)})
                except Exception:  # pragma: no cover - defensive server boundary
                    logger.exception("Unhandled WebSocket message error")
                    await websocket.send_json({"type": "error", "message": "Internal simulator error."})
        except WebSocketDisconnect:
            return

    # Static frontend is mounted last so /api and /ws keep priority.
    if FRONTEND_DIR.is_dir():
        app.mount("/", StaticFiles(directory=str(FRONTEND_DIR), html=True), name="frontend")

    return app


app = create_app()


if __name__ == "__main__":
    import os

    import uvicorn

    port = int(os.environ.get("PORT", "8000"))
    uvicorn.run(app, host="127.0.0.1", port=port, reload=False)
