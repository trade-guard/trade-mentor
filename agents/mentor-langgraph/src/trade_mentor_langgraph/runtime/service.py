from __future__ import annotations

import argparse
from json import JSONDecodeError
from typing import Any

import uvicorn
from pydantic import BaseModel, Field, ValidationError
from starlette.applications import Starlette
from starlette.requests import Request
from starlette.responses import JSONResponse, Response, StreamingResponse
from starlette.routing import Route

from ..tools.http import HttpMentorBackend
from ..tools.protocols import MentorBackend
from ..config import MentorLangGraphSettings
from ..supervisor.planner import MentorPlanner, build_default_planner
from .errors import error_response
from .graph import build_trade_mentor_graph
from .streaming import stream_graph_sse


class InvokeRequest(BaseModel):
    user_id: str
    message: str
    mode: str | None = None
    session_id: str | None = None
    context: dict[str, Any] = Field(default_factory=dict)


def request_to_state(
    payload: InvokeRequest,
    settings: MentorLangGraphSettings,
) -> dict[str, Any]:
    return {
        "user_id": payload.user_id,
        "message": payload.message,
        "mode": payload.mode or settings.default_mode,
        "session_id": payload.session_id,
        "context": payload.context,
    }


async def parse_invoke_request(request: Request) -> InvokeRequest | Response:
    try:
        raw_payload = await request.json()
    except JSONDecodeError as error:
        return error_response(
            400,
            "invalid_json",
            "Request body must be valid JSON.",
            error=error,
            stage="request_parse",
        )
    except Exception as error:  # pragma: no cover - framework dependent
        return error_response(
            400,
            "invalid_json",
            "Request body must be valid JSON.",
            error=error,
            stage="request_parse",
        )

    try:
        return InvokeRequest.model_validate(raw_payload)
    except ValidationError as error:
        return error_response(
            422,
            "invalid_request",
            "Request body failed validation.",
            detail=error.errors(),
            error=error,
            stage="request_validate",
        )


def build_langgraph_service(
    settings: MentorLangGraphSettings | None = None,
    *,
    backend: MentorBackend | None = None,
    planner: MentorPlanner | None = None,
) -> Starlette:
    settings = settings or MentorLangGraphSettings()
    backend = backend or HttpMentorBackend(
        base_url=settings.mentor_api_base_url,
        timeout_seconds=settings.mentor_request_timeout_seconds,
    )
    planner = planner or build_default_planner(settings)
    graph = build_trade_mentor_graph(backend, planner)

    async def health(_: Request) -> Response:
        return JSONResponse(
            {
                "status": "ok",
                "service": "trade-mentor-langgraph",
                "llm_planner_enabled": planner.llm_enabled,
            }
        )

    async def invoke(request: Request) -> Response:
        payload = await parse_invoke_request(request)
        if isinstance(payload, Response):
            return payload
        try:
            result = await graph.ainvoke(request_to_state(payload, settings))
        except Exception as error:
            return error_response(
                500,
                "invoke_failed",
                "LangGraph invoke failed.",
                error=error,
                stage="invoke",
            )
        return JSONResponse({"result": result})

    async def stream(request: Request) -> Response:
        payload = await parse_invoke_request(request)
        if isinstance(payload, Response):
            return payload
        input_state = request_to_state(payload, settings)
        return StreamingResponse(
            stream_graph_sse(graph, input_state),
            media_type="text/event-stream",
            headers={
                "Cache-Control": "no-cache",
                "Connection": "keep-alive",
            },
        )

    return Starlette(
        routes=[
            Route("/health", health, methods=["GET"]),
            Route("/invoke", invoke, methods=["POST"]),
            Route("/stream", stream, methods=["POST"]),
        ]
    )


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Serve the Trade Mentor LangGraph runtime")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8090)
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    app = build_langgraph_service()
    uvicorn.run(app, host=args.host, port=args.port)
