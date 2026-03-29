from __future__ import annotations

from .traces import trace
from .working import message_context, specialist_patch

__all__ = [
    "build_coaching_evidence",
    "build_context_evidence",
    "build_specialist_scratchpad",
    "build_supervisor_scratchpad",
    "message_context",
    "render_scratchpad",
    "specialist_patch",
    "trace",
]


def build_context_evidence(*args, **kwargs):
    from .evidence import build_context_evidence as impl

    return impl(*args, **kwargs)


def build_coaching_evidence(*args, **kwargs):
    from .evidence import build_coaching_evidence as impl

    return impl(*args, **kwargs)


def build_specialist_scratchpad(*args, **kwargs):
    from .scratchpad import build_specialist_scratchpad as impl

    return impl(*args, **kwargs)


def build_supervisor_scratchpad(*args, **kwargs):
    from .scratchpad import build_supervisor_scratchpad as impl

    return impl(*args, **kwargs)


def render_scratchpad(*args, **kwargs):
    from .scratchpad import render_scratchpad as impl

    return impl(*args, **kwargs)
