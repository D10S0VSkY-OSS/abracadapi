"""What the two clients share: how a request is built and an answer is read."""

from __future__ import annotations

import os
import random
from base64 import b64encode
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from functools import cache
from typing import Any, ClassVar, Literal
from urllib.parse import urlencode
from uuid import uuid4

import httpx
from pydantic import TypeAdapter, ValidationError
from pydantic_core import to_jsonable_python

from . import _values as values
from ._errors import UnexpectedReply, error_of
from ._oauth import Grant

type Kind = Literal["json", "form", "multipart", "raw"]
type Place = Literal["bearer", "basic", "header", "query", "cookie", "aws"]
# Where it goes, the name that it has there, and its value.
type Credential = tuple[Place, str, str | None]

_REPEATABLE = {"GET", "HEAD", "OPTIONS", "PUT", "DELETE"}
_KEYED = {"POST", "PATCH"}
_TEMPORARY = {408, 429, 500, 502, 503, 504}
_LONGEST_WAIT = 60.0
MAX_REDIRECTS = 5


@dataclass(frozen=True)
class Call:
    """One operation with its values."""

    method: str
    path: str
    query: values.Pairs = field(default_factory=list)
    headers: values.Pairs = field(default_factory=list)
    cookies: values.Pairs = field(default_factory=list)
    body: Any = values.OMIT
    kind: Kind = "json"
    content_type: str = "application/json"
    # The header with the key that lets the API know a call that it has already done.
    key: str | None = None
    # The whole address, for the next page of a list.
    url: httpx.URL | None = None


class Base:
    """The settings of a client."""

    # Signs a request for a service of AWS.
    _signer: ClassVar[Callable[[httpx.Request, str, str | None], None] | None] = None

    def __init__(
        self,
        base_url: str,
        places: Sequence[tuple[Place, str, str]],
        secrets: Sequence[str | None],
        grant: Grant | None,
        max_retries: int,
        headers: Mapping[str, str] | None,
        idempotency_header: str | None,
    ) -> None:
        """``places`` says where each secret goes and the variable that has it when the
        person does not give it."""
        self._base_url = base_url.rstrip("/")
        self._credentials: list[Credential] = [
            (place, name, secret or os.environ.get(variable))
            for (place, name, variable), secret in zip(places, secrets, strict=True)
        ]
        self._grant = grant
        self._max_retries = max_retries
        self._headers = dict(headers or {})
        self._idempotency_header = idempotency_header

    def _given(self, secret: str) -> Credential:
        """A secret of the moment, in the place of the first credential."""
        place, name, _ = self._credentials[0]
        return place, name, secret

    def _keyed(self, call: Call) -> Call:
        """The call with its key, which has to be the same in every attempt."""
        name = call.key or (self._idempotency_header if call.method in _KEYED else None)
        if name is None:
            return call
        if any(header.lower() == name.lower() for header, _ in call.headers):
            return replace(call, key=name)
        return replace(call, key=name, headers=[*call.headers, (name, str(uuid4()))])

    def _arguments(self, call: Call, fresh: Credential | None = None) -> dict[str, Any]:
        """The arguments of ``httpx.Client.build_request``. ``fresh`` goes before the
        other credentials."""
        query, cookies = list(call.query), list(call.cookies)
        headers = {"accept": "application/json, */*;q=0.5", **self._headers, **dict(call.headers)}
        url = call.url or httpx.URL(self._base_url + call.path)
        arguments: dict[str, Any] = {"method": call.method, "url": url}
        signed: dict[str, str] = {}
        for place, name, secret in [*([fresh] if fresh else []), *self._credentials]:
            if not secret or place == "aws":
                continue
            if place == "query":
                query.append((name, secret))
            elif place == "cookie":
                cookies.append((name, secret))
            else:
                # When two use the same header, the first wins.
                key, value = _header(place, name, secret)
                signed.setdefault(key, value)
        headers |= signed
        if cookies:
            headers["cookie"] = "; ".join(f"{key}={value}" for key, value in cookies)
        if query:
            new = {key for key, _ in query}
            kept = [pair for pair in url.params.multi_items() if pair[0] not in new]
            arguments["params"] = httpx.QueryParams([*kept, *query])
        return arguments | {"headers": headers} | _content(call, headers)

    def _signed(self, request: httpx.Request, fresh: Credential | None) -> httpx.Request:
        keys = [one for one in [fresh or self._credentials[0], *self._credentials] if one[0] == "aws"]
        if self._signer and keys:
            self._signer(request, *keys[0][1:])
        return request

    def _wait(self, call: Call, attempt: int, response: httpx.Response | None) -> float | None:
        """Seconds before trying again, or ``None`` to give up."""
        refused = response is not None and response.status_code == 429
        safe = call.method in _REPEATABLE or call.key is not None or refused
        if attempt >= self._max_retries or not safe:
            return None
        if response is None:
            return _backoff(attempt)
        if response.status_code not in _TEMPORARY:
            return None
        try:
            asked = float(response.headers.get("retry-after", ""))
        except ValueError:
            return _backoff(attempt)
        return asked if asked <= _LONGEST_WAIT else None


