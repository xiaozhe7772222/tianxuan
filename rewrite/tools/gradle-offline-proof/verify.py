#!/usr/bin/env python3
"""Recheck the two recorded offline failures. Does not execute Gradle, install or download."""
import argparse
import collections
import csv
import hashlib
import json
import re
import xml.etree.ElementTree as ET
from pathlib import Path as P

HERE = P(__file__).resolve().parent
REPOS = ("google", "central", "plugin", "flutter")
GAV = r"[A-Za-z0-9_.-]+:[A-Za-z0-9_.-]+:[A-Za-z0-9_.-]+"
PHASES = ("included-markers", "app-markers", "flutter-implementation", "flutter-compile")
GROUPS = ("actual-pom", "probe-only-pom", "probe-parent-no-locations", "same-coordinate-other", "different-version", "unproven")
EDGE_HEADER = "probe\tfrom\trequested\tattempted\tunresolvedMetadata\tmissingPom\tlocationsReported"
INDEX_HEADER = "coordinate\tpomTier\tpomBytes\tpriorPomLine\tpriorModuleLine\tpriorJarLine\tpriorFixturesLine\totherTier\tprobeGroups"
PIN = "291d07a0e3a25e10e469e04902f7b97a201944a87cdf1207c830245427685af5"


def check(ok, msg):
    if not ok:
        raise ValueError(msg)


def sha(b):
    return hashlib.sha256(b).hexdigest()


def fixed(p, pin):
    check(p.is_file() and p.resolve() == p.absolute(), "not a regular input")
    b = p.read_bytes()
    check(sha(b) == pin, "unexpected input digest")
    return b


def pom(gav):
    check(re.fullmatch(GAV, gav), "coordinate")
    org, name, v = gav.split(":")
    return f"{org.replace('.', '/')}/{name}/{v}/{name}-{v}.pom"


def local_urls(gav):
    return ["file:<MIRROR>/" + k + "/" + pom(gav) for k in REPOS]


def project_excerpt(raw):
    lines = raw.splitlines()
    check(lines[0] == "TX-NET distinct=1 interfaces=lo" and lines[-1].startswith("BUILD FAILED in "), "run markers")
    part = [v for v in lines if v.startswith("TX-")] + [""]
    part += lines[lines.index("* Where:"):lines.index("* Try:")] + [lines[-1]]
    text = "\n".join(part) + "\n"
    work = re.search(r"Settings file '(.+)/src/tablet_app/android/settings\.gradle\.kts'", text)[1]
    mirror = re.search(r" - file:(.+)/google/org/jetbrains/kotlin/", text)[1]
    return text.replace(work, "<WORK>").replace(mirror, "<MIRROR>")


def project_failures(text):
    check(text.startswith("TX-NET distinct=1 interfaces=lo\n") and text.count("TX-GRADLE 9.5.0 offline=true workers=1\n") == 2,
          "network and wrapper markers")
    for k in ("android", "gradle"):
        check(f"TX-SETTINGS {k} verified-repositories=google,central,plugin,flutter\n" in text, "settings")
    for marker in ("Settings file '<WORK>/src/tablet_app/android/settings.gradle.kts' line: 20",
                   "Error resolving plugin [id: 'dev.flutter.flutter-plugin-loader', version: '1.0.0']",
                   "A problem occurred configuring project ':gradle'.",
                   "Could not resolve all artifacts for configuration 'classpath'.",
                   "Could not parse POM <MIRROR>/central/" + pom("org.jetbrains.kotlin:kotlin-gradle-plugin-api:2.3.20"),
                   "There is 1 more failure with an identical cause.", "BUILD FAILED in "):
        check(marker in text, "failure location")
    lines = text.splitlines()
    found = []
    for i, s in enumerate(lines):
        m = re.search(r"> Could not find (" + GAV + r")\.$", s)
        if m:
            check(lines[i+1].strip() == "Searched in the following locations:", "missing location header")
            check([x.strip() for x in lines[i+2:i+6]] == ["- " + u for u in local_urls(m[1])], "local POM paths")
            found.append(m[1])
    required = ["org.jetbrains.kotlin:" + n + ":2.3.20" for n in (
        "kotlin-stdlib", "kotlin-gradle-plugin", "kotlin-gradle-plugin", "kotlin-gradle-plugins-bom", "kotlin-sam-with-receiver")]
    check(found == required and text.count(" - file:") == 20, "actual missing coordinates")
    return set(found)


