"""The client that waits for each answer."""

from __future__ import annotations

import time
from collections.abc import Iterator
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
from ._events import events
from ._pages import Page


class SyncBase(Base):
    _http: httpx.Client

    def send(self, call: Call, *, stream: bool = False) -> httpx.Response:
        """Sends a call, trying again when it is safe. It does not look at the status."""
        attempt = 0
        while True:
            response, failure = None, None
            try:
                response = self._follow(self._http.build_request(**self._arguments(call)), stream)
            except httpx.TransportError as error:
                failure = error
            wait = self._wait(call, attempt, response)
            if wait is None and response is not None:
                return response
            if wait is None:
                raise ConnectionFailed(str(failure) or type(failure).__name__) from failure
            if response is not None:
                response.close()
            time.sleep(wait)
            attempt += 1

    def _follow(self, request: httpx.Request, stream: bool) -> httpx.Response:
        response = self._http.send(request, stream=stream)
        for _ in range(MAX_REDIRECTS):
            following = redirected(response)
            if following is None:
                break
            response.close()
            response = self._http.send(following, stream=stream)
        return response

    def _json(self, call: Call, returns: Any) -> Any:
        return parse(self.send(call), returns)

    def _nothing(self, call: Call) -> None:
        check(self.send(call))

    def _text(self, call: Call) -> str:
        response = self.send(call)
        check(response)
        return response.text

    def _bytes(self, call: Call) -> bytes:
        response = self.send(call)
        check(response)
        return response.content

    def _events(self, call: Call, returns: Any) -> Iterator[Any]:
        response = self.send(call, stream=True)
        try:
            if not response.is_success:
                response.read()
            check(response)
            for data in events(response.iter_lines()):
                yield validate(data, returns)
        finally:
            response.close()

    def _pages(self, call: Call, returns: Any) -> Page[Any]:
        response = self.send(call)
        items = parse(response, returns)
        following = next_link(response)
        return Page(items, (lambda: self._pages(following, returns)) if following else None)

    def _cursor(self, call: Call, returns: Any, parameter: str) -> Page[Any]:
        response = self.send(call)
        page = parse(response, returns)
        following = next_cursor(call, response.content, parameter)
        more = (lambda: self._cursor(following, returns, parameter)) if following else None
        return Page(page.data, more)

    def close(self) -> None:
        self._http.close()

    def __enter__(self) -> Self:
        return self

    def __exit__(self, *_: object) -> None:
        self.close()
