"""The signature that AWS asks for in each request, in its version 4."""

from __future__ import annotations

import hashlib
import hmac
import os
import re
from collections.abc import Mapping
from datetime import UTC, datetime
from urllib.parse import quote

import httpx

_REGION = re.compile(r"[a-z]+(-[a-z]+)+-\d+")


def sign(
    request: httpx.Request, service: str, secret: str | None, now: datetime | None = None
) -> None:
    """``secret`` is ``KEY_ID:SECRET``, with ``:SESSION_TOKEN`` when there is one. Without
    it, the variables of AWS are used, and without them the request goes as it is."""
    secret = secret or _from_env(os.environ)
    if not secret or "authorization" in request.headers:
        return
    key_id, _, rest = secret.partition(":")
    key, _, token = rest.partition(":")
    if not key:
        raise ValueError(
            "a credential of AWS is KEY_ID:SECRET, with :SESSION_TOKEN if it has one"
        )
    payload = hashlib.sha256(request.read()).hexdigest()
    time = (now or datetime.now(UTC)).strftime("%Y%m%dT%H%M%SZ")
    request.headers["x-amz-date"] = time
    if token:
        request.headers["x-amz-security-token"] = token
    if service == "s3":
        request.headers["x-amz-content-sha256"] = payload

    pairs = request.url.params.multi_items()
    query = "&".join(
        f"{name}={value}"
        for name, value in sorted((quote(key, "~"), quote(value, "~")) for key, value in pairs)
    )
    if query:
        # What is sent is what is signed.
        request.url = request.url.copy_with(query=query.encode())
    names, text = _summary(request, service, query, payload)

    steps = [time[:8], _region(request.url.host, os.environ), service, "aws4_request"]
    scope = "/".join(steps)
    text = "\n".join(
        ["AWS4-HMAC-SHA256", time, scope, hashlib.sha256(text.encode()).hexdigest()]
    )
    code = f"AWS4{key}".encode()
    for step in [*steps, text]:
        code = hmac.digest(code, step.encode(), "sha256")
    request.headers["authorization"] = (
        f"AWS4-HMAC-SHA256 Credential={key_id}/{scope}, SignedHeaders={names}, "
        f"Signature={code.hex()}"
    )


def _summary(
    request: httpx.Request, service: str, query: str, payload: str
) -> tuple[str, str]:
    """The request as text, after the names of the headers that it has."""
    signed = {
        name: " ".join(value.split())
        for name, value in sorted(request.headers.items())
        if name in ("content-type", "host") or name.startswith("x-amz-")
    }
    names = ";".join(signed)
    path = request.url.raw_path.partition(b"?")[0].decode()
    # The path is written twice, except in S3.
    path = quote(path, "/%~" if service == "s3" else "/~")
    lines = "".join(f"{name}:{value}\n" for name, value in signed.items())
    return names, f"{request.method}\n{path}\n{query}\n{lines}\n{names}\n{payload}"


def _from_env(env: Mapping[str, str]) -> str | None:
    """The credential that the tools of AWS use."""
    key_id, key = env.get("AWS_ACCESS_KEY_ID"), env.get("AWS_SECRET_ACCESS_KEY")
    return f"{key_id}:{key}:{env.get('AWS_SESSION_TOKEN', '')}" if key_id and key else None


def _region(host: str, env: Mapping[str, str]) -> str:
    """The one in the address, or that of the person. The addresses of AWS without one are
    global."""
    for label in host.split("."):
        if _REGION.fullmatch(label):
            return label
    given = env.get("AWS_REGION") or env.get("AWS_DEFAULT_REGION")
    return given if given and not host.endswith(".amazonaws.com") else "us-east-1"
