"""Check the Git index for local packages and binary data before sharing source.

Run after staging. No working files or history are inspected. This catches accidental
inclusion of private captures, not sensitive text or unreviewed rights.
"""
import codecs
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def check_blob(stream, size, path):
    """Inspect a staged blob with bounded memory, even for a renamed model."""
    decoder = codecs.getincrementaldecoder("utf-8")()
    remaining = size
    while remaining:
        block = stream.read(min(remaining, 65536))
        if not block:
            raise ValueError(f"Incomplete Git blob: {path!r}")
        if remaining == size and block.startswith(b"version https://git-lfs.github.com/spec/"):
            raise ValueError(f"Review LFS content before sharing: {path!r}")
        if b"\0" in block:
            raise ValueError(f"Binary data in source: {path!r}")
        remaining -= len(block)
        try:
            decoder.decode(block, final=not remaining)
        except UnicodeDecodeError:
            raise ValueError(f"Expected UTF-8 source: {path!r}") from None


def check_index(root):
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=root).split(b"\0")[:-1]

    # Use only the repository's rules, including when files were force-added.
    # Match Windows casing on Linux CI as well.
    rules = subprocess.check_output(["git", "show", ":.gitignore"], cwd=root).decode("utf8")
    patterns = [f"--exclude={rule}" for rule in rules.splitlines() if rule and not rule.startswith("#")]
    private = git("-c", "core.ignoreCase=true", "ls-files", "-z", "--cached", "--ignored", *patterns)
    if private:
        raise ValueError(f"Local or generated files staged for publication: {private!r}")
    entries = git("ls-files", "--stage", "-z")
    if not entries:
        raise ValueError("No staged source files")
    with subprocess.Popen(["git", "cat-file", "--batch"], cwd=root,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as reader:
        for record in entries:
            info, path = record.split(b"\t", 1)
            mode, oid, stage = info.split()
            if mode not in (b"100644", b"100755") or stage != b"0":
                raise ValueError(f"Expected a regular, resolved file: {path!r}")
            reader.stdin.write(oid + b"\n")
            reader.stdin.flush()
            header = reader.stdout.readline().split()
            if len(header) != 3 or header[:2] != [oid, b"blob"]:
                raise ValueError(f"Unable to read staged file: {path!r}")
            check_blob(reader.stdout, int(header[2]), path)
            if reader.stdout.read(1) != b"\n":
                raise ValueError(f"Missing Git record separator: {path!r}")
    if reader.returncode:
        raise ValueError("Git could not finish reading the index")
    return len(entries)


if __name__ == "__main__":
    try:
        print(f"{check_index(ROOT)} staged source files checked")
    except ValueError as error:
        raise SystemExit(str(error)) from None
