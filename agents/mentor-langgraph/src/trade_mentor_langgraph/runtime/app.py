from ..tools.http import HttpMentorBackend
from ..config import MentorLangGraphSettings
from ..supervisor.planner import build_default_planner
from .graph import build_trade_mentor_graph

settings = MentorLangGraphSettings()
graph = build_trade_mentor_graph(
    HttpMentorBackend(
        base_url=settings.mentor_api_base_url,
        timeout_seconds=settings.mentor_request_timeout_seconds,
    ),
    build_default_planner(settings),
)
