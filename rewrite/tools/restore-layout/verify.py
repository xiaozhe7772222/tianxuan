#!/usr/bin/env python3
"""Read-only 01c9836 restore audit. Never extract, execute SDK tools or fetch packages."""
import argparse
import csv
import hashlib
import io
import json
import os
import re
import stat
import struct
import sys
import tarfile
import types
import zipfile
from pathlib import Path as P
from urllib.parse import quote

HERE = P(__file__).resolve().parent
LIB = HERE.parent / "recover-arm64"
CK = "5a96bb20e484454a9b29b34b85e4c4df4094017abecd0e9eee837e1c3f5202fb"
MAP = "6e666b86f13fe1b779c064c43b30feba54d90af0a0eff726d271b5e416d3dc78"
CONFIG = "packages/flutter_tools/.dart_tool/package_config.json"


def need(ok, why):
    if not ok:
        raise ValueError(why)


def core():
    # Never execute a local pyc or unpinned helper.
    path = LIB / "offline.py"
    need(path.resolve() == path and path.is_file(), "missing frozen recover-arm64")
    data = path.read_bytes()
    need(hashlib.sha256(data).hexdigest() == "0d497bfc2a53f8d7c2dbcbc5d41f953b4cb0ab7e4689e3cd93666dca97269c29",
         "unexpected recover-arm64 revision")
    mod = types.ModuleType("offline")
    mod.__file__ = str(path)
    exec(compile(data, str(path), "exec"), mod.__dict__)
    return mod


try:
    r = core()
except (OSError, ValueError) as err:
    raise SystemExit("STOP: " + str(err))


def clean(name):
    need(name and not name.startswith("/") and "\\" not in name and
         not any(s in ("", ".", "..") for s in name.split("/")), "unsafe member")
    return name


def checked(p, pin):
    need(r.digest(p) == pin, "digest differs: " + p.name)
    return p


def capsule_members(t, expected, sums, elf):
    # Only accept precisely the original directory closure, eleven files and two metadata records.
    directories = {str(d) for p in expected for d in P(p).parents}
    seen = set()
    size = 0
    for m in t:
        name = "." if m.name == "." else clean(m.name.removeprefix("./"))
        need(name not in seen, "duplicate record")
        seen.add(name)
        if name in directories:
            need(m.isdir() and m.size == 0, "directory changed")
            continue
        need(name in expected or name in ("README.txt", "SHA256SUMS"), "extra payload")
        need(m.type in (tarfile.REGTYPE, tarfile.AREGTYPE) and not m.sparse and
             0 < m.size <= 7270496, "not a plain file")
        data = t.extractfile(m).read()
        need(len(data) == m.size, "short read")
        if name == "SHA256SUMS":
            need(data == sums, "embedded manifest differs")
        elif name == "README.txt":
            need(r.COMMIT.encode() in data and b"Not an APK" in data, "wrong scope")
        else:
            need(r.sha(data) == expected[name], "staging bytes differ")
            size += len(data)
            if name in elf:
                need(len(data) == elf[name]["bytes"] and r.verify_elf(data) == elf[name]["loadAlignments"],
                     "ELF does not match the unpackaged evidence")
    need(seen == directories | set(expected) | {"README.txt", "SHA256SUMS"}, "missing member")
    return size


def capsule(path, root):
    ev = root / r.EVIDENCE
    checked(ev / "RECEIPTS.sha256", r.PIN)
    pins = r.rows(ev / "RECEIPTS.sha256")
    stage = checked(ev / "staged-inputs.sha256", pins["staged-inputs.sha256"])
    attempt = json.loads(checked(ev / "attempt.json", pins["attempt.json"]).read_bytes())
    elf = {v["path"]: v for v in attempt["unpackagedElf64Aarch64"].values()}
    need(path and path.stat().st_size == 3559587, "need the original 3559587-byte checkpoint")
    # Reuse exactly the bytes checked, with no extraction or trust in embedded checksums alone.
    need(path.resolve() == path and path.is_file(), "linked checkpoint")
    data = path.read_bytes()
    need(r.sha(data) == CK, "wrong checkpoint")
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as t:
        size = capsule_members(t, r.rows(stage), stage.read_bytes(), elf)
    return dict(sha256=CK, archiveBytes=len(data), stagedBytes=size, stagedFiles=11,
                flutterAssets=8, unpackagedLibraries=2, buildIdFiles=1,
                containsEngine=False, containsSdk=False, containsTestLogs=False)


