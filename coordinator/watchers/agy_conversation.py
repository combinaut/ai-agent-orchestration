"""Find and read agy conversations."""

import os
import sqlite3
import uuid
from pathlib import Path
from urllib.parse import unquote, urlsplit

STORE = Path.home() / ".gemini/antigravity-cli/conversations"


def database(identifier, store=STORE):
    """The normalized conversation database path for ``identifier``."""
    return Path(store) / f"{uuid.UUID(identifier)}.db"


def protobuf_fields(data):
    """Yield the length-delimited fields in one protobuf message."""

    def varint(offset):
        value = shift = 0
        while offset < len(data):
            byte = data[offset]
            offset += 1
            value |= (byte & 127) << shift
            if not byte & 128:
                return value, offset
            shift += 7
            if shift > 63:
                break
        raise ValueError("truncated protobuf varint")

    offset = 0
    while offset < len(data):
        key, offset = varint(offset)
        wire_type = key & 7
        if wire_type == 2:
            length, offset = varint(offset)
            value = data[offset : offset + length]
            if len(value) != length:
                raise ValueError("truncated protobuf field")
            offset += length
            yield key >> 3, value
        elif wire_type == 0:
            _, offset = varint(offset)
        elif wire_type in (1, 5):
            offset += 8 if wire_type == 1 else 4
            if offset > len(data):
                raise ValueError("truncated protobuf field")
        else:
            raise ValueError("unsupported protobuf field")


def workspace_paths(folder):
    shown = os.fspath(folder)
    path = Path(os.path.normpath(shown))
    paths = (path.absolute(), path.resolve())
    return {os.path.normpath(shown), *(os.fspath(candidate) for candidate in paths)}


def protobuf_strings(data):
    """Yield length-delimited values from agy's nested protobuf metadata."""
    offset = 0
    while offset < len(data):
        key = data[offset]
        offset += 1
        if key & 7 != 2:
            return
        length = shift = 0
        while offset < len(data):
            byte = data[offset]
            offset += 1
            length |= (byte & 127) << shift
            if not byte & 128:
                break
            shift += 7
        else:
            return
        value, offset = data[offset : offset + length], offset + length
        yield value
        yield from protobuf_strings(value)


def matches_workspace(data, paths):
    """Whether agy's metadata stores exactly one of ``paths`` as a workspace URI."""
    for value in protobuf_strings(data):
        try:
            uri = urlsplit(value.decode())
        except UnicodeDecodeError:
            continue
        if uri.scheme == "file" and os.path.normpath(unquote(uri.path)) in paths:
            return True
    return False


def conversation_data(database):
    uri = database.resolve().as_uri() + "?mode=ro"
    connection = sqlite3.connect(uri, timeout=0.1, uri=True)
    try:
        connection.set_progress_handler(lambda: 1, 1_000_000)
        return [
            row[0]
            for row in connection.execute("SELECT data FROM trajectory_metadata_blob")
        ]
    finally:
        connection.close()


def transcript(identifier, store=STORE):
    """Read agy's user and assistant messages for one conversation."""
    try:
        conversation = database(identifier, store)
        if conversation.is_symlink() or not conversation.is_file():
            raise OSError("conversation database is unavailable")
        uri = conversation.resolve().as_uri() + "?mode=ro"
        connection = sqlite3.connect(uri, timeout=0.1, uri=True)
        try:
            rows = connection.execute(
                "SELECT step_payload FROM steps ORDER BY idx"
            ).fetchall()
        finally:
            connection.close()
        messages = []
        for (payload,) in rows:
            if not isinstance(payload, bytes):
                raise ValueError("step payload is not a blob")
            for kind, body in protobuf_fields(payload):
                if kind not in (19, 20):
                    continue
                fields = dict(protobuf_fields(body))
                text = fields.get(2 if kind == 19 else 1)
                if text is None:
                    continue
                messages.append(
                    {
                        "role": "user" if kind == 19 else "assistant",
                        "content": text.decode(),
                    }
                )
        if not messages:
            raise ValueError("conversation has no user or assistant messages")
        return messages
    except (OSError, sqlite3.Error, UnicodeError, ValueError) as error:
        raise ValueError(f"agy conversation cannot read: {error}") from error


def resolve(folder, store=STORE):
    """Return the sole agy conversation for ``folder``, or ``None`` when unsure."""
    try:
        paths = workspace_paths(folder)
        matches = []
        for database in Path(store).glob("*.db"):
            if database.is_symlink():
                continue
            try:
                identifier = str(uuid.UUID(database.stem))
                if any(
                    matches_workspace(data, paths)
                    for data in conversation_data(database)
                ):
                    matches.append(identifier)
            except (OSError, sqlite3.Error, UnicodeError, ValueError):
                return None
        return matches[0] if len(matches) == 1 else None
    except OSError:
        return None
