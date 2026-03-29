from pydantic_settings import BaseSettings, SettingsConfigDict


class MentorLangGraphSettings(BaseSettings):
    mentor_api_base_url: str = "http://127.0.0.1:8787"
    mentor_request_timeout_seconds: float = 15.0
    default_mode: str = "plan_then_act"
    enable_llm_planner: bool = True
    openai_api_key: str | None = None
    openai_supervisor_model: str = "gpt-5-mini"
    openai_specialist_model: str = "gpt-5-mini"

    model_config = SettingsConfigDict(
        env_prefix="MENTOR_LANGGRAPH_",
        extra="ignore",
    )
