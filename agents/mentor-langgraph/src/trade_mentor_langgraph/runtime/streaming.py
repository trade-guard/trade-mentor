from __future__ import annotations

import json
from collections.abc import AsyncIterator, Mapping
from typing import Any

from .errors import build_error_payload


def sse_event(event: str, data: dict[str, Any]) -> str:
    payload = json.dumps(data, ensure_ascii=False, default=str)
    return f"event: {event}\ndata: {payload}\n\n"


def _coerce_state(value: Any) -> dict[str, Any]:
    if isinstance(value, dict):
        return dict(value)
    if isinstance(value, Mapping):
        return dict(value)
    raise TypeError("graph yielded a non-mapping state")


async def stream_graph_values(graph, input_state: dict[str, Any]) -> AsyncIterator[dict[str, Any]]:
    last_state: dict[str, Any] | None = None
    step = 0

    yield {"event": "start", "data": {"input": input_state}}
    async for value in graph.astream(input_state, stream_mode="values"):
        step += 1
        last_state = _coerce_state(value)
        yield {"event": "state", "data": {"step": step, "state": last_state}}

    yield {"event": "done", "data": {"result": last_state or input_state}}


async def stream_graph_sse(graph, input_state: dict[str, Any]) -> AsyncIterator[str]:
    try:
        async for event in stream_graph_values(graph, input_state):
            yield sse_event(event["event"], event["data"])
    except Exception as error:
        yield sse_event(
            "error",
            build_error_payload(
                "graph_stream_failed",
                "LangGraph stream failed.",
                error=error,
                detail={"input": input_state},
                stage="graph_stream",
            ),
        )