def hosted(lock, count):
    # Narrow parser for the two already hash-pinned Pub lockfiles, NOT a general YAML loader.
    matches = re.findall(
        r'^  (\w+):\n    dependency: [^\n]+\n    description:\n      name: \1\n'
        r'      sha256: "?([0-9a-f]{64})"?\n      url: "https://pub.dev"\n'
        r'    source: hosted\n    version: "([0-9A-Za-z.+-]+)"$', lock, re.M)
    rows = {name: (name + "-" + version, h) for name, h, version in matches}
    need(len(rows) == len(matches) == count == lock.count("    source: hosted"), "unrecognized lockfile")
    return rows


def as_uri(path):
    # Dart emits literal + in build metadata, e.g. multicast_dns-0.3.3+1.
    return "file://" + quote(str(path), safe="/+")


def check_config(data, flutter, pub, tool):
    need(data["configVersion"] == 2 and data["generatorVersion"] == "3.14.3"
         and data["flutterVersion"] == "3.50.3" and data["flutterRoot"] == as_uri(flutter)
         and data["pubCache"] == as_uri(pub), "stale Flutter/Pub roots; rebind offline first")
    roots = {name: as_uri(pub / "hosted/pub.dev" / p) for name, (p, _) in tool.items()}
    roots["flutter_tools"] = "../"
    for suffix in ("core", "extension", "extension_linux_prototype"):
        name = "flutter_tools_" + suffix
        roots[name] = "../packages/" + name
    got = {p["name"]: p["rootUri"] for p in data["packages"]}
    need(len(got) == len(data["packages"]) and got == roots and
         all(p["packageUri"] == "lib/" for p in data["packages"]), "Flutter tool package binding")
    normalized = dict(data, flutterRoot="$FLUTTER", pubCache="$PUB")
    normalized["packages"] = [dict(p, rootUri=p["rootUri"].replace(as_uri(pub), "$PUB"))
                              for p in data["packages"]]
    canonical = json.dumps(normalized, sort_keys=True, separators=(",", ":")).encode()
    need(r.sha(canonical) == "e49950098c2c1cec95c9fa8a7b5295f592d055848ab4b5704f4596789fa4bcad",
         "normalized tool package configuration changed")


def check_pub(t, src, attempt):
    fl, pub = t["flutter"], t["pub"]
    app = checked(src / "src/tablet_app/pubspec.lock", attempt["lockSha256"]["tablet_app/pubspec.lock"])
    tool = checked(fl / "packages/flutter_tools/pubspec.lock", r.INDEX["flutterToolLockSha256"])
    a, b = hosted(app.read_text(), 27), hosted(tool.read_text(), 101)
    config = fl / CONFIG
    need(config.resolve() == config and config.is_file(), "missing package configuration")
    check_config(json.loads(config.read_bytes()), fl, pub, b)
    packages = {}
    for name, pin in [*a.values(), *b.values()]:
        need(packages.setdefault(name, pin) == pin, "inconsistent Pub pin")
    need(len(packages) == 113, "Pub overlap")
    count = 0
    for name, pin in sorted(packages.items()):
        tar = checked(t["archives"] / "pub" / (name + ".tar.gz"), pin)
        marker = pub / "hosted-hashes/pub.dev" / (name + ".sha256")
        need(marker.resolve() == marker and marker.is_file() and marker.read_text().strip() == pin,
             "cached Pub hash: " + name)
        directory = pub / "hosted/pub.dev" / name
        need(directory.resolve() == directory and directory.is_dir(), "missing Pub directory: " + name)
        seen = set()
        with tarfile.open(tar, "r:gz") as package:
            for m in package:
                if m.isdir():
                    continue
                rel = clean(m.name.removeprefix("./"))
                need(m.isfile() and rel not in seen, "unexpected Pub archive member")
                seen.add(rel)
                with package.extractfile(m) as stream:
                    checked(directory / rel, hashlib.file_digest(stream, "sha256").hexdigest())
        actual = {str(p.relative_to(directory)) for p in directory.rglob("*") if p.is_symlink() or not p.is_dir()}
        need(actual == seen, "unexpected files in Pub package " + name)
        count += len(seen)
    return dict(appHosted=27, toolHosted=101, shared=15, hostedArchives=len(packages),
                toolConfigBindings=105, expandedFiles=count)


