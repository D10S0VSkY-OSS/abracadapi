"""The client for ``async`` code."""

from __future__ import annotations

import asyncio
from collections.abc import AsyncIterator, Awaitable, Callable
from typing import Any, Self

import httpx

from ._base import (
    MAX_REDIRECTS,
    Base,
    Call,
    Credential,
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
from ._responses import keep


class AsyncBase(Base):
    _http: httpx.AsyncClient
    _provider: Callable[[], str | Awaitable[str]] | None
    _lock: asyncio.Lock

    def _start(
        self,
        http: httpx.AsyncClient,
        token: str | Callable[[], str | Awaitable[str]] | None,
    ) -> None:
        self._http = http
        self._provider = None if isinstance(token, str) else token
        self._lock = asyncio.Lock()

    async def send(self, call: Call, *, stream: bool = False) -> httpx.Response:
        """Sends a call, trying again when it is safe. It does not look at the status."""
        call = self._keyed(call)
        attempt, renewed = 0, False
        while True:
            response, failure = None, None
            fresh = await self._fresh()
            try:
                request = self._http.build_request(**self._arguments(call, fresh))
                request = self._signed(request, fresh)
                response = await self._follow(request, stream)
            except httpx.TransportError as error:
                failure = error
            if response is not None and response.status_code == 401 and self._grant and not renewed:
                # The API may forget a token before the time that it said.
                await response.aclose()
                self._grant.forget()
                renewed = True
                continue
            wait = self._wait(call, attempt, response)
            if wait is None and response is not None:
                keep(response)
                return response
            if wait is None:
                raise ConnectionFailed(str(failure) or type(failure).__name__) from failure
            if response is not None:
                await response.aclose()
            await asyncio.sleep(wait)
            attempt += 1

    async def _fresh(self) -> Credential | None:
        """A credential that changes: from a function of the person, or from OAuth."""
        if self._provider is not None:
            token = self._provider()
            return self._given(token if isinstance(token, str) else await token)
        if self._grant is None:
            return None
        async with self._lock:
            if token := self._grant.current():
                return "bearer", "", token
            response = await self._http.post(**self._grant.request(in_body=False))
            if response.is_client_error:
                response = await self._http.post(**self._grant.request(in_body=True))
            return "bearer", "", self._grant.save(response)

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
