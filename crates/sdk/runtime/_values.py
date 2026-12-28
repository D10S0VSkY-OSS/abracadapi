"""Writes Python values the way the API expects them."""

from __future__ import annotations

import datetime as _dt
from collections.abc import Iterable, Mapping, Sequence
from enum import Enum
from typing import IO, Any, Literal
from urllib.parse import quote

from pydantic_core import to_jsonable_python


class Omit(Enum):
    """The value was not given. ``None`` is different: it is sent as null."""

    OMIT = "omit"


OMIT: Literal[Omit.OMIT] = Omit.OMIT

type Style = Literal["repeat", "comma", "space", "pipe", "deep", "json"]
type Upload = bytes | IO[bytes] | tuple[str, bytes | IO[bytes]]
type Pairs = list[tuple[str, str]]

_SEPARATORS = {"comma": ",", "space": " ", "pipe": "|"}


def plain(value: Any) -> str:
    match value:
        case bool():
            return "true" if value else "false"
        case None:
            return ""
        case _dt.date():
            return value.isoformat()
        case Enum():
            return str(value.value)
        case _:
            return str(value)


def segment(value: Any) -> str:
    """One piece of a path: it cannot add others or go up."""
    text = plain(value)
    if text in ("", ".", ".."):
        raise ValueError(f"{text!r} is not valid inside a path")
    return quote(text, safe="")


def pairs(name: str, value: Any, style: Style) -> Pairs:
    if value is OMIT or value is None:
        return []
    if style == "json":
        return [(name, _json(value))]
    if style == "deep":
        return list(_nested(name, value))
    if isinstance(value, Mapping):
        return [(str(key), plain(item)) for key, item in value.items()]
    if not isinstance(value, Sequence) or isinstance(value, (str, bytes)):
        return [(name, plain(value))]
    if style == "repeat":
        return [(name, plain(item)) for item in value]
    return [(name, _SEPARATORS[style].join(plain(item) for item in value))]


def query(*values: tuple[str, Any, Style]) -> Pairs:
    return [pair for name, value, style in values for pair in pairs(name, value, style)]


def given(values: Mapping[str, Any]) -> dict[str, Any]:
    return {name: value for name, value in values.items() if value is not OMIT}


def form(values: Any) -> Pairs:
    return [pair for key, item in dict(values).items() for pair in _nested(str(key), item)]


def parts(values: Any) -> tuple[Pairs, list[tuple[str, Any]]]:
    """The fields and the files of a multipart body."""
    fields: Pairs = []
    files: list[tuple[str, Any]] = []
    for name, value in dict(values).items():
        many = value if isinstance(value, list) else [value]
        uploads = [item for item in many if _is_upload(item)]
        files += [(name, item if isinstance(item, tuple) else (name, item)) for item in uploads]
        if not uploads:
            fields += _nested(name, value)
    return fields, files


def _is_upload(value: Any) -> bool:
    return isinstance(value, (bytes, tuple)) or hasattr(value, "read")


def _nested(name: str, value: Any) -> Iterable[tuple[str, str]]:
    if isinstance(value, Mapping):
        for key, item in value.items():
            yield from _nested(f"{name}[{key}]", item)
    elif isinstance(value, Sequence) and not isinstance(value, (str, bytes)):
        for index, item in enumerate(value):
            compound = isinstance(item, (Mapping, list, tuple))
            yield from _nested(f"{name}[{index if compound else ''}]", item)
    elif value is not OMIT:
        yield name, plain(value)


def _json(value: Any) -> str:
    import json

    return json.dumps(to_jsonable_python(value))