def compare_archive(archive, prefix, root, alias):
    need(root.resolve() == root and root.is_dir(), "missing or linked install directory: " + alias)
    regular, links = set(), set()

    def compare(name, mode, target, open_member):
        rel = clean(name.removeprefix(prefix))
        need(name.startswith(prefix) and rel not in regular and rel not in links, "prefix or duplicate")
        path = root / rel
        if target is not None:
            need(path.parent.resolve() == path.parent and path.is_symlink() and os.readlink(path) == target
                 and not P(target).is_absolute() and path.resolve(strict=True).is_relative_to(root), "link: " + rel)
            links.add(rel)
        else:
            with open_member() as stream:
                checked(path, hashlib.file_digest(stream, "sha256").hexdigest())
            need(bool(mode & 0o111) == bool(path.stat().st_mode & 0o111), "executable bit: " + rel)
            regular.add(rel)

    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as z:
            for m in z.infolist():
                if m.is_dir():
                    continue
                mode = m.external_attr >> 16
                target = z.read(m).decode() if stat.S_ISLNK(mode) else None
                compare(m.filename, mode, target, lambda: z.open(m))
    else:
        manifest = None
        with tarfile.open(archive, "r:*") as t:
            for m in t:
                if m.isdir():
                    continue
                if alias == "rust":
                    if not m.name.startswith(prefix):
                        continue  # not the component payload
                    if m.name == prefix + "manifest.in":
                        need(manifest is None and m.isfile(), "Rust component manifest")
                        manifest = t.extractfile(m).read().decode().splitlines()
                        continue
                if alias == "flutter" and (m.name.startswith(prefix + ".git/") or m.name == prefix + CONFIG):
                    continue  # no Git state; config is bound separately to the new absolute roots
                need(m.isfile() or m.issym(), "unexpected tar member")
                compare(m.name, m.mode, m.linkname if m.issym() else None, lambda: t.extractfile(m))
        if alias == "rust":
            need(manifest is not None and sorted(manifest) == sorted("file:" + k for k in regular),
                 "incomplete Rust component")
    return len(regular), len(links)


def installed(t, src, root, ev):
    r.check_sdk(t, ev, "sdk")
    evidence = root / r.EVIDENCE
    need(r.xml_report(t, ev[0], t["android"]) == json.loads((evidence / "xml-report.json").read_bytes()),
         "SDK field checks")
    pub = check_pub(t, src, json.loads((evidence / "attempt.json").read_bytes()))
    table = checked(HERE / "install-map.tsv", MAP)
    rows = list(csv.DictReader(table.read_text().splitlines(), delimiter="\t"))
    need(len(rows) == 12 and {x["archive"] for x in rows} ==
         set(r.INDEX["archiveSha256"]) | set(r.INDEX["recoveryArchiveSha256"]), "archive list")
    files = links = 0
    for m in rows:
        prefix = "" if m["prefix"] == "." else m["prefix"]
        f, k = compare_archive(t["archives"] / m["archive"], prefix,
                               t[m["alias"]] / m["directory"], m["alias"])
        need((f, k) == (int(m["files"]), int(m["links"])), "count: " + m["archive"])
        files += f
        links += k
    return dict(toolArchives=len(rows), regularPayloadFiles=files, symbolicLinks=links,
                rustComponentManifests=4, sdkMetadataOriginal=12, sdkMetadataReproduced=3, pub=pub)


