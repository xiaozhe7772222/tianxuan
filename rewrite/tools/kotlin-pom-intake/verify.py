#!/usr/bin/env python3
"""Read-only intake check for four pinned files. Never downloads, extracts or copies."""
import argparse
import contextlib
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import sys

HERE = Path(__file__).resolve().parent
LEDGER = "7d0ad0bfd4d328f04a1b6cf4dd2515a87a636986e0ab7d33006197f82d508fbf"
MISSING = "291d07a0e3a25e10e469e04902f7b97a201944a87cdf1207c830245427685af5"
INDEX = "aba91dcb3b80daa25b7c1d9c5597639d9bf9e5cec8f57d055f99016c8b8818bf"
LAYOUTS = ("flat", "maven", "gradle")
DIRECTORY = os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW | os.O_DIRECTORY


def require(ok):
    if not ok:
        raise ValueError("input refused")


def sha(b):
    return hashlib.sha256(b).hexdigest()


def pinned(path, expected):
    require(path.resolve() == path and path.is_file())
    b = path.read_bytes()
    require(sha(b) == expected)
    return b.decode("utf-8").splitlines()


def canonical(rewrite):
    ledger = pinned(rewrite / "build-evidence/ide-preview-a2a50c6/mirror.sha256.tsv", LEDGER)
    old = pinned(rewrite / "tools/recover-arm64/missing-018.tsv", MISSING)
    current = pinned(rewrite / "tools/gradle-offline-proof/missing-by-coordinate.tsv", INDEX)
    rows = ["gav\tbytes\tsha256\tledgerLine\tmissingLine\tmirrorPath"]
    for r in csv.DictReader(current, delimiter="\t"):
        if r["pomTier"] != "actual-pom":
            continue
        n = int(r["priorPomLine"])
        _, gav, size, digest, rel = old[n - 1].split("\t")
        group, name, version = gav.split(":")
        require(gav == r["coordinate"] and size == r["pomBytes"] and
                group == "org.jetbrains.kotlin" and version == "2.3.20" and
                rel == f"central/org/jetbrains/kotlin/{name}/{version}/{name}-{version}.pom")
        # Compare ledger text only. A historical URL is not a download instruction.
        matches = [(i, s) for i, s in enumerate(ledger, 1) if s.startswith(digest + "\t")]
        require(len(matches) == 1)
        line, text = matches[0]
        require(text == digest + "\t" + size + "\thttps://repo.maven.apache.org/maven2/" + rel[8:])
        rows.append("\t".join((gav, size, digest, str(line), str(n), rel)))
    require(len(rows) == 5)
    return ("\n".join(rows) + "\n").encode("ascii")


def manifest():
    p = HERE / "pins.tsv"
    require(p.is_file() and p.resolve() == p)
    expected = canonical(HERE.parents[1])
    require(p.read_bytes() == expected)
    rows = list(csv.DictReader(expected.decode().splitlines(), delimiter="\t"))
    require(len({r["gav"] for r in rows}) == 4 and sum(int(r["bytes"]) for r in rows) == 21799)
    return rows


def component(s):
    require(s not in ("", ".", "..") and "/" not in s and "\\" not in s and "\x00" not in s)
    return s


@contextlib.contextmanager
def directory(start, parts):
    fd = os.dup(start)
    try:
        for name in parts:
            child = os.open(component(name), DIRECTORY, dir_fd=fd)
            os.close(fd)
            fd = child
        yield fd
    finally:
        os.close(fd)


@contextlib.contextmanager
def offline_root(path):
    # Absolute, canonical POSIX path; reject every symlink component.
    require(path.startswith("/") and len(path) > 1)
    start = os.open("/", DIRECTORY)
    try:
        with directory(start, path[1:].split("/")) as fd:
            yield fd
    finally:
        os.close(start)


def identity(s):
    require(stat.S_ISREG(s.st_mode) and s.st_nlink == 1)
    return (s.st_dev, s.st_ino, s.st_size, s.st_mtime_ns, s.st_ctime_ns)


def check_file(parent, name, n, digest, bucket=None):
    component(name)
    require(0 < n <= 11929)
    before = identity(os.stat(name, dir_fd=parent, follow_symlinks=False))
    require(before[2] == n)
    try:
        fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK, dir_fd=parent)
        try:
            require(identity(os.fstat(fd)) == before)
            data = os.read(fd, n + 1)
            require(len(data) == n and sha(data) == digest and identity(os.fstat(fd)) == before)
            require(identity(os.stat(name, dir_fd=parent, follow_symlinks=False)) == before)
        finally:
            os.close(fd)
    except FileNotFoundError as e:
        raise ValueError("file changed") from e
    if bucket is not None:
        # SHA-1 only disambiguates the Gradle directory; SHA-256 above is always required.
        path_hash = hashlib.sha1(data, usedforsecurity=False).hexdigest()
        require(bucket in (path_hash, path_hash.lstrip("0")))


def match_one(root, layout, row):
    group, artifact, version = row["gav"].split(":")
    path = row["mirrorPath"].split("/")
    expected = (path[-1], int(row["bytes"]), row["sha256"])
    if layout == "flat":
        check_file(root, *expected)
    elif layout == "maven":
        with directory(root, path[1:-1]) as fd:
            check_file(fd, *expected)
    else:
        require(layout == "gradle")
        with directory(root, (group, artifact, version)) as fd:
            hits = 0
            with os.scandir(fd) as buckets:
                for i, entry in enumerate(buckets):
                    require(i < 64 and re.fullmatch("[0-9a-f]{1,40}", entry.name))
                    with directory(fd, [entry.name]) as child:
                        try:
                            check_file(child, *expected, bucket=entry.name)
                            hits += 1
                        except FileNotFoundError:
                            pass  # A JAR or module hash directory is not a POM.
            if not hits:
                raise FileNotFoundError
            require(hits == 1)


def inspect(rows, root, layout):
    result = {}
    for row in rows:
        try:
            match_one(root, layout, row)
            state = "matched"
        except FileNotFoundError:
            state = "missing"
        except (OSError, ValueError):
            state = "rejected"
        result[row["gav"]] = state
    status = 2 if "rejected" in result.values() else 1 if "missing" in result.values() else 0
    return result, status


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--layout", choices=LAYOUTS)
    cli.add_argument("--cache", help="trusted existing offline cache root, absolute Linux path")
    args = cli.parse_args()
    try:
        rows = manifest()
        if args.cache is None and args.layout is None:
            print(json.dumps(dict(result="manifest-only", pinnedPoms=len(rows), checkedCache=False)))
            return 0
        require(args.cache is not None and args.layout in LAYOUTS)
        with offline_root(args.cache) as fd:
            checked, code = inspect(rows, fd, args.layout)
        print(json.dumps(dict(files=checked, allFourMatched=code == 0, copied=False, graphResolved=False)))
        return code
    except (ValueError, OSError):
        print("Rejected inputs or inaccessible cache root.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
