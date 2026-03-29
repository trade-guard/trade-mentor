from __future__ import annotations

from collections.abc import Mapping
from typing import Any, Protocol


JSONDict = dict[str, Any]


class TradeTools(Protocol):
    async def create_holding_draft(self, request: Mapping[str, Any]) -> JSONDict: ...

    async def record_buy(self, request: Mapping[str, Any]) -> JSONDict: ...

    async def get_trade_context(self, user_id: str, symbol: str) -> JSONDict: ...

    async def list_trade_plans(self, user_id: str) -> JSONDict: ...

    async def list_plan_deviations(self, user_id: str) -> JSONDict: ...

    async def list_shadow_outcomes(self, user_id: str) -> JSONDict: ...


class WatchTools(Protocol):
    async def create_watch_ma20(self, request: Mapping[str, Any]) -> JSONDict: ...

    async def list_watch_targets(self, user_id: str) -> JSONDict: ...

    async def get_watch_overview(self, user_id: str) -> JSONDict: ...

    async def auto_evaluate_watch_triggers(
        self,
        request: Mapping[str, Any],
    ) -> JSONDict: ...


class SkillTools(Protocol):
    async def create_playbook(self, request: Mapping[str, Any]) -> JSONDict: ...

    async def list_skills(self, user_id: str) -> JSONDict: ...

    async def get_skill_run_history(self, skill_id: str) -> JSONDict: ...

    async def evaluate_skill_definition(self, skill_id: str) -> JSONDict: ...

    async def run_skill_definition(self, skill_id: str, request: Mapping[str, Any]) -> JSONDict: ...

    async def scan_skill(self, skill_id: str, request: Mapping[str, Any]) -> JSONDict: ...


class CoachTools(Protocol):
    async def get_discipline_profile(self, user_id: str) -> JSONDict: ...

    async def find_similarity_cases(self, request: Mapping[str, Any]) -> JSONDict: ...

    async def evaluate_action(self, request: Mapping[str, Any]) -> JSONDict: ...

    async def daily_brief(self, user_id: str) -> JSONDict: ...


class MemoryTools(Protocol):
    async def get_user_dna(self, user_id: str) -> JSONDict: ...

    async def get_memory_context(self, user_id: str) -> JSONDict: ...


class MarketTools(Protocol):
    async def get_quote(self, symbol: str) -> JSONDict: ...


class RuntimeTools(Protocol):
    async def agent_message(self, request: Mapping[str, Any]) -> JSONDict: ...


class MentorBackend(
    TradeTools,
    WatchTools,
    SkillTools,
    CoachTools,
    MemoryTools,
    MarketTools,
    RuntimeTools,
    Protocol,
):
    pass