def comparison(old, now):
    def collect(rows):
        result = {x["path"]: x for x in rows}
        need(len(rows) == len(result), "duplicate mirror item")
        return result
    before = collect(old)
    after = collect(now)
    shared = before.keys() & after.keys()
    need(all(before[k] == after[k] for k in shared), "metadata drift in retained missing set")
    gained = sorted(before.keys() - after.keys())
    lost = sorted(after.keys() - before.keys())
    return dict(previouslyMissing=len(before), stillMissing=len(shared), recovered=gained,
                newlyMissing=lost, sameMissingSet=not (gained or lost))


def boundary(t, src, root, ev):
    report = r.audit_mirror(src, t, ev)
    snap = checked(LIB / "missing-018.tsv", "291d07a0e3a25e10e469e04902f7b97a201944a87cdf1207c830245427685af5")
    old = list(csv.DictReader(snap.read_text().splitlines(), delimiter="\t"))
    for row in old:
        row["bytes"] = int(row["bytes"])
    change = comparison(old, report["missing"])
    # Bind the ten archived reuse claims to both the public Gradle zip and their original mirror paths.
    records = (root / r.EVIDENCE / "maven-reuse.tsv").read_text().splitlines()[1:]
    name = "gradle-9.5.0-bin.zip"
    zip_path = checked(t["archives"] / name, r.INDEX["archiveSha256"][name])
    reused = set()
    with zipfile.ZipFile(zip_path) as z:
        for line in records:
            member, dest, size, pin, prior, staged = line.split("\t")
            data = z.read(member)
            need(dest.startswith("central/") and dest not in reused and len(data) == int(size)
                 and r.sha(data) == pin == prior == staged, "archive reuse mismatch")
            if dest not in change["newlyMissing"]:
                checked(t["maven"] / clean(dest), pin)
            reused.add(dest)
    need(len(reused) == 10, "ten public archive pins expected")
    return dict(**change, verified=report["verified"], missingCount=report["missingCount"],
                missingBytes=report["missingBytes"], groups=report["groups"], gradleArchiveMatches=len(reused),
                verifiedReusedFiles=len(reused - set(change["newlyMissing"])),
                resolvedGraph=False, requiredFileCount=None)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("action", choices=["capsule", "installed", "boundary", "all"])
    cli.add_argument("--rewrite", type=P, default=HERE.parents[1])
    for name in ("checkpoint", "source", "sdk", "layout"):
        cli.add_argument("--" + name, type=P)
    a = cli.parse_args()
    root = a.rewrite.resolve()
    result = dict(schema="tianxuan.offline-restore-map.v1", commit=r.COMMIT,
                  testsRerun=False, gradleStarted=False, apk=None, signerVerified=False, deviceVerified=False)
    if a.action in ("capsule", "all"):
        need(a.checkpoint, "--checkpoint required")
        result["capsule"] = capsule(a.checkpoint.absolute(), root)
    if a.action != "capsule":
        need(a.sdk and a.source, "--sdk and --source required")
        checked(LIB / "layout.json", "26965c35cdf75ef8e401d4d8d1936641f36fa7f60a5e28393390e2c82c3b6f63")
        t = r.layout(a.sdk, a.layout)
        ev = r.receipts(root)
        src = a.source.resolve()
        if a.action in ("boundary", "all"):
            result["boundary"] = boundary(t, src, root, ev)
        if a.action in ("installed", "all"):
            if a.action == "installed":
                r.check_source(src)
            result["installed"] = installed(t, src, root, ev)
    print(json.dumps(result, ensure_ascii=False, sort_keys=True, indent=2))
    return 0 if result.get("boundary", {}).get("sameMissingSet", True) else 2


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, TypeError, RuntimeError, KeyError, IndexError, AttributeError,
            struct.error, tarfile.TarError, zipfile.BadZipFile, r.ET.ParseError) as e:
        print("STOP:", e, file=sys.stderr)
        sys.exit(1)
