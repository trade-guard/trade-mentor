from __future__ import annotations

from typing import Any

from starlette.responses import JSONResponse


def build_error_payload(
    code: str,
    message: str,
    *,
    detail: Any | None = None,
    error: Exception | None = None,
    stage: str | None = None,
) -> dict[str, Any]:
    payload: dict[str, Any] = {
        "code": code,
        "message": message,
    }
    if stage is not None:
        payload["stage"] = stage
    if error is not None:
        payload["type"] = type(error).__name__
        payload["cause"] = str(error)
    if detail is not None:
        payload["detail"] = detail
    return payload


def error_response(
    status_code: int,
    code: str,
    message: str,
    *,
    detail: Any | None = None,
    error: Exception | None = None,
    stage: str | None = None,
) -> JSONResponse:
    return JSONResponse(
        {"error": build_error_payload(code, message, detail=detail, error=error, stage=stage)},
        status_code=status_code,
    )
