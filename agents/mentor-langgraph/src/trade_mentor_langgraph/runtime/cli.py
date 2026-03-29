from __future__ import annotations

import argparse
import asyncio
import json
from typing import Any

from ..tools.http import HttpMentorBackend
from ..config import MentorLangGraphSettings
from ..supervisor.planner import build_default_planner
from .graph import build_trade_mentor_graph
from .streaming import stream_graph_values


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Run the Trade Mentor LangGraph runtime")
    parser.add_argument("message", help="User message to route through LangGraph")
    parser.add_argument("--user-id", required=True, help="TradeGuard / Trade Mentor user id")
    parser.add_argument(
        "--mode",
        choices=["plan_then_act", "direct_tools", "react"],
        default=None,
        help="Agent execution mode",
    )
    parser.add_argument(
        "--context",
        default="{}",
        help="JSON object passed to graph context",
    )
    parser.add_argument(
        "--base-url",
        default=None,
        help="Override Rust API base url",
    )
    parser.add_argument(
        "--stream",
        action="store_true",
        help="Print graph updates as JSONL while running",
    )
    return parser.parse_args()


async def run_cli() -> int:
    args = parse_args()
    settings = MentorLangGraphSettings()
    context: dict[str, Any] = json.loads(args.context)
    backend = HttpMentorBackend(
        base_url=args.base_url or settings.mentor_api_base_url,
        timeout_seconds=settings.mentor_request_timeout_seconds,
    )
    graph = build_trade_mentor_graph(backend, build_default_planner(settings))
    input_state = {
        "user_id": args.user_id,
        "message": args.message,
        "mode": args.mode or settings.default_mode,
        "context": context,
    }

    if args.stream:
        async for event in stream_graph_values(graph, input_state):
            print(json.dumps(event, ensure_ascii=False))
        return 0

    result = await graph.ainvoke(input_state)
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0


def main() -> None:
    raise SystemExit(asyncio.run(run_cli()))