def redirected(response: httpx.Response) -> httpx.Request | None:
    """The next request of a redirect, only inside the same origin: the
    credential must not reach another host."""
    following = response.next_request
    if following is None:
        return None
    return following if _same(response.request.url, following.url) else None


def _same(old: httpx.URL, new: httpx.URL) -> bool:
    return (old.scheme, old.host, old.port) == (new.scheme, new.host, new.port)


def parse[T](response: httpx.Response, returns: type[T] | Any) -> T:
    check(response)
    return validate(response.content, returns)


def check(response: httpx.Response) -> None:
    if not response.is_success:
        raise error_of(response)


def validate(content: bytes | str, returns: Any) -> Any:
    try:
        return _adapter(returns).validate_json(content)
    except ValidationError as error:
        raise UnexpectedReply(f"the answer is not as documented: {error}", content) from error


def next_link(response: httpx.Response) -> Call | None:
    """The page that the ``Link`` header announces, if it is on the same host."""
    url = response.links.get("next", {}).get("url")
    if not url:
        return None
    target = response.request.url.join(url)
    return Call("GET", target.path, url=target) if _same(response.request.url, target) else None


def next_cursor(call: Call, content: bytes, parameter: str) -> Call | None:
    """``{"data": [...], "has_more": true}``: the next page starts after the last id."""
    page = _adapter(dict[str, Any]).validate_json(content)
    if not page.get("has_more") or not page.get("data"):
        return None
    query = [pair for pair in call.query if pair[0] not in (parameter, "ending_before")]
    return replace(call, query=[*query, (parameter, str(page["data"][-1]["id"]))])


@cache
def _adapter(returns: Any) -> TypeAdapter[Any]:
    return TypeAdapter(returns)


def _backoff(attempt: int) -> float:
    return min(0.5 * 2**attempt, 8.0) * random.uniform(0.75, 1.25)


def _header(place: Place, name: str, secret: str) -> tuple[str, str]:
    if place == "bearer":
        # Some documents ask for the word too, so people paste it.
        token = secret[7:] if secret[:7].lower() == "bearer " else secret
        return "authorization", f"Bearer {token}"
    if place == "basic":
        pair = secret if ":" in secret else secret + ":"
        return "authorization", "Basic " + b64encode(pair.encode()).decode()
    return name.lower(), secret


def _content(call: Call, headers: dict[str, str]) -> dict[str, Any]:
    if call.body is values.OMIT:
        return {}
    if call.kind == "json":
        headers["content-type"] = call.content_type
        return {"json": to_jsonable_python(call.body, by_alias=True)}
    if call.kind == "multipart":
        # Some documents describe only the file, without the name of its field.
        body = call.body if isinstance(call.body, Mapping) else {"file": call.body}
        fields, files = values.parts(body)
        # Without a file, httpx would send the fields as a plain form.
        return {"files": [(name, (None, value)) for name, value in fields] + files}
    headers["content-type"] = call.content_type
    if call.kind == "form" and not isinstance(call.body, (str, bytes)):
        return {"content": str(urlencode(values.form(call.body)))}
    return {"content": call.body}
