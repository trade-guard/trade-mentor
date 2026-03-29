from __future__ import annotations

from dataclasses import dataclass

from ..state import ToolName


@dataclass(frozen=True)
class ToolDescriptor:
    tool_name: ToolName
    http_method: str
    path_template: str
    backend_method: str
    summary: str
