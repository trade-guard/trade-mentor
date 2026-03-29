from __future__ import annotations

from ...memory.traces import trace
from ...memory.working import message_context, specialist_patch
from ...skills.playbooks import infer_playbook_name
from ...state import TradeMentorState
from ...tools import call_tool, tool_trace_label
from ...tools.protocols import MentorBackend


async def create_playbook_node(
    state: TradeMentorState,
    backend: MentorBackend,
) -> TradeMentorState:
    context = message_context(state)
    context.update(specialist_patch(state))
    traces = []
    context_bundle: dict[str, object] = {}
    reasoning: list[str] = []
    request = {
        "user_id": state["user_id"],
        "name": context.get("name", infer_playbook_name(state["message"])),
        "prompt": state["message"],
        "workflow_steps": context.get("workflow_steps"),
    }
    try:
        response = await call_tool(backend, "create_playbook", request=request)
        traces.append(
            trace(
                node="create_playbook",
                role="skill_planner",
                tool=tool_trace_label("create_playbook"),
                request=request,
                response=response,
            )
        )

        skill_definition = response.get("skill_definition", {})
        skill_id = skill_definition.get("skill_id") if isinstance(skill_definition, dict) else None
        if skill_id is not None:
            try:
                evaluation = await call_tool(
                    backend,
                    "evaluate_skill_definition",
                    skill_id=str(skill_id),
                )
                context_bundle["skill_evaluation"] = evaluation.get("evaluation", evaluation)
                traces.append(
                    trace(
                        node="create_playbook",
                        role="skill_planner",
                        tool=tool_trace_label("evaluate_skill_definition", skill_id=str(skill_id)),
                        request={},
                        response=evaluation,
                        note="post-publish skill evaluation",
                    )
                )
                reasoning.append("skill_evaluated")
            except Exception as error:  # pragma: no cover
                traces.append(
                    trace(
                        node="create_playbook",
                        role="skill_planner",
                        tool=tool_trace_label("evaluate_skill_definition", skill_id=str(skill_id)),
                        request={},
                        error=str(error),
                        note="skill evaluation failed but playbook was created",
                    )
                )

            run_input = context.get("run_input")
            if isinstance(run_input, dict):
                try:
                    run = await call_tool(
                        backend,
                        "run_skill_definition",
                        skill_id=str(skill_id),
                        request=run_input,
                    )
                    context_bundle["skill_run_preview"] = run.get("run", run)
                    traces.append(
                        trace(
                            node="create_playbook",
                            role="skill_planner",
                            tool=tool_trace_label("run_skill_definition", skill_id=str(skill_id)),
                            request=run_input,
                            response=run,
                            note="optional preview run after publish",
                        )
                    )
                    reasoning.append("skill_preview_run")
                except Exception as error:  # pragma: no cover
                    traces.append(
                        trace(
                            node="create_playbook",
                            role="skill_planner",
                            tool=tool_trace_label("run_skill_definition", skill_id=str(skill_id)),
                            request=run_input,
                            error=str(error),
                            note="preview run failed but playbook was created",
                        )
                    )

        name = response.get("skill_definition", {}).get("name", request["name"])
        return {
            "context_bundle": context_bundle,
            "payload": response,
            "reply": state.get("specialist_plan", {}).get(
                "user_reply_hint",
                f"LangGraph 已发布交易剧本：{name}。",
            ),
            "reasoning": reasoning,
            "tool_traces": traces,
        }
    except Exception as error:  # pragma: no cover
        return {
            "errors": [str(error)],
            "tool_traces": [
                trace(
                    node="create_playbook",
                    role="skill_planner",
                    tool=tool_trace_label("create_playbook"),
                    request=request,
                    error=str(error),
                )
            ],
        }
