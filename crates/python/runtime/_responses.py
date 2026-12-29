"""The responses behind the values that the methods return."""

from __future__ import annotations

from collections.abc import Generator
from contextlib import contextmanager
from contextvars import ContextVar

import httpx

_seen: ContextVar[list[httpx.Response] | None] = ContextVar("seen", default=None)


@contextmanager
def record_responses() -> Generator[list[httpx.Response]]:
    """Keeps the last response of each call made inside the ``with``, in order. Pages are
    calls too, and an error keeps its response as well."""
    seen: list[httpx.Response] = []
    token = _seen.set(seen)
    try:
        yield seen
    finally:
        _seen.reset(token)


def keep(response: httpx.Response) -> None:
    seen = _seen.get()
    if seen is not None:
        seen.append(response)
