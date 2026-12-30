"""The login of a person with a browser, for a program that runs on their machine (OAuth
authorization code with PKCE)."""

from __future__ import annotations

import hashlib
import os
import secrets
import threading
import time
import webbrowser
from base64 import urlsafe_b64encode
from collections.abc import Callable, Mapping
from http.server import BaseHTTPRequestHandler, HTTPServer
from typing import Any, cast
from urllib.parse import parse_qsl, urlsplit

import httpx

from . import _login as known
from ._errors import ApiError

# What a person takes at most to say yes.
_PATIENCE = 300.0
# How long a token serves when the server does not say it, and the last seconds in
# which it is not used, because it could expire on the way.
_LIFE = 300.0
_MARGIN = 30.0


class BrowserSession:
    """The token of a person, which is renewed while the server allows it. Give it to a
    client as its ``token``. With an async client, ``lambda: asyncio.to_thread(session)``
    does not stop the rest while it is renewed."""

    def __init__(
        self,
        send: Callable[..., httpx.Response],
        url: httpx.URL,
        client_id: str,
        client_secret: str | None,
        refresh_token: str | None,
    ) -> None:
        self._send = send
        self._url = url
        self._client_id = client_id
        self._client_secret = client_secret
        self._token = ""
        # By the clock of the wall, because a laptop sleeps.
        self._end = 0.0
        self._lock = threading.Lock()
        # To log in again without the browser. Keep it where only the person can read it.
        # It may change with each new token.
        self.refresh_token = refresh_token

    def __call__(self) -> str:
        """The token, or a new one when it has ended."""
        with self._lock:
            if time.time() >= self._end:
                if not self.refresh_token:
                    raise ApiError("the login has ended: log in again")
                self._ask(grant_type="refresh_token", refresh_token=self.refresh_token)
            return self._token

    def _ask(self, **form: str) -> None:
        """The standard asks servers to take the secret in the header; some only take it
        in the body."""
        headers = {"accept": "application/json"}
        user = {"client_id": self._client_id}
        if self._client_secret:
            auth = httpx.BasicAuth(self._client_id, self._client_secret)
            response = self._send("POST", self._url, data=form, auth=auth, headers=headers)
            user["client_secret"] = self._client_secret
        if not self._client_secret or response.is_client_error:
            response = self._send("POST", self._url, data=form | user, headers=headers)
        answer = _read(response)
        token = answer.get("access_token")
        if not isinstance(token, str) or not token:
            reason = _clean(answer.get("error") or "no token")
            status = response.status_code
            raise ApiError(f"{self._url} did not give a token: HTTP {status}, {reason}")
        life = float(answer.get("expires_in") or _LIFE)
        self._token, self._end = token, time.time() + max(life - _MARGIN, 1.0)
        # Some servers give the next one only when it changes.
        self.refresh_token = answer.get("refresh_token") or self.refresh_token


def browser_login(
    client_id: str | None = None,
    *,
    client_secret: str | None = None,
    scopes: str = "",
    refresh_token: str | None = None,
    port: int = 0,
    params: Mapping[str, str] | None = None,
    open_page: Callable[[str], object] = webbrowser.open,
    base_url: str = known.BASE_URL,
    http_client: httpx.Client | None = None,
) -> BrowserSession:
    """Opens the page of the API and waits until the person says yes, five minutes at most.

    ``client_id`` is what the API gave to your application, or its variable. With the
    ``refresh_token`` of an earlier session there is no need for the browser while it serves.
    ``port`` is for an API that only accepts one address, ``http://127.0.0.1:PORT/callback``.
    ``params`` has more values for the page, such as ``audience``. ``open_page`` gets the
    address of the page, to show it in another way."""
    client_id = client_id or os.environ.get(known.CLIENT_ID)
    if not client_id:
        raise ValueError(f"the login needs client_id, or the variable {known.CLIENT_ID}")
    client_secret = client_secret or os.environ.get(known.CLIENT_SECRET)

    def send(method: str, url: httpx.URL, **options: Any) -> httpx.Response:
        # A code or a secret never follows a redirect to another host.
        request = http_client.request if http_client else httpx.request
        try:
            return request(method, url, follow_redirects=False, **options)
        except httpx.TransportError as error:
            raise ApiError(f"the login cannot reach {url.host}: {error}") from error

    page, token_url = _places(send, base_url)
    session = BrowserSession(send, token_url, client_id, client_secret, refresh_token)
    if refresh_token:
        try:
            session()
            return session
        except ApiError:
            # An old one that does not serve is not an error: the person logs in again.
            session.refresh_token = None
    state, verifier = secrets.token_urlsafe(32), secrets.token_urlsafe(32)
    challenge = urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).rstrip(b"=")
    with _Waiting(("127.0.0.1", port), _Callback) as waiting:
        waiting.state = state
        redirect = f"http://127.0.0.1:{waiting.server_port}/callback"
        values = {
            "response_type": "code",
            "client_id": client_id,
            "redirect_uri": redirect,
            "state": state,
            "code_challenge": challenge.decode(),
            "code_challenge_method": "S256",
        }
        if scopes := scopes or ("openid" if known.DISCOVERY_URL else ""):
            values["scope"] = scopes
        address = page.copy_merge_params(values | dict(params or {}))
        if open_page(str(address)) is False:
            raise ApiError("there is no browser here: show the page with open_page")
        code = waiting.code()
    session._ask(
        grant_type="authorization_code", code=code, redirect_uri=redirect, code_verifier=verifier
    )
    return session


