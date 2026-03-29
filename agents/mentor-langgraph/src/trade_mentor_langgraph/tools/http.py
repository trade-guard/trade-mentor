from __future__ import annotations

from collections.abc import Mapping
from typing import Any

import httpx

from .protocols import JSONDict


class HttpMentorBackend:
    def __init__(self, base_url: str, timeout_seconds: float = 15.0) -> None:
        self._base_url = base_url.rstrip("/")
        self._timeout_seconds = timeout_seconds

    async def _request(
        self,
        method: str,
        path: str,
        payload: Mapping[str, Any] | None = None,
    ) -> JSONDict:
        async with httpx.AsyncClient(
            base_url=self._base_url,
            timeout=self._timeout_seconds,
        ) as client:
            response = await client.request(method, path, json=payload)
            response.raise_for_status()
            return response.json()

    async def create_holding_draft(self, request: Mapping[str, Any]) -> JSONDict:
        return await self._request("POST", "/api/trade/holdings/drafts", request)

    async def record_buy(self, request: Mapping[str, Any]) -> JSONDict:
        return await self._request("POST", "/api/flows/record-buy", request)

    async def create_watch_ma20(self, request: Mapping[str, Any]) -> JSONDict:
        return await self._request("POST", "/api/flows/watch/ma20", request)

    async def list_watch_targets(self, user_id: str) -> JSONDict:
        return await self._request("GET", f"/api/watch/targets/{user_id}")

    async def get_watch_overview(self, user_id: str) -> JSONDict:
        return await self._request("GET", f"/api/watch/overview/{user_id}")

    async def auto_evaluate_watch_triggers(
        self,
        request: Mapping[str, Any],
    ) -> JSONDict:
        return await self._request("POST", "/api/watch/triggers/auto-evaluate", request)

    async def create_playbook(self, request: Mapping[str, Any]) -> JSONDict:
        return await self._request("POST", "/api/flows/playbooks", request)

    async def list_skills(self, user_id: str) -> JSONDict:
        return await self._request("GET", f"/api/skills/{user_id}")

    async def get_skill_run_history(self, skill_id: str) -> JSONDict:
        return await self._request("GET", f"/api/skills/{skill_id}/history")

    async def evaluate_skill_definition(self, skill_id: str) -> JSONDict:
        return await self._request("GET", f"/api/skills/{skill_id}/evaluate")

    async def run_skill_definition(self, skill_id: str, request: Mapping[str, Any]) -> JSONDict:
        return await self._request("POST", f"/api/skills/{skill_id}/run", request)

    async def scan_skill(self, skill_id: str, request: Mapping[str, Any]) -> JSONDict:
        return await self._request("POST", f"/api/skills/{skill_id}/scan", request)

    async def get_discipline_profile(self, user_id: str) -> JSONDict:
        return await self._request("GET", f"/api/coach/profile/{user_id}")

    async def find_similarity_cases(self, request: Mapping[str, Any]) -> JSONDict:
        return await self._request("POST", "/api/coach/similarity", request)

    async def evaluate_action(self, request: Mapping[str, Any]) -> JSONDict:
        return await self._request("POST", "/api/coach/evaluate", request)

    async def daily_brief(self, user_id: str) -> JSONDict:
        return await self._request("GET", f"/api/inbox/brief/{user_id}")

    async def get_user_dna(self, user_id: str) -> JSONDict:
        return await self._request("GET", f"/api/memory/dna/{user_id}")

    async def get_memory_context(self, user_id: str) -> JSONDict:
        return await self._request("GET", f"/api/memory/context/{user_id}")

    async def get_quote(self, symbol: str) -> JSONDict:
        return await self._request("GET", f"/api/market/quotes/{symbol}")

    async def get_trade_context(self, user_id: str, symbol: str) -> JSONDict:
        return await self._request("GET", f"/api/trade/context/{user_id}/{symbol}")

    async def list_trade_plans(self, user_id: str) -> JSONDict:
        return await self._request("GET", f"/api/trade/users/{user_id}/plans")

    async def list_plan_deviations(self, user_id: str) -> JSONDict:
        return await self._request("GET", f"/api/trade/deviations/{user_id}")

    async def list_shadow_outcomes(self, user_id: str) -> JSONDict:
        return await self._request("GET", f"/api/trade/shadow-outcomes/{user_id}")

    async def agent_message(self, request: Mapping[str, Any]) -> JSONDict:
        return await self._request("POST", "/api/agent/messages", request)
