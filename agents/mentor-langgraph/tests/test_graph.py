from __future__ import annotations

from collections.abc import Mapping
from typing import Any

import httpx
import pytest

from trade_mentor_langgraph import build_langgraph_service as build_langgraph_service_root
from trade_mentor_langgraph import build_trade_mentor_graph as build_trade_mentor_graph_root
from trade_mentor_langgraph.agents import all_agent_policies
from trade_mentor_langgraph.agents.execution_clerk import record_buy_node
from trade_mentor_langgraph.memory import build_supervisor_scratchpad
from trade_mentor_langgraph.runtime import (
    build_langgraph_service as build_langgraph_service_runtime,
    build_trade_mentor_graph as build_trade_mentor_graph_runtime,
)
from trade_mentor_langgraph.runtime.app import graph as exported_graph
from trade_mentor_langgraph.runtime.graph import build_trade_mentor_graph
from trade_mentor_langgraph.runtime.service import build_langgraph_service
from trade_mentor_langgraph.runtime.streaming import stream_graph_sse, stream_graph_values
from trade_mentor_langgraph.supervisor.planner import DeterministicPlanner
from trade_mentor_langgraph.supervisor.prompts import (
    specialist_system_prompt,
    supervisor_system_prompt,
)
from trade_mentor_langgraph.skills import skills_for_role
from trade_mentor_langgraph.tools.http import HttpMentorBackend
from trade_mentor_langgraph.tools.protocols import MentorBackend