def terminal(causes):
    last = causes[-1]
    lines = last["message"].splitlines()
    gav = re.fullmatch(r"Could not find (" + GAV + r")\.", lines[0])[1]
    if "Required by:" in lines:
        lines = lines[:lines.index("Required by:")]
    shown = len(lines) > 1
    check(last["type"] == "ModuleVersionNotFoundException" and
          (not shown or (lines[1] == "Searched in the following locations:" and
                         [s.strip() for s in lines[2:]] == ["- " + u for u in local_urls(gav)])), "diagnostic POM")
    metadata = []
    for cause in causes[:-1]:
        kind, text = cause["type"], cause["message"].splitlines()[0]
        if kind == "MetaDataParseException":
            check(text.startswith("Could not parse POM <MIRROR>/"), "unexpected parent metadata")
            metadata.append(text.split("<MIRROR>/", 1)[1])
        else:
            check(kind == "ModuleVersionResolveException", "unexpected non-terminal exception")
    return gav, metadata, shown


def probe_excerpt(raw):
    check(raw.startswith("TX-NET distinct=1 interfaces=lo\n") and "TX-GRADLE 9.5.0 offline=true workers=1" in raw
          and "Offline dependency diagnostics incomplete (not an application build)" in raw, "diagnostic exit")
    rows, trace = [], {}
    for s in raw.splitlines():
        if not s.startswith("TX-WALK "):
            continue
        d = json.loads(s[8:])
        label = d["label"]
        check(label not in trace and label in PHASES, "unexpected group")
        leaves = set()
        for edge in d["reportedEdges"]:
            gav, parents, shown = terminal(edge["causes"])
            leaves.add(gav)
            rows.append("\t".join([label, " > ".join(edge["from"]), edge["requested"], edge["attempted"],
                                   " > ".join(parents), gav, "4" if shown else "omitted"]))
        check(leaves == {terminal(chain)[0] for chain in d["artifactFailures"]}, "two APIs disagree")
        trace[label] = dict(roots=d["roots"], edges=len(d["reportedEdges"]), affectedGavs=len(leaves),
                            artifactFailures=len(d["artifactFailures"]), availableArtifacts=len(d["availableArtifacts"]),
                            reachedComponents=d["resolvedComponents"])
    check(set(trace) == set(PHASES), "incomplete probe")
    return EDGE_HEADER + "\n" + "\n".join(sorted(rows)) + "\n", trace


