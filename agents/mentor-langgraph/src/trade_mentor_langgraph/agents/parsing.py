from __future__ import annotations

import re
from collections.abc import Mapping


def extract_symbol(message: str, context: Mapping[str, object]) -> str | None:
    symbol = context.get("symbol")
    if isinstance(symbol, str) and symbol.strip():
        return symbol.strip().upper()

    blacklist = {"ma20", "macd", "playbook", "rsi", "trade"}
    for token in re.split(r"[^A-Za-z0-9]+", message):
        cleaned = token.strip()
        lowered = cleaned.lower()
        if (
            cleaned
            and any(ch.isalpha() for ch in cleaned)
            and len(cleaned) <= 10
            and lowered not in blacklist
        ):
            return cleaned.upper()
    return None


def extract_side(message: str, context: Mapping[str, object]) -> str:
    side = context.get("intended_side") or context.get("side")
    if isinstance(side, str) and side.strip():
        return side.strip().upper()
    lowered = message.lower()
    if "做空" in lowered or "short" in lowered:
        return "SHORT"
    return "LONG"
