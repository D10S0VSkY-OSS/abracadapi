"""Changes an identifier and a secret for a token (OAuth client credentials)."""

from __future__ import annotations

import os
import time
from typing import Any

import httpx

from ._errors import NotAuthenticated, UnexpectedReply

# How long a token serves when the server does not say it, and the last seconds in
# which it is not used, because it could expire on the way.
_LIFE = 300.0
_MARGIN = 30.0


class Grant:
    def __init__(self, url: httpx.URL, client_id: str, client_secret: str, scopes: str) -> None:
        if url.scheme != "https" and url.host not in ("localhost", "127.0.0.1", "::1"):
            raise ValueError(f"{url}: a secret is only sent over https")
        self._url = url
        self._client_id = client_id
        self._client_secret = client_secret
        self._scopes = scopes
        self._token = ""
        self._end = 0.0

    def current(self) -> str | None:
        return self._token if self._token and time.monotonic() < self._end else None

    def forget(self) -> None:
        self._token = ""

    def request(self, *, in_body: bool) -> dict[str, Any]:
        """The arguments of the call. The standard asks servers to take the secret in
        the header; some only take it in the body."""
        form = {"grant_type": "client_credentials"}
        if self._scopes:
            form["scope"] = self._scopes
        if in_body:
            form |= {"client_id": self._client_id, "client_secret": self._client_secret}
        auth = None if in_body else httpx.BasicAuth(self._client_id, self._client_secret)
        return {"url": self._url, "data": form, "auth": auth}

    def save(self, response: httpx.Response) -> str:
        if not response.is_success:
            raise NotAuthenticated(response)
        answer = response.json()
        token = answer.get("access_token") if isinstance(answer, dict) else None
        if not isinstance(token, str):
            raise UnexpectedReply("the server of tokens did not give one", None)
        life = float(answer.get("expires_in") or _LIFE)
        self._token, self._end = token, time.monotonic() + max(life - _MARGIN, 1.0)
        return token


def grant(
    prefix: str,
    base_url: str,
    token_url: str,
    client_id: str | None,
    client_secret: str | None,
    scopes: str,
) -> Grant | None:
    """The one of these values, or of the variables that start with ``prefix``."""
    client_id = client_id or os.environ.get(f"{prefix}_CLIENT_ID")
    client_secret = client_secret or os.environ.get(f"{prefix}_CLIENT_SECRET")
    if not client_id or not client_secret:
        return None
    return Grant(httpx.URL(base_url).join(token_url), client_id, client_secret, scopes)
