"""The client that waits for each answer."""

from __future__ import annotations

import threading
import time
from collections.abc import Callable, Iterator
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
from ._events import events
from ._pages import Page
from ._responses import keep


class SyncBase(Base):
    _http: httpx.Client
    _provider: Callable[[], str] | None
    _lock: threading.Lock

    def _start(self, http: httpx.Client, token: str | Callable[[], str] | None) -> None:
        self._http = http
        self._provider = None if isinstance(token, str) else token
        self._lock = threading.Lock()

    def send(self, call: Call, *, stream: bool = False) -> httpx.Response:
        """Sends a call, trying again when it is safe. It does not look at the status."""
        call = self._keyed(call)
        attempt, renewed = 0, False
        while True:
            response, failure = None, None
            fresh = self._fresh()
            try:
                request = self._http.build_request(**self._arguments(call, fresh))
                request = self._signed(request, fresh)
                response = self._follow(request, stream)
            except httpx.TransportError as error:
                failure = error
            if response is not None and response.status_code == 401 and self._grant and not renewed:
                # The API may forget a token before the time that it said.
                response.close()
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
                response.close()
            time.sleep(wait)
            attempt += 1

    def _fresh(self) -> Credential | None:
        """A credential that changes: from a function of the person, or from OAuth."""
        if self._provider is not None:
            return self._given(self._provider())
        if self._grant is None:
            return None
        with self._lock:
            if token := self._grant.current():
                return "bearer", "", token
            response = self._http.post(**self._grant.request(in_body=False))
            if response.is_client_error:
                response = self._http.post(**self._grant.request(in_body=True))
            return "bearer", "", self._grant.save(response)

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