def _places(send: Callable[..., httpx.Response], base_url: str) -> tuple[httpx.URL, httpx.URL]:
    """The page for the person and the server of tokens."""
    base = httpx.URL(base_url)
    if not known.DISCOVERY_URL:
        return _safe(base.join(known.AUTHORIZATION_URL)), _safe(base.join(known.TOKEN_URL))
    url = _safe(base.join(known.DISCOVERY_URL))
    found = _read(send("GET", url))
    try:
        page, token = found["authorization_endpoint"], found["token_endpoint"]
    except KeyError as error:
        raise ApiError(f"{url} has no {error}") from None
    return _safe(base.join(page)), _safe(base.join(token))


def _safe(url: httpx.URL) -> httpx.URL:
    """A code or a secret never travels in the clear."""
    is_local = url.scheme == "http" and url.host in ("localhost", "127.0.0.1", "::1")
    if url.scheme != "https" and not is_local:
        raise ValueError(f"{url}: a login is only done over https")
    return url


def _read(response: httpx.Response) -> dict[str, Any]:
    try:
        answer = response.json()
    except ValueError:
        return {}
    return answer if isinstance(answer, dict) else {}


def _clean(text: object) -> str:
    return "".join(letter if letter.isprintable() else " " for letter in str(text))


class _Waiting(HTTPServer):
    """Gets the answer that the browser brings."""

    # In Windows, another program could take the port too.
    allow_reuse_address = os.name != "nt"
    state = ""
    answer: dict[str, str] | None = None

    def code(self) -> str:
        end = time.monotonic() + _PATIENCE
        while self.answer is None:
            self.timeout = end - time.monotonic()
            if self.timeout <= 0:
                raise ApiError("nobody finished the login in five minutes")
            self.handle_request()
        if code := self.answer.get("code"):
            return code
        reason = self.answer.get("error_description") or self.answer.get("error", "")
        raise ApiError(f"the login was refused: {_clean(reason)}")


class _Callback(BaseHTTPRequestHandler):
    # A browser may open a connection and say nothing.
    timeout = 5

    def do_GET(self) -> None:
        waiting = cast("_Waiting", self.server)
        url = urlsplit(self.path)
        given = dict(parse_qsl(url.query))
        # Other pages may call this port too, and they do not know the state.
        state = given.get("state", "").encode()
        if url.path != "/callback" or not secrets.compare_digest(state, waiting.state.encode()):
            self._reply(404, "This page is only for a login.")
            return
        waiting.answer = given
        done = "Done. You can close this page."
        self._reply(200, done if given.get("code") else "The login did not finish.")

    def _reply(self, status: int, text: str) -> None:
        self.send_response(status)
        self.send_header("content-type", "text/plain")
        self.send_header("content-length", str(len(text)))
        self.end_headers()
        self.wfile.write(text.encode())

    def log_message(self, format: str, *args: Any) -> None:
        """Nothing: the address has the code."""