def classify(text, edges, old, trace):
    actual = project_failures(text)
    rows = edges.splitlines()
    check(rows[0] == EDGE_HEADER and len(set(rows)) == len(rows) == 71, "edge count/duplicates")
    observed = collections.defaultdict(set)
    changed = set()
    counts = collections.Counter()
    known, searched = set(), set()
    for row in rows[1:]:
        label, via, requested, attempted, metadata, terminal_gav, shown = row.split("\t")
        check(label in PHASES and re.fullmatch(GAV, terminal_gav) and re.fullmatch(GAV, attempted), "invalid edge")
        origins = via.split(" > ") if via else [requested]
        check(origins[0] in trace[label]["roots"], "not from a declared root")
        if metadata:
            for item in metadata.split(" > "):
                check(not item.startswith("/") and ".." not in item.split("/") and item.endswith(".pom")
                      and item.split("/")[0] in REPOS, "POM chain")
                known.add(item)
        else:
            check(attempted == terminal_gav, "missing parent metadata trace")
        check(requested.rsplit(":", 1)[0] == attempted.rsplit(":", 1)[0], "request not for this component")
        if requested != attempted:
            changed.add(requested)
        check(shown in ("4", "omitted"), "unexpected search marker")
        if shown == "4":
            searched.add(terminal_gav)
        observed[terminal_gav].add(label)
        counts[label] += 1
    check({k: sum(k in v for v in observed.values()) for k in PHASES} ==
          {k: data["affectedGavs"] for k, data in trace.items()}, "group coordinate count")
    check(dict(counts) == {label:data["edges"] for label,data in trace.items()}, "group count")
    check({k for k,v in observed.items() if "included-markers" in v} == actual, "included-build diagnostic mismatch")
    check(len(observed) == 24 and set(observed) - searched == {"org.sonatype.oss:oss-parent:9"},
          "expected 23 named search locations and one terminal without locations")
    snapshot = list(csv.DictReader(old.splitlines(), delimiter="\t"))
    items = collections.defaultdict(dict)
    totals = {group: {"files":0, "bytes":0} for group in GROUPS}
    for i, item in enumerate(snapshot, 2):
        gav, path = item["coordinate"], item["path"]
        suffix = "fixtures" if path.endswith("-test-fixtures.jar") else path.rsplit(".", 1)[-1]
        check(suffix in ("jar","pom","module","fixtures") and suffix not in items[gav] and path not in known, "ledger collision")
        if suffix == "pom":
            check(path == "central/" + pom(gav), "wrong position")
        if gav in observed:
            if suffix != "pom":
                tier = "same-coordinate-other"
            else:
                tier = "actual-pom" if gav in actual else ("probe-only-pom" if gav in searched else "probe-parent-no-locations")
        elif item["scope"] != "unproven":
            check(gav in changed, "unexpected static dependency")
            tier = "different-version"
        else:
            tier = "unproven"
        totals[tier]["files"] += 1
        totals[tier]["bytes"] += int(item["bytes"])
        items[gav][suffix] = (tier, str(i), item["bytes"])
    check(len(snapshot) == 374 and len(items) == 167 and set(observed) <= items.keys(), "historical scope")
    check([t["files"] for t in totals.values()] == [4,19,1,26,6,318]
          and sum(t["bytes"] for t in totals.values()) == 196779469, "bucket totals")
    index = [INDEX_HEADER]
    for gav, parts in sorted(items.items()):
        tier, line, size = parts["pom"]
        others = {data[0] for k,data in parts.items() if k != "pom"}
        check(len(others) <= 1, "mixed other tiers")
        index.append("\t".join([gav, tier, size, line, parts.get("module", ("",""))[1],
                     parts.get("jar", ("",""))[1], parts.get("fixtures", ("",""))[1], next(iter(others),""), ",".join(sorted(observed.get(gav, []))) or "-"]))
    return "\n".join(index) + "\n", totals


FILES = {"README.zh-CN.md", "verify.py", "test_verify.py", "actual-configuration.txt",
         "diagnostic-edges.tsv", "missing-by-coordinate.tsv", "evidence.json", "verified.init.gradle",
         "resolver/settings.gradle", "resolver/build.gradle"}
ANNOTATIONS = {
    "org.jetbrains.kotlin:kotlin-gradle-plugin-api:2.3.20":
        ("01d552213491c853d56f87eb74813038df9ee1d85e9086aa37bd0663b2496f88", 6411),
    "com.google.guava:guava-parent:26.0-android":
        ("f8698ab46ca996ce889c1afc8ca4f25eb8ac6b034dc898d4583742360016cc04", 10180),
}


def validate_poms(ledger, mirror):
    for gav, (pin, n) in ANNOTATIONS.items():
        line = f"{pin}\t{n}\thttps://repo.maven.apache.org/maven2/{pom(gav)}"
        check(line in ledger.splitlines(), "known POM not pinned")
        if not mirror:
            continue
        data = fixed(mirror / "central" / pom(gav), pin)
        root = ET.fromstring(data)
        ns = {"": "http://maven.apache.org/POM/4.0.0"}
        if gav.startswith("org.jetbrains.kotlin:"):
            node = root.find("dependencyManagement/dependencies/dependency", ns)
            keys = ("groupId", "artifactId", "version", "type", "scope")
            expected = ["org.jetbrains.kotlin", "kotlin-gradle-plugins-bom", "2.3.20", "pom", "import"]
        else:
            node = root.find("parent", ns)
            keys = ("groupId", "artifactId", "version")
            expected = ["org.sonatype.oss", "oss-parent", "9"]
        check(node is not None and [node.findtext(k, namespaces=ns) for k in keys] == expected, "POM relationship")


