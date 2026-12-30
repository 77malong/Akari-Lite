"""Linux-only publish tests. No SSH, Nginx, or real download directory needed."""
from pathlib import Path
import hashlib
import sys
import tempfile
from uuid import uuid4

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
    from publish import publish


def test_promotion():
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        current = root / "current.7z"
        old = "Akari-Native-0.3.6-Win-x64.7z"
        new = "Akari-Native-0.3.7-Win-x64.7z"
        (root / old).write_bytes(b"old")
        current.symlink_to(old)

        def run(name, data, fail=False, corrupt=False, order=None):
            stage = ".upload-" + uuid4().hex
            (root / stage).write_bytes(data)
            digest = hashlib.sha256(b"other" if corrupt else data).hexdigest()

            def verify():
                assert current.resolve().name == name
                assert current.read_bytes() == data
                if fail:
                    raise RuntimeError("Simulated origin failure")

            try:
                publish(root, stage, name, digest, verify, run=order)
            finally:
                assert not (root / stage).exists()

        def rejected(expected, *args, **kwargs):
            before = current.resolve(), current.read_bytes()
            try:
                run(*args, **kwargs)
            except expected:
                assert before == (current.resolve(), current.read_bytes())
            else:
                raise AssertionError("Expected release rejection")

        rejected(ValueError, new, b"bad", corrupt=True)
        rejected(ValueError, "../unexpected", b"bad")
        rejected(RuntimeError, new, b"new", fail=True)
        run(new, b"new")
        run(new, b"new")
        rejected(ValueError, old, b"old")
        rejected(RuntimeError, new, b"rebuilt", fail=True)
        run(new, b"rebuilt")
        assert current.read_bytes() == b"rebuilt"
        assert (root / old).read_bytes() == b"old"
        run(new, b"ci", order=(20, 1))
        rejected(ValueError, new, b"older run", order=(19, 2))
        rejected(RuntimeError, new, b"failed", order=(21, 1), fail=True)
        run(new, b"retry", order=(20, 2))
        rejected(ValueError, new, b"stale retry", order=(20, 1))
        assert current.read_bytes() == b"retry"
        print("PASS bad payload, bad filename, rollback, retry, stale release, rebuild and CI order")


if __name__ == "__main__":
    test_promotion()
