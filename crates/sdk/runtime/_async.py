"""The client for ``async`` code."""

from __future__ import annotations

import asyncio
from collections.abc import AsyncIterator
from typing import Any, Self

import httpx

from ._base import (
    MAX_REDIRECTS,
    Base,
    Call,
    check,
    next_cursor,
    next_link,
    parse,
    redirected,
    validate,
)
from ._errors import ConnectionFailed
from ._events import async_events
from ._pages import AsyncPage


class AsyncBase(Base):
    _http: httpx.AsyncClient

    async def send(self, call: Call, *, stream: bool = False) -> httpx.Response:
        """Sends a call, trying again when it is safe. It does not look at the status."""
        attempt = 0
        while True:
            response, failure = None, None
            try:
                response = await self._follow(
                    self._http.build_request(**self._arguments(call)), stream
                )
            except httpx.TransportError as error:
                failure = error
            wait = self._wait(call, attempt, response)
            if wait is None and response is not None:
                return response
            if wait is None:
                raise ConnectionFailed(str(failure) or type(failure).__name__) from failure
            if response is not None:
                await response.aclose()
            await asyncio.sleep(wait)
            attempt += 1

    async def _follow(self, request: httpx.Request, stream: bool) -> httpx.Response:
        response = await self._http.send(request, stream=stream)
        for _ in range(MAX_REDIRECTS):
            following = redirected(response)
            if following is None:
                break
            await response.aclose()
            response = await self._http.send(following, stream=stream)
        return response

    async def _json(self, call: Call, returns: Any) -> Any:
        return parse(await self.send(call), returns)

    async def _nothing(self, call: Call) -> None:
        check(await self.send(call))

    async def _text(self, call: Call) -> str:
        response = await self.send(call)
        check(response)
        return response.text

    async def _bytes(self, call: Call) -> bytes:
        response = await self.send(call)
        check(response)
        return response.content

    async def _events(self, call: Call, returns: Any) -> AsyncIterator[Any]:
        response = await self.send(call, stream=True)
        try:
            if not response.is_success:
                await response.aread()
            check(response)
            async for data in async_events(response.aiter_lines()):
                yield validate(data, returns)
        finally:
            await response.aclose()

    async def _pages(self, call: Call, returns: Any) -> AsyncPage[Any]:
        response = await self.send(call)
        items = parse(response, returns)
        following = next_link(response)
        return AsyncPage(items, (lambda: self._pages(following, returns)) if following else None)

    async def _cursor(self, call: Call, returns: Any, parameter: str) -> AsyncPage[Any]:
        response = await self.send(call)
        page = parse(response, returns)
        following = next_cursor(call, response.content, parameter)
        more = (lambda: self._cursor(following, returns, parameter)) if following else None
        return AsyncPage(page.data, more)

    async def close(self) -> None:
        await self._http.aclose()

    async def __aenter__(self) -> Self:
        return self

    async def __aexit__(self, *_: object) -> None:
        await self.close()