class StubBackend:
    def __init__(self) -> None:
        self.calls: list[tuple[str, str, dict[str, Any]]] = []

    async def create_holding_draft(self, request: Mapping[str, Any]) -> dict[str, Any]:
        payload = dict(request)
        self.calls.append(("POST", "/api/trade/holdings/drafts", payload))
        return {"holding_draft": payload}

    async def record_buy(self, request: Mapping[str, Any]) -> dict[str, Any]:
        payload = dict(request)
        self.calls.append(("POST", "/api/flows/record-buy", payload))
        return {"holding": payload}

    async def create_watch_ma20(self, request: Mapping[str, Any]) -> dict[str, Any]:
        payload = dict(request)
        self.calls.append(("POST", "/api/flows/watch/ma20", payload))
        return {"watch_target": payload}

    async def list_watch_targets(self, user_id: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/watch/targets/{user_id}", {"user_id": user_id}))
        return {"watch_targets": [{"symbol": "NVDA"}]}

    async def get_watch_overview(self, user_id: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/watch/overview/{user_id}", {"user_id": user_id}))
        return {"overview": [{"symbol": "NVDA", "subscription_active": True}]}

    async def auto_evaluate_watch_triggers(
        self,
        request: Mapping[str, Any],
    ) -> dict[str, Any]:
        payload = dict(request)
        self.calls.append(("POST", "/api/watch/triggers/auto-evaluate", payload))
        return {
            "derived_input": {"price_touches_ma20": True},
            "hits": [{"symbol": payload.get("symbol", "NVDA"), "reason": "price_touches_ma20"}],
        }

    async def create_playbook(self, request: Mapping[str, Any]) -> dict[str, Any]:
        payload = dict(request)
        self.calls.append(("POST", "/api/flows/playbooks", payload))
        return {
            "skill_definition": {
                "skill_id": "skill-1",
                "name": payload["name"],
            }
        }

    async def list_skills(self, user_id: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/skills/{user_id}", {"user_id": user_id}))
        return {"skills": [{"skill_id": "skill-latest", "name": "Latest Skill"}]}

    async def get_skill_run_history(self, skill_id: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/skills/{skill_id}/history", {}))
        return {"history": [{"run_id": "run-1"}]}

    async def evaluate_skill_definition(self, skill_id: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/skills/{skill_id}/evaluate", {}))
        return {"evaluation": {"score": "0.91", "status": "pass"}}

    async def run_skill_definition(
        self,
        skill_id: str,
        request: Mapping[str, Any],
    ) -> dict[str, Any]:
        payload = dict(request)
        self.calls.append(("POST", f"/api/skills/{skill_id}/run", payload))
        return {"run": {"skill_id": skill_id, "input": payload, "status": "ok"}}

    async def scan_skill(
        self,
        skill_id: str,
        request: Mapping[str, Any],
    ) -> dict[str, Any]:
        payload = dict(request)
        self.calls.append(("POST", f"/api/skills/{skill_id}/scan", payload))
        return {
            "skill_definition": {"skill_id": skill_id},
            "matches": [{"symbol": "NVDA"}, {"symbol": "TSLA"}],
        }

    async def evaluate_action(self, request: Mapping[str, Any]) -> dict[str, Any]:
        payload = dict(request)
        self.calls.append(("POST", "/api/coach/evaluate", payload))
        return {
            "evaluation": {
                "intervention": {
                    "message": "这个动作和你过去高亏损追涨案例很像，建议降仓或转影子单。"
                }
            }
        }

    async def get_discipline_profile(self, user_id: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/coach/profile/{user_id}", {"user_id": user_id}))
        return {"profile": {"user_id": user_id, "top_issue": "chasing breakouts"}}

    async def find_similarity_cases(self, request: Mapping[str, Any]) -> dict[str, Any]:
        payload = dict(request)
        self.calls.append(("POST", "/api/coach/similarity", payload))
        return {"cases": [{"symbol": payload.get("symbol", "NVDA"), "score": "0.82"}]}

    async def daily_brief(self, user_id: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/inbox/brief/{user_id}", {"user_id": user_id}))
        return {"inbox": {"cards": [{"kind": "brief"}]}}

    async def get_user_dna(self, user_id: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/memory/dna/{user_id}", {"user_id": user_id}))
        return {"user_dna": {"user_id": user_id, "strengths": [{"name": "trend_following"}]}}

    async def get_memory_context(self, user_id: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/memory/context/{user_id}", {"user_id": user_id}))
        return {"context_summary": {"user_id": user_id, "summary": "最近偏爱强势股回踩。"}}

    async def get_quote(self, symbol: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/market/quotes/{symbol}", {"symbol": symbol}))
        return {"quote": {"symbol": symbol, "price": "620.50"}}

    async def get_trade_context(self, user_id: str, symbol: str) -> dict[str, Any]:
        self.calls.append(
            ("GET", f"/api/trade/context/{user_id}/{symbol}", {"user_id": user_id, "symbol": symbol})
        )
        return {"trade_context": {"user_id": user_id, "symbol": symbol, "override_risk_streak": 2}}

    async def list_trade_plans(self, user_id: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/trade/users/{user_id}/plans", {"user_id": user_id}))
        return {"plans": [{"symbol": "NVDA", "status": "ACTIVE"}]}

    async def list_plan_deviations(self, user_id: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/trade/deviations/{user_id}", {"user_id": user_id}))
        return {"deviations": [{"symbol": "NVDA", "kind": "OVERRIDE_RISK"}]}

    async def list_shadow_outcomes(self, user_id: str) -> dict[str, Any]:
        self.calls.append(("GET", f"/api/trade/shadow-outcomes/{user_id}", {"user_id": user_id}))
        return {"shadow_outcomes": [{"symbol": "NVDA", "shadow_pnl_pct": "3"}]}

    async def agent_message(self, request: Mapping[str, Any]) -> dict[str, Any]:
        payload = dict(request)
        self.calls.append(("POST", "/api/agent/messages", payload))
        return {"result": {"reply": "已走 fallback agent runtime。"}}


class ExplodingPlanner(DeterministicPlanner):
    async def route(self, state: dict[str, Any]):  # type: ignore[override]
        raise RuntimeError("planner exploded")


@pytest.mark.asyncio
async def test_plan_then_act_creates_playbook_via_skill_planner() -> None:
    backend = StubBackend()
    graph = build_trade_mentor_graph(backend, DeterministicPlanner())

    result = await graph.ainvoke(
        {
            "user_id": "u1",
            "message": "新建一个交易剧本：MACD 金叉提醒我",
            "mode": "plan_then_act",
            "context": {"name": "Momentum MACD"},
        }
    )

    assert result["intent"] == "create_playbook"
    assert result["active_role"] == "skill_planner"
    assert len(result["plan"]) == 3
    assert result["reply"] == "已发布交易剧本。"
    assert backend.calls[0][1] == "/api/flows/playbooks"
    assert any(item[1] == "/api/skills/skill-1/evaluate" for item in backend.calls)


@pytest.mark.asyncio
async def test_scan_playbook_resolves_latest_skill_when_context_missing_skill_id() -> None:
    backend = StubBackend()
    graph = build_trade_mentor_graph(backend, DeterministicPlanner())

    result = await graph.ainvoke(
        {
            "user_id": "u2",
            "message": "扫描一下符合我这个剧本的票",
            "mode": "direct_tools",
            "context": {},
        }
    )

    assert result["intent"] == "scan_playbook"
    assert result["active_role"] == "market_researcher"
    assert result["reply"] == "已完成候选标的扫描。"
    assert backend.calls[0][1] == "/api/skills/u2"
    assert any(item[1] == "/api/skills/skill-latest/history" for item in backend.calls)
    assert any(item[1] == "/api/memory/dna/u2" for item in backend.calls)
    assert any(item[1] == "/api/watch/overview/u2" for item in backend.calls)
    assert any(item[1] == "/api/trade/users/u2/plans" for item in backend.calls)
    assert any(item[1] == "/api/trade/deviations/u2" for item in backend.calls)
    assert any(item[1] == "/api/trade/shadow-outcomes/u2" for item in backend.calls)
    assert any(item[1] == "/api/skills/skill-latest/scan" for item in backend.calls)
    assert result["context_bundle"]["user_dna"]["user_id"] == "u2"
    assert result["context_bundle"]["watch_overview"][0]["symbol"] == "NVDA"
    assert result["context_bundle"]["trade_plans"][0]["status"] == "ACTIVE"


@pytest.mark.asyncio
async def test_create_watch_hydrates_overview_and_auto_evaluation() -> None:
    backend = StubBackend()
    graph = build_trade_mentor_graph(backend, DeterministicPlanner())

    result = await graph.ainvoke(
        {
            "user_id": "u2b",
            "message": "NVDA 到 MA20 提醒我",
            "mode": "direct_tools",
            "context": {},
        }
    )

    assert result["intent"] == "create_watch_ma20"
    assert result["context_bundle"]["watch_overview"][0]["symbol"] == "NVDA"
    assert result["context_bundle"]["watch_auto_evaluation"]["hits"][0]["reason"] == "price_touches_ma20"
    assert any(item[1] == "/api/watch/overview/u2b" for item in backend.calls)
    assert any(item[1] == "/api/watch/triggers/auto-evaluate" for item in backend.calls)


@pytest.mark.asyncio
async def test_unknown_intent_falls_back_to_rust_agent_runtime() -> None:
    backend = StubBackend()
    graph = build_trade_mentor_graph(backend, DeterministicPlanner())

    result = await graph.ainvoke(
        {
            "user_id": "u3",
            "message": "帮我总结一下今天我应该关注什么但顺便看看有没有别的隐患",
            "mode": "react",
            "context": {},
        }
    )

    assert result["intent"] == "unknown"
    assert result["reply"] == "已走 fallback agent runtime。"
    assert backend.calls[-1][1] == "/api/agent/messages"


@pytest.mark.asyncio
async def test_record_buy_routes_to_execution_clerk_specialist() -> None:
    backend = StubBackend()
    graph = build_trade_mentor_graph(backend, DeterministicPlanner())

    result = await graph.ainvoke(
        {
            "user_id": "u4",
            "message": "我买了 NVDA 记录下来",
            "mode": "plan_then_act",
            "context": {"quantity": "10", "entry_price": "600"},
        }
    )

    assert result["intent"] == "record_buy"
    assert result["active_role"] == "execution_clerk"
    assert result["tool_traces"][0]["tool"] == "POST /api/flows/record-buy"


@pytest.mark.asyncio
async def test_streaming_emits_state_updates() -> None:
    backend = StubBackend()
    graph = build_trade_mentor_graph(backend, DeterministicPlanner())

    events = []
    async for event in stream_graph_values(
        graph,
        {
            "user_id": "u5",
            "message": "新建一个交易剧本：MACD 金叉提醒我",
            "mode": "plan_then_act",
            "context": {"name": "Stream Playbook"},
        },
    ):
        events.append(event)

    assert events[0]["event"] == "start"
    assert any(item["event"] == "state" for item in events)
    assert events[-1]["event"] == "done"
    assert events[-1]["data"]["result"]["intent"] == "create_playbook"


@pytest.mark.asyncio
async def test_service_stream_endpoint_returns_sse() -> None:
    app = build_langgraph_service(
        backend=StubBackend(),
        planner=DeterministicPlanner(),
    )
    transport = httpx.ASGITransport(app=app)

    async with httpx.AsyncClient(transport=transport, base_url="http://test") as client:
        async with client.stream(
            "POST",
            "/stream",
            json={
                "user_id": "u6",
                "message": "我买了 NVDA 记录下来",
                "context": {"quantity": "10", "entry_price": "600"},
            },
        ) as response:
            body = ""
            async for chunk in response.aiter_text():
                body += chunk

    assert response.status_code == 200
    assert "event: start" in body
    assert "event: done" in body


@pytest.mark.asyncio
async def test_stream_graph_sse_emits_structured_error_event() -> None:
    class BadGraph:
        async def astream(self, input_state: dict[str, Any], stream_mode: str = "values"):
            yield 123

    chunks = []
    async for chunk in stream_graph_sse(BadGraph(), {"user_id": "u6e", "message": "noop"}):
        chunks.append(chunk)

    body = "".join(chunks)
    assert "event: start" in body
    assert "event: error" in body
    assert '"code": "graph_stream_failed"' in body
    assert '"type": "TypeError"' in body
    assert "non-mapping state" in body


@pytest.mark.asyncio
async def test_service_health_and_invoke_endpoints() -> None:
    app = build_langgraph_service(
        backend=StubBackend(),
        planner=DeterministicPlanner(),
    )
    transport = httpx.ASGITransport(app=app)

    async with httpx.AsyncClient(transport=transport, base_url="http://test") as client:
        health = await client.get("/health")
        invoke = await client.post(
            "/invoke",
            json={
                "user_id": "u7",
                "message": "我买了 NVDA 记录下来",
                "context": {"quantity": "10", "entry_price": "600"},
            },
        )

    assert health.status_code == 200
    assert health.json()["status"] == "ok"
    assert invoke.status_code == 200
    assert invoke.json()["result"]["intent"] == "record_buy"


@pytest.mark.asyncio
async def test_service_invoke_returns_structured_error_payload() -> None:
    app = build_langgraph_service(
        backend=StubBackend(),
        planner=ExplodingPlanner(),
    )
    transport = httpx.ASGITransport(app=app)

    async with httpx.AsyncClient(transport=transport, base_url="http://test") as client:
        response = await client.post(
            "/invoke",
            json={
                "user_id": "u7b",
                "message": "我买了 NVDA 记录下来",
                "context": {"quantity": "10", "entry_price": "600"},
            },
        )

    assert response.status_code == 500
    assert response.json()["error"]["code"] == "invoke_failed"
    assert response.json()["error"]["type"] == "RuntimeError"
    assert response.json()["error"]["stage"] == "invoke"


@pytest.mark.asyncio
async def test_service_rejects_invalid_request_payload() -> None:
    app = build_langgraph_service(
        backend=StubBackend(),
        planner=DeterministicPlanner(),
    )
    transport = httpx.ASGITransport(app=app)

    async with httpx.AsyncClient(transport=transport, base_url="http://test") as client:
        response = await client.post(
            "/invoke",
            json={
                "message": "我买了 NVDA 记录下来",
            },
        )

    assert response.status_code == 422
    assert response.json()["error"]["code"] == "invalid_request"
    assert response.json()["error"]["stage"] == "request_validate"


@pytest.mark.asyncio
async def test_service_stream_emits_structured_error_event() -> None:
    app = build_langgraph_service(
        backend=StubBackend(),
        planner=ExplodingPlanner(),
    )
    transport = httpx.ASGITransport(app=app)

    async with httpx.AsyncClient(transport=transport, base_url="http://test") as client:
        async with client.stream(
            "POST",
            "/stream",
            json={
                "user_id": "u7c",
                "message": "我买了 NVDA 记录下来",
                "context": {"quantity": "10", "entry_price": "600"},
            },
        ) as response:
            body = ""
            async for chunk in response.aiter_text():
                body += chunk

    assert response.status_code == 200
    assert "event: error" in body
    assert '"code": "graph_stream_failed"' in body
    assert '"type": "RuntimeError"' in body


@pytest.mark.asyncio
async def test_evaluate_action_hydrates_coaching_context() -> None:
    backend = StubBackend()
    graph = build_trade_mentor_graph(backend, DeterministicPlanner())

    result = await graph.ainvoke(
        {
            "user_id": "u9",
            "message": "我准备追 NVDA，不设止损，这个值不值得",
            "mode": "plan_then_act",
            "context": {"entry_price": "620", "setup_tag": "breakout", "override_count": 2},
        }
    )

    assert result["intent"] == "evaluate_action"
    assert result["context_bundle"]["coach_profile"]["top_issue"] == "chasing breakouts"
    assert result["context_bundle"]["market_quote"]["symbol"] == "NVDA"
    assert result["context_bundle"]["trade_context"]["symbol"] == "NVDA"
    assert result["context_bundle"]["trade_plans"][0]["status"] == "ACTIVE"
    assert result["context_bundle"]["trade_deviations"][0]["kind"] == "OVERRIDE_RISK"
    assert result["context_bundle"]["shadow_outcomes"][0]["symbol"] == "NVDA"
    assert result["context_bundle"]["watch_overview"][0]["symbol"] == "NVDA"
    assert result["context_bundle"]["memory_context"]["summary"] == "最近偏爱强势股回踩。"
    assert any(item[1] == "/api/coach/profile/u9" for item in backend.calls)
    assert any(item[1] == "/api/coach/similarity" for item in backend.calls)
    assert any(item[1] == "/api/market/quotes/NVDA" for item in backend.calls)
    assert any(item[1] == "/api/trade/context/u9/NVDA" for item in backend.calls)
    assert any(item[1] == "/api/trade/users/u9/plans" for item in backend.calls)
    assert any(item[1] == "/api/trade/deviations/u9" for item in backend.calls)
    assert any(item[1] == "/api/trade/shadow-outcomes/u9" for item in backend.calls)
    assert any(item[1] == "/api/watch/overview/u9" for item in backend.calls)


@pytest.mark.asyncio
async def test_daily_brief_hydrates_watch_and_trade_context() -> None:
    backend = StubBackend()
    graph = build_trade_mentor_graph(backend, DeterministicPlanner())

    result = await graph.ainvoke(
        {
            "user_id": "u9b",
            "message": "今天该看什么",
            "mode": "plan_then_act",
            "context": {},
        }
    )

    assert result["intent"] == "daily_brief"
    assert result["context_bundle"]["watch_overview"][0]["symbol"] == "NVDA"
    assert result["context_bundle"]["trade_plans"][0]["status"] == "ACTIVE"
    assert result["context_bundle"]["trade_deviations"][0]["kind"] == "OVERRIDE_RISK"
    assert result["context_bundle"]["shadow_outcomes"][0]["symbol"] == "NVDA"
    assert any(item[1] == "/api/watch/overview/u9b" for item in backend.calls)
    assert any(item[1] == "/api/trade/users/u9b/plans" for item in backend.calls)
    assert any(item[1] == "/api/trade/deviations/u9b" for item in backend.calls)
    assert any(item[1] == "/api/trade/shadow-outcomes/u9b" for item in backend.calls)


@pytest.mark.asyncio
async def test_create_playbook_can_preview_run_after_publish() -> None:
    backend = StubBackend()
    graph = build_trade_mentor_graph(backend, DeterministicPlanner())

    result = await graph.ainvoke(
        {
            "user_id": "u10",
            "message": "新建一个交易剧本：MACD 金叉提醒我",
            "mode": "plan_then_act",
            "context": {
                "name": "Preview MACD",
                "run_input": {"symbols": ["NVDA", "TSLA"], "timeframe": "1d"},
            },
        }
    )

    assert result["context_bundle"]["skill_evaluation"]["status"] == "pass"
    assert result["context_bundle"]["skill_run_preview"]["status"] == "ok"
    assert any(item[1] == "/api/skills/skill-1/run" for item in backend.calls)


@pytest.mark.asyncio
async def test_multi_intent_request_runs_tasks_in_sequence() -> None:
    backend = StubBackend()
    graph = build_trade_mentor_graph(backend, DeterministicPlanner())

    result = await graph.ainvoke(
        {
            "user_id": "u11",
            "message": "新建一个交易剧本：MACD 金叉提醒我，然后扫描符合我这个剧本的票",
            "mode": "plan_then_act",
            "context": {},
        }
    )

    assert result["completed_intents"] == ["create_playbook", "scan_playbook"]
    assert len(result["reply_parts"]) == 2
    assert "已完成多步请求" in result["reply"]
    assert any(item[1] == "/api/flows/playbooks" for item in backend.calls)
    assert any(item[1] == "/api/skills/skill-1/scan" for item in backend.calls)


def test_prompt_templates_include_coach_constraints() -> None:
    supervisor = supervisor_system_prompt()
    specialist = specialist_system_prompt("risk_officer")

    assert "strong-coaching trading discipline system" in supervisor
    assert "Rust modules own the source of truth" in supervisor
    assert "discipline evaluation" in specialist or "discipline" in specialist


def test_root_exports_and_registry_metadata() -> None:
    assert build_trade_mentor_graph_root is build_trade_mentor_graph
    assert build_langgraph_service_root is build_langgraph_service
    assert callable(record_buy_node)
    assert HttpMentorBackend.__name__ == "HttpMentorBackend"
    assert MentorBackend is not None

    roles = {policy.role for policy in all_agent_policies()}
    assert roles == {
        "main_coach",
        "market_researcher",
        "watch_scout",
        "skill_planner",
        "risk_officer",
        "execution_clerk",
    }
    assert skills_for_role("risk_officer")[0].skill_key == "discipline_eval"


def test_supervisor_scratchpad_includes_context_and_skill_hints() -> None:
    scratchpad = build_supervisor_scratchpad(
        {
            "user_id": "u8",
            "message": "我准备追这个，不设止损",
            "mode": "plan_then_act",
            "intent": "evaluate_action",
            "context": {"symbol": "NVDA", "override_count": 2},
        }
    )

    assert "primary_skill=discipline_eval" in scratchpad
    assert "focus_symbol=NVDA" in scratchpad
    assert "override_count=2" in scratchpad


def test_runtime_exports_and_app_graph_are_available() -> None:
    assert build_trade_mentor_graph_runtime is build_trade_mentor_graph_root
    assert build_langgraph_service_runtime is build_langgraph_service_root
    assert type(exported_graph).__name__ == "CompiledStateGraph"