def validate_manifest(here):
    found = set()
    for row in (here / "FILES.sha256").read_text().splitlines():
        h, name = row.split("  ", 1)
        check(name in FILES and name not in found, "filename")
        fixed(here / name, h)
        found.add(name)
    check(found == FILES, "incomplete file list")


def validate_claims(d):
    check(d["schema"] == "tianxuan.offline-gradle-resolution.v1" and
          d["commit"] == "ac9883508685717e4e490009c24c1fcad10776c1" and d["version"] == "0.1.10+11" and
          d["requestedTask"] == [":app:dependencies", "--configuration", "releaseRuntimeClasspath"],
          "wrong application")
    check(d["network"] == "loopback-only" and d["offline"] is True and d["freshGradleHomes"] is True and
          d["java"] == "Temurin 21.0.13.1+2" and d["gradle"] == "9.5.0" and
          d["verifiedMirrorFiles"] == 721 and d["mirrorLedgerCount"] == 1095 and
          d["missingSnapshotSha256"] == PIN, "wrong inputs")
    check(d["rootConfigurationFailed"] is True and d["applicationRuntimeGraphReached"] is False and
          d["allGradleExitCodes"] == 1 and d["requiredFileCount"] is None and d["apk"] is None and
          d["signingStarted"] is False and d["deviceVerified"] is False, "overstated result")
    check(set(d["privateLogSha256"]) == {"actual-1", "actual-2", "metadata-1", "metadata-2"} and
          all(re.fullmatch("[0-9a-f]{64}", h) for h in d["privateLogSha256"].values()), "private log pins")
    check(set(d["groups"]) == set(PHASES) and
          [d["groups"][k]["edges"] for k in PHASES] == [6, 56, 2, 6], "probe labels")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--rewrite", type=P, default=HERE.parents[1])
    cli.add_argument("--raw", type=P, help="optional original private run directory, never publish")
    cli.add_argument("--mirror", type=P, help="optional local mirror; inspect two already pinned POMs")
    args = cli.parse_args()
    root = args.rewrite.resolve()
    old = fixed(root / "tools/recover-arm64/missing-018.tsv", PIN).decode()
    fixed(root / "build-attempts/ide-preview-ac98835/RECEIPTS.sha256",
          "c5d456a1643cfb8709ea70dc4c65115926e1a718bbab213075db421541d87b13")
    ledger = fixed(root / "build-evidence/ide-preview-a2a50c6/mirror.sha256.tsv",
                   "7d0ad0bfd4d328f04a1b6cf4dd2515a87a636986e0ab7d33006197f82d508fbf")
    validate_poms(ledger.decode(), args.mirror.resolve() if args.mirror else None)
    validate_manifest(HERE)
    d = json.loads((HERE / "evidence.json").read_bytes())
    validate_claims(d)
    actual = (HERE / "actual-configuration.txt").read_text()
    edges = (HERE / "diagnostic-edges.tsv").read_text()
    index, tiers = classify(actual, edges, old, d["groups"])
    check(index == (HERE / "missing-by-coordinate.tsv").read_text() and tiers == d["tiers"], "frozen summary")
    if args.raw:
        logs = {}
        for key, pin in d["privateLogSha256"].items():
            check(key in {"actual-1", "actual-2", "metadata-1", "metadata-2"}, "unexpected raw key")
            folder = args.raw.resolve() / key
            check((folder / "exit.txt").read_bytes() == b"1\n", "exit changed")
            logs[key] = fixed(folder / "gradle.log", pin).decode()
        check(project_excerpt(logs["actual-2"]) == actual and
              probe_excerpt(logs["metadata-2"]) == (edges, d["groups"]), "raw transcript mismatch")
    print(json.dumps(dict(status="failure-evidence-only", originalLogsCompared=bool(args.raw),
                          pinnedPomContentsCompared=bool(args.mirror), tiers=tiers,
                          applicationRuntimeGraphReached=False, apk=None)))


if __name__ == "__main__":
    main()
