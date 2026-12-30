"""Forced SSH command on the download host. Never execute client-supplied text."""
import os
from pathlib import Path
import re
import sys
from uuid import uuid4

# Installed together in a root-owned directory. The SSH command uses python -I.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from publish import check_origin, publish

LIMIT = 48 * 1024 * 1024
COMMAND = re.compile(
    r"publish ([1-9][0-9]{0,19}) ([1-9][0-9]{0,8}) ([0-9a-f]{40}) "
    r"(Akari-Native-[0-9]{1,5}\.[0-9]{1,5}\.[0-9]{1,5}-Win-x64\.7z) ([0-9a-f]{64})"
)


def receive(root, url, command, stream):
    match = COMMAND.fullmatch(command)
    if not match:
        raise ValueError("Expected a portable release")
    run, attempt, commit, name, digest = match.groups()
    stage = ".upload-" + uuid4().hex
    path = root / stage
    try:
        with path.open("xb") as output:
            header = stream.read(6)
            if header != b"7z\xbc\xaf'\x1c":
                raise ValueError("Expected a 7z archive")
            output.write(header)
            while block := stream.read(65536):
                if output.tell() + len(block) > LIMIT:
                    raise ValueError("Archive too large")
                output.write(block)
        publish(root, stage, name, digest, lambda: check_origin(url, name, digest),
                run=(int(run), int(attempt)))
        print("Published commit", commit)
    finally:
        path.unlink(missing_ok=True)


if __name__ == "__main__":
    os.umask(0o077)
    receive(Path("/srv/akari-downloads"), sys.argv[1],
            os.environ.get("SSH_ORIGINAL_COMMAND", ""), sys.stdin.buffer)
