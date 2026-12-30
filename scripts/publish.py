"""Run over SSH on the Linux download host. No server restart or config edits."""
import fcntl
import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
from uuid import uuid4


def version(name):
    match = re.fullmatch(r"Akari-Native-([0-9]+\.[0-9]+\.[0-9]+)-Win-x64\.7z", name)
    if match is None:
        raise ValueError("Unexpected archive name")
    return tuple(map(int, match[1].split(".")))


def check_origin(url, name, digest):
    domain = re.fullmatch(r"https://([A-Za-z0-9.-]+)/akari", url)[1]
    response = subprocess.check_output([
        "curl", "--noproxy", "*", "--max-time", "30", "-fsSi",
        "--resolve", f"{domain}:443:127.0.0.1", url,
    ])
    headers, _, payload = response.partition(b"\r\n\r\n")
    if hashlib.sha256(payload).hexdigest() != digest or (
        f'filename="{name}"'.encode() not in headers
    ):
        raise ValueError("HTTPS endpoint returned an unexpected file")


def point_at(link, target):
    temp = link.with_name(".next-" + uuid4().hex)
    temp.symlink_to(target)
    try:
        os.replace(temp, link)
    finally:
        temp.unlink(missing_ok=True)


def publish(root, stage, name, digest, verify, *, run=None):
    if not re.fullmatch(r"\.upload-[a-f0-9]{32}", stage):
        raise ValueError("Unexpected staging path")
    archive = root / stage
    link = root / "current.7z"
    if not archive.is_file() or archive.is_symlink():
        raise ValueError("Expected a regular staging file")
    try:
        if hashlib.sha256(archive.read_bytes()).hexdigest() != digest:
            raise ValueError("Upload hash mismatch")
        # Lock the check, promotion and verification as a single operation.
        with (root / ".publish.lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            marker = root / ".ci-order"
            if run and marker.exists():
                last = tuple(map(int, marker.read_text().split()))
                if run < last:
                    raise ValueError("A newer workflow run was already published")
            previous = link.resolve(strict=True)
            if not link.is_symlink() or not previous.is_relative_to(root) or not previous.is_file():
                raise ValueError("Unexpected current release link")
            if version(name) < version(previous.name):
                raise ValueError("Refusing to publish a stale build over a newer release")

            # A rebuild of the same version may produce different bytes. Keep
            # both until verification finishes, even if the basenames match.
            dest = root / digest / name
            dest.parent.mkdir(mode=0o750, exist_ok=True)
            if dest.parent.resolve() != dest.parent:
                raise ValueError("Unexpected release directory")
            owner = root.stat()
            # Local uploads may run as root. CI runs as the directory owner
            # in a setgid directory and cannot change group arbitrarily.
            if os.geteuid() == 0:
                os.chown(dest.parent, owner.st_uid, owner.st_gid)
                os.chown(archive, -1, owner.st_gid)
            elif dest.parent.stat().st_gid != owner.st_gid or archive.stat().st_gid != owner.st_gid:
                raise PermissionError("Expected the inherited download group")
            dest.parent.chmod(0o750)
            archive.chmod(0o640)
            os.replace(archive, dest)
            point_at(link, dest.relative_to(root))
            try:
                verify()
                if run:
                    pending = root / (".ci-order-" + uuid4().hex)
                    pending.write_text(f"{run[0]} {run[1]}\n")
                    os.replace(pending, marker)
            except BaseException:
                point_at(link, previous.relative_to(root))
                print("Rolled back to", previous.name, file=sys.stderr)
                raise
            print("PASS origin", name, digest)
    finally:
        archive.unlink(missing_ok=True)


if __name__ == "__main__":
    stage, name, digest, url = sys.argv[1:]
    publish(Path("/srv/akari-downloads"), stage, name, digest, lambda: check_origin(url, name, digest))
