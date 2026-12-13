#!/usr/bin/env python3
"""Fixed 01c9836 replay. Linux/Python >=3.11, stdlib. No downloader or key creation."""
import argparse, collections, hashlib, json, os, re, shutil, struct
import xml.etree.ElementTree as ET
import subprocess as sp
import sys, tempfile, zipfile
from pathlib import Path as P

HERE = P(__file__).resolve().parent
COMMIT = "01c9836255dc7016536610d9461b1493531b4196"
PREV = "9e0f7c037ecdee726c5772633c7560a9eeb26db1"
UI = "cdd776d21f83f690ca1fb53348407b2c21dc802f"
APP = "b124a5e4edc4087cf4c309ad48b5c3b2664bdcaa"
FL = "flutter/tianxuan_flutter_ui"
ROOTS = [FL, "tablet_app", "rust/agent-core", "rust/android-bridge"]
SRC = "82c7926ceb07f552d7a03c5392a8aafe93e415346d15b26c3f670c8f1f1ed1c3"
CHECK = "49ff88d5ade1159dfb784bc6bec2aa8826ed084d8e68bf3b11e37ac58ec46da9"
CERT = "82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250"
BASE = "5499c69268a147d1e357f483eafa890fc7fc911a9b044c6732c4045f7f259aa2"
ABI = "arm64-v8a"
JNI = "tablet_app/android/app/src/main/jniLibs/arm64-v8a/libtianxuan_android_bridge.so"
NDK = "android-sdk/ndk/30.0.15729638/toolchains/llvm/prebuilt/linux-x86_64/bin"
BT = "android-sdk/build-tools/37.0.0"
sha = lambda data: hashlib.sha256(data).hexdigest()
blob = lambda data: hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()
compact = lambda obj: (json.dumps(obj, separators=(",", ":")) + "\n").encode()

def need(ok, why):
    if not ok:
        raise ValueError(why)

def digest(p):
    need(p.resolve() == p.absolute() and p.is_file(), "non-regular or linked input: " + str(p))
    with p.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def rows(p):
    out = {}
    for row in p.read_text().splitlines():
        h, name = row.split("  ", 1)
        need(re.fullmatch("[a-f0-9]{64}", h) and name not in out and
             not P(name).is_absolute() and ".." not in name.split("/") and str(P(name)) == name, "invalid ledger")
        out[name] = h
    return out

def ledger(d):
    return "".join(h + "  " + k + "\n" for k, h in sorted(d.items())).encode()

def files(d, expected):
    for name, h in expected.items():
        need(digest(d / name) == h, "different bytes: " + name)

def fresh(path):
    p = path.absolute()
    need(p.resolve() == p and not p.exists() and not p.is_symlink(), "new output directory required")
    p.mkdir(mode=0o700)
    return p

def source(repo, objects, dest):
    """Reads locally present trees and blobs only. No Git filters, checkout or hooks."""
    def git(path, *args):
        return sp.check_output(["git", "--no-lazy-fetch", "--no-replace-objects", "--no-optional-locks",
                                "-c", "protocol.allow=never", "-c", "core.hooksPath=/dev/null",
                                "-c", "core.fsmonitor=false", "-C", path, *args], env={
            "PATH": "/usr/local/bin:/usr/bin:/bin", "GIT_NO_LAZY_FETCH": "1", "GIT_ALLOW_PROTOCOL": "none",
            "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_NOSYSTEM": "1", "GIT_TERMINAL_PROMPT": "0"})
    def tree(rev, keys, expect=None):
        raw = git(repo, "ls-tree", "-rz", "--full-tree", rev, "--", *keys)
        if expect:
            need(sha(raw) == expect, "tree digest")
        items = {}
        for s in raw.decode().split("\0")[:-1]:
            mode, oid, name = re.fullmatch(r"(100644|100755) blob ([a-f0-9]{40})\t([A-Za-z0-9_./-]+)", s).groups()
            need(name not in items and any(name.startswith(k + "/") for k in keys)
                 and all(x not in ("", ".", "..") for x in name.split("/")), "tree paths")
            items[name] = (mode, oid)
        return items
    need(git(repo, "show", "-s", "--format=%P", COMMIT).decode().split() == [PREV, UI], "parents")
    now = tree(COMMIT, ROOTS, "6bf82bdf670b5e567371cdf69011525a140df9ca1c177119afbad366c1f26661")
    old = tree(PREV, ROOTS, "6b2ffc586f4dfc578a2e13f1207d6574e429ea034b249ace56a37843623b7ff6")
    need(len(now) == 146 and len(old) == 143 and old.keys() <= now.keys(), "tree size")
    for rev, keys in [(UI, [FL]), (APP, ["tablet_app/lib", "tablet_app/test", "tablet_app/diagnostics"])]:
        need(tree(rev, keys) == {k: v for k, v in now.items() if any(k.startswith(x + "/") for x in keys)},
             "reviewed subtree mismatch")
    changed = sorted(k for k in now if now[k] != old.get(k))
    ui = [k for k in changed if k.startswith(FL + "/")]
    note = "tablet_app/PREVIEW_0.1.8.zh-CN.md"
    need(len(ui) == 6 and changed == ui + [note, "tablet_app/pubspec.yaml"], "changed files")
    data = {k: git(objects or repo, "cat-file", "blob", v[1]) for k, v in sorted(now.items())}
    need(all(blob(b) == now[k][1] for k, b in data.items()), "blob hash")
    pub = "tablet_app/pubspec.yaml"
    need(blob(data[pub].replace(b"version: 0.1.8+9\n", b"version: 0.1.7+8\n")) == old[pub][1], "pubspec")
    sums = {k: sha(v) for k, v in data.items()}
    ui_digest = sha(ledger({"./" + k[len(FL)+1:]: h for k, h in sums.items() if k.startswith(FL + "/")}))
    need(sha(ledger(sums)) == SRC and ui_digest == "66546877655ee23727cdd8d5eeb5e51b13ffd71ba35d5731e46dd15423942c47",
         "source pin")
    record = dict(status="candidate-source-consistent", commit=COMMIT, version="0.1.8+9", ui=UI, workspace=APP,
                  files=len(now), counts={k:sum(n.startswith(k + "/") for n in now) for k in ROOTS},
                  bytes=sum(map(len, data.values())), sourceSha256=SRC, uiSha256=ui_digest,
                  changes=dict(ui=ui, workspace=[], notes=[note]), testsExecuted=False, apkBuilt=False, deviceVerified=False)
    need(sha(compact(record)) == CHECK, "source replay digest")
    out = fresh(dest)
    for k, b in data.items():
        p = out / "src" / k
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(b)
        p.chmod(int(now[k][0], 8) & 0o777)
    files(out / "src", sums)
    (out / "source.sha256").write_bytes(ledger(sums))
    (out / "input-check.json").write_bytes(compact(record))
    return {"status":"input-replayed", "files":len(now), "sourceSha256":SRC, "inputCheckSha256":CHECK}


INDEX = {}
EVIDENCE = "build-attempts/ide-preview-01c9836"
PIN = "6e48d5d13524f303d34e24cbb57ecfadbd049bef37285a2c0873916a96ebb282"
REPOS = {"google":"https://dl.google.com/dl/android/maven2/",
         "central":"https://repo.maven.apache.org/maven2/",
         "plugin":"https://plugins.gradle.org/m2/",
         "flutter":"https://storage.googleapis.com/download.flutter.io/"}

def receipts(root):
    current = root / EVIDENCE
    need(digest(current / "RECEIPTS.sha256") == PIN, "AOT-only receipt")
    files(current, rows(current / "RECEIPTS.sha256"))
    INDEX.update(json.loads((current / "pins.json").read_text()))
    dirs = []
    for name, pin in INDEX["receiptSha256"].items():
        d = root / name
        need(digest(d / "RECEIPTS.sha256") == pin, "receipt: " + name)
        files(d, rows(d / "RECEIPTS.sha256"))
        dirs.append(d)
    initial, previous, attempt = dirs
    need(rows(initial / "toolchain.sha256") == INDEX["archiveSha256"], "pinned tool archives")
    for pin in INDEX["externalPins"].values():
        p = initial / pin["file"]
        need(digest(p) == pin["sha256"] and len(p.read_text().splitlines()) == pin["entries"], "prior inputs")
    a = json.loads((previous / "apk-checks.json").read_text())
    need(a["apkSha256"] == BASE and a["signerCertificateSha256"] == CERT, "previous APK")
    need(len((attempt / "test-results.tsv").read_text().splitlines()) == 320, "previous test names")
    return dirs

def layout(sdk, config):
    rel = json.loads((HERE / "layout.json").read_text())
    if config:
        overrides = json.loads(config.read_text())
        need(overrides.keys() <= rel.keys(), "unknown SDK alias")
        rel.update(overrides)
    return {k:(sdk / path).resolve() for k, path in rel.items()}

def check_sdk(tool, evidence, mode):
    initial, previous, _ = evidence
    fl = tool["flutter"]
    if mode in ("aot", "sdk"):
        files(tool["archives"], INDEX["recoveryArchiveSha256"])
        need(digest(fl / "packages/flutter_tools/pubspec.lock") == INDEX["flutterToolLockSha256"], "Flutter tool lock")
        need(digest(fl / "bin/cache/flutter_tools.snapshot") == INDEX["flutterSnapshotSha256"], "Flutter snapshot")
        for name, pin in rows(previous / "aot-inputs.sha256").items():
            prefix, rel = name.split("/", 1)
            if prefix != "source":
                files({"flutter-sdk":fl, "pub-cache":tool["pub"]}[prefix], {rel:pin})
        need((tool["rust"] / "lib/rustlib/aarch64-linux-android/lib").is_dir(), "Rust ARM64 std")
        files(tool["archives"], {"android-ndk-r30-beta2-linux.zip":INDEX["archiveSha256"]["android-ndk-r30-beta2-linux.zip"]})
    if mode == "sdk":
        files(tool["archives"], INDEX["archiveSha256"])
        files(fl / "packages/flutter_tools/gradle", rows(initial / "flutter-gradle-inputs.sha256"))

    if mode == "verify":
        files(tool["archives"], {n:h for n,h in INDEX["archiveSha256"].items() if n in
              ("build-tools_r37_linux.zip", "temurin21.tar.gz")})
    for name, pin in rows(initial / "sdk-metadata.sha256").items():
        scope, rel = name.split("/", 1)
        if mode == "aot" and scope != "flutter" and (not rel.startswith("ndk/") or rel.endswith("package.xml")):
            continue
        if mode == "verify" and not rel.startswith("build-tools/37.0.0/"):
            continue
        directory = {"flutter":fl, "android-sdk":tool["android"]}[scope]
        if scope=="android-sdk" and rel.endswith("package.xml"):
            pin = INDEX["reproducedSdkXmlSha256"][rel]
        target = (directory / rel).resolve()
        need(target.is_relative_to(directory) and digest(target) == pin, "SDK metadata: " + name)

def check_source(d):
    need(digest(d / "source.sha256") == SRC and digest(d / "input-check.json") == CHECK, "replay manifests")
    data = rows(d / "source.sha256")
    paths = {str(f.relative_to(d / "src")) for f in (d / "src").rglob("*") if not f.is_dir() or f.is_symlink()}
    need(set(data) == paths, "unexpected source file")
    files(d / "src", data)
    return data

# No external network or inherited process secrets. Fail closed if the user/network namespace cannot be made.
NET = """
import fcntl, os, socket, struct, sys
if os.readlink("/proc/self/ns/net") == sys.argv[1] or [l.split(":")[0].strip() for l in open("/proc/net/dev").readlines()[2:]] != ["lo"]:
    raise SystemExit("network isolation unavailable")
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
    v = fcntl.ioctl(s, 0x8913, struct.pack("16sh", b"lo", 0) + bytes(22))
    flags = struct.unpack_from("h", v, 16)[0]
    fcntl.ioctl(s, 0x8914, struct.pack("16sh", b"lo", flags | 1) + bytes(22))
os.execvp(sys.argv[2], sys.argv[2:])
"""

def launch(cwd, args, env, log=None, stdin=None):
    cmd = ["unshare", "--user", "--map-root-user", "--net", sys.executable, "-I", "-B", "-c", NET,
           os.readlink("/proc/self/ns/net"), *args]
    kwargs = dict(cwd=cwd, env=env, input=stdin)
    if log:
        with log.open("xb") as f:
            sp.run(cmd, check=True, stdout=f, stderr=sp.STDOUT, **kwargs)
    else:
        return sp.check_output(cmd, stderr=sp.PIPE, **kwargs)

def environment(t, work):
    for k in ("home", "tmp", "logs"):
        (work / k).mkdir(mode=0o700, exist_ok=True)
    node = P(shutil.which("node") or "/nonexistent/node")
    dart = t["flutter"] / "bin/cache/dart-sdk/bin"
    ndk = t["android"] / P(NDK).relative_to("android-sdk")
    paths = [t["jdk"] / "bin", dart, t["rust"] / "bin", ndk, node.parent, "/usr/local/bin", "/usr/bin", "/bin"]
    return dict(PATH=":".join(map(str, paths)), HOME=str(work/"home"), TMPDIR=str(work/"tmp"), LANG="C.UTF-8",
                CI="true", FLUTTER_SUPPRESS_ANALYTICS="true", DART_SUPPRESS_ANALYTICS="true",
                FLUTTER_ROOT=str(t["flutter"]), JAVA_HOME=str(t["jdk"]), ANDROID_HOME=str(t["android"]),
                PUB_CACHE=str(t["pub"]), CARGO_HOME=str(work/"cargo-home"), CARGO_NET_OFFLINE="true",
                CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=str(ndk/"aarch64-linux-android29-clang"))


def cases(log, base, folder, suite, total):
    expected = set((base / folder).rglob("*_test.dart"))
    loaded, passed = [], set()
    lines = log.read_text().splitlines()
    for i, line in enumerate(lines):
        match = re.fullmatch(r"\d+:\d\d \+(\d+): (.+)", line)
        need(match and int(match[1]) == len(passed), "test log order")
        body = match[2]
        if body == "All tests passed!":
            need(i == len(lines)-1 and len(passed) == total and set(loaded) == expected, "test coverage")
            return passed
        if body.startswith("loading "):
            p = P(body[8:])
            need(p in expected and p not in loaded, "unexpected test file")
            loaded.append(p)
            continue
        need(loaded, "test without file")
        if suite == "diagnostics":
            p, = loaded
            name = body
        else:
            path, sep, name = body.partition(": ")
            p = P(path)
            need(sep and p == loaded[-1], "test path")
        row = (suite, str(p.relative_to(base)), name, "pass")
        need(name and "\t" not in name and row not in passed, "invalid or duplicate test")
        passed.add(row)
    raise ValueError("missing successful test exit")

def test_record(work, attempt, save=True):
    logs = work / "logs"
    result = set()
    for s, base, folder, n in [("ui", "ui", FL+"/test", 310), ("app", "input", "tablet_app/test", 30),
                               ("diagnostics", "input", "tablet_app/diagnostics", 2)]:
        result.update(cases(logs / (s+".log"), work / base, folder, s, n))
    old = (attempt / "test-results.tsv").read_text().splitlines()
    keep = {tuple(line.split("\t")) for line in old[1:]}
    need(len(keep) == 319 and keep <= result and len(result) == 342, "incomplete test delta")
    ui = "".join(sorted(k[len(FL)+1:] + ": " + n + "\n" for s, k, n, _ in result if s == "ui"))
    need(sha(ui.encode()) == "0926aad141d624b99c3ef19704814278ab716fecd0451d0e7585c142c29af67c", "UI names")
    red = {row.split("\t")[1] for row in (attempt / "explorer-diagnostics.tsv").read_text().splitlines()[1:]}
    fixed = {n for _, k, n, _ in result-keep if k.endswith("/explorer_target_stale_test.dart")}
    need(len(red) == 8 and red == fixed, "original red diagnostics")
    body = old[0] + "\n" + "".join("\t".join(row)+"\n" for row in sorted(result))
    need(sha(body.encode()) == "c45cbdb50ce4ce4ee14d13e55ad5bfe550e92aad81e82c0be80c4f0543233922", "expected 342 rows")
    if save:
        (work / "test-results.tsv").write_text(body)
    else:
        need((work / "test-results.tsv").read_text() == body, "test log vs TSV")
    print("Named checks: 310 UI + 30 app + 2 diagnostics.", flush=True, file=sys.stderr)

def aot_phase(src, work, t, ev, env):
    source_hashes = check_source(src)
    pin, ui, logs = work / "input", work / "ui", work / "logs"
    shutil.copytree(src/"src", pin)
    shutil.copytree(pin/FL, ui/FL)
    shutil.copy2(pin/"tablet_app/pubspec.lock", ui/FL/"pubspec.lock")
    # Keep pub's writable housekeeping out of the restored cache.
    need(not any(p.is_symlink() for p in t["pub"].rglob("*")), "linked Pub input")
    shutil.copytree(t["pub"], work/"pub-cache")
    env["PUB_CACHE"] = str(work/"pub-cache")
    dart = [str(t["flutter"]/"bin/cache/dart-sdk/bin/dart"), "--suppress-analytics"]
    config = t["flutter"]/"packages/flutter_tools/.dart_tool/package_config.json"
    tool_deps = json.loads(config.read_text())["packages"]
    need(len(tool_deps) == 105 and any(x["name"]=="test" for x in tool_deps) and all(not x["rootUri"].startswith("file:") or P(x["rootUri"].removeprefix("file://")).is_dir() for x in tool_deps),
         "prepare the pinned Flutter tools package_config offline")
    flutter = [dart[0], "--packages="+str(config), str(t["flutter"]/"bin/cache/flutter_tools.snapshot"),
               "--suppress-analytics", "--no-version-check"]
    need(launch(work, ["node","-v"], env).strip() == b"v24.24.0", "Node 24.24.0")
    for binary in ("rustc","cargo"):
        need(launch(work, [binary,"--version"], env).startswith((binary+" 1.85.1 ").encode()), binary)
    for suite, cwd, target in [("ui", ui/FL, "tool"), ("app", pin/"tablet_app", "diagnostics")]:
        def run(name, args):
            print(name, flush=True, file=sys.stderr)
            launch(cwd, args, env, logs/(name+".log"))
        run(suite+"-pub", dart+["pub","get","--offline"]+([] if suite=="ui" else ["--enforce-lockfile"]))
        if suite == "ui":
            need(digest(cwd/"pubspec.lock") == "7297de7a38ae38abe14bdfc091c4ada0d0b0e7741aba615c4af4bfebd97f7779",
                 "resolved UI lock")
        else:
            files(pin, source_hashes)
            run("native", ["node","tool/stage-native.mjs"])
        run(suite+"-analysis", dart+["analyze","--fatal-infos","lib","test",target])
        need((logs/(suite+"-analysis.log")).read_text().endswith("No issues found!\n"), "strict analysis")
        test = flutter + ["test","--no-pub","--concurrency=1","--reporter","expanded"]
        run(suite, test+["test"])
        if suite == "app":
            run("diagnostics", test+["diagnostics/fixture_behavior_test.dart"])
    test_record(work, ev[2])
    run("aot", flutter+["assemble","--output="+str(pin/"aot"),"--build-inputs="+str(logs/"aot-inputs.txt"),
                        "--build-outputs="+str(logs/"aot-outputs.txt"),"-dTargetFile=lib/main.dart",
                        "-dTargetPlatform=android","-dBuildMode=release","-dTrackWidgetCreation=false",
                        "-dTreeShakeIcons=false","-dDartObfuscation=false","-dAndroidArchs=android-arm64",
                        "-dMinSdkVersion=29","android_aot_bundle_release_android-arm64"])
    files(pin, source_hashes)
    files(ui, {k:v for k,v in source_hashes.items() if k.startswith(FL+"/")})
    previous = rows(ev[1]/"aot-inputs.sha256")
    expect = {k:v for k,v in previous.items() if not k.startswith("source/")}
    expect.update({"source/"+k:h for k,h in source_hashes.items() if k=="tablet_app/pubspec.yaml" or
                   (k.startswith((FL+"/lib/","tablet_app/lib/")) and k.endswith(".dart"))})
    actual = {}
    for line in (logs/"aot-inputs.txt").read_text().splitlines():
        p = P(line)
        label, = [name+"/"+str(p.relative_to(base)) for name,base in
                  [("source",pin), ("flutter-sdk",t["flutter"]), ("pub-cache",work/"pub-cache")] if p.is_relative_to(base)]
        need(label not in actual, "duplicate AOT input")
        actual[label] = digest(p)
    need(len(actual)==1208 and actual == expect, "declared AOT inputs")
    (work/"aot-inputs.sha256").write_bytes(ledger(actual))
    previous = rows(ev[1]/"staged-inputs.sha256")
    outputs = [str(P(f).relative_to(pin)) for f in (logs/"aot-outputs.txt").read_text().splitlines()]
    need(len(outputs)==9 and set(outputs) | {"aot/.last_build_id", JNI} == set(previous), "AOT outputs")
    seen = {str(p.relative_to(pin)) for p in (pin/"aot").rglob("*") if not p.is_dir() or p.is_symlink()}
    need(seen | {JNI} == set(previous), "unexpected staged file")
    stage = {k:digest(pin/k) for k in previous}
    need(all(stage[k] == h for k,h in previous.items() if k.startswith("aot/flutter_assets/")), "Flutter assets")
    need(stage["aot/arm64-v8a/app.so"] != previous["aot/arm64-v8a/app.so"], "stale AOT")
    (work/"staged-inputs.sha256").write_bytes(ledger(stage))
    return stage


def audit_mirror(source_dir, t, ev):
    """Classify by actual declarations, NOT by guessing a resolved dependency graph."""
    check_source(source_dir)
    settings = source_dir/"src/tablet_app/android/settings.gradle.kts"
    plugin = t["flutter"]/"packages/flutter_tools/gradle/build.gradle.kts"
    need(digest(plugin) == rows(ev[0]/"flutter-gradle-inputs.sha256")["build.gradle.kts"], "Flutter plugin pin")
    artifacts, good, missing, buckets = {}, collections.Counter(), [], collections.defaultdict(set)
    seen = set()
    for line in (ev[0]/"mirror.sha256.tsv").read_text().splitlines():
        h, n, url = line.split("\t")
        label, = [k for k,v in REPOS.items() if url.startswith(v)]
        rel = url[len(REPOS[label]):]
        need(all(k not in ("", ".", "..") for k in rel.split("/")), "coordinate")
        parts = rel.split("/")
        gav = ".".join(parts[:-3])+":"+parts[-3]+":"+parts[-2]
        path = t["maven"]/label/rel
        need(path not in seen and path.resolve()==path, "duplicate or linked artifact")
        seen.add(path)
        if path.exists():
            need(path.stat().st_size==int(n) and digest(path)==h, "Maven mismatch: "+label+"/"+rel)
            good[label] += 1
            if path.suffix in (".module",".pom"):
                need((gav,path.suffix) not in artifacts, "ambiguous metadata")
                artifacts[gav,path.suffix]=path
        else:
            missing.append((label+"/"+rel,gav,h,int(n)))
    need(len(seen)==1095, "Maven ledger")
    def pom(gav):
        doc=ET.parse(artifacts[gav,".pom"]).getroot()
        deps=set()
        for dep in doc.findall("{*}dependencies/{*}dependency"):
            if dep.findtext("{*}optional")=="true" or dep.findtext("{*}scope") not in (None,"runtime","compile"):
                continue
            deps.add(":".join(dep.findtext("{*}"+name) or "?" for name in ("groupId","artifactId","version")))
        return deps
    def marker(plugin_id, version):
        gav=plugin_id+":"+plugin_id+".gradle.plugin:"+version
        result, = pom(gav)
        return result
    script=plugin.read_text().splitlines()
    conf=settings.read_text().splitlines()
    need('id("org.jetbrains.kotlin.android") version "2.4.20"' in conf[22] and
         'id("com.android.application") version "9.3.1"' in conf[21] and
         'kotlin("jvm") version "2.2.20"' in script[10] and "kotlin-dsl" in script[9], "plugin requests")
    for num in (62,67):
        gav=re.fullmatch(r'\s*implementation\("([^"]+)"\)',script[num-1])[1]
        buckets[gav].add("flutter-implementation")
    for plugin_id, version in [("org.jetbrains.kotlin.android","2.4.20"), ("org.jetbrains.kotlin.jvm","2.2.20")]:
        buckets[marker(plugin_id,version)].add("plugin-marker")
    for pid, version in [("org.gradle.kotlin.kotlin-dsl","6.5.7"), ("com.android.application","9.3.1")]:
        gav=marker(pid,version)
        variants=json.loads(artifacts[gav,".module"].read_text())["variants"]
        runtime, = [v for v in variants if v["name"]=="runtimeElements"]
        paths={d["group"]+":"+d["module"]+":"+d.get("version",{}).get("requires","?")
               for d in runtime["dependencies"]}
        for dep in pom(gav) & paths:
            buckets[dep].add("agp-runtime" if pid=="com.android.application" else "dsl-runtime")
    report=[]
    for path,gav,h,n in sorted(missing):
        label="+".join(sorted(buckets[gav])) or "unproven"
        report.append(dict(scope=label,coordinate=gav,bytes=n,sha256=h,path=path))
    return dict(status="mirror-inventory-only", ledgerCount=len(seen), verified=dict(good),
                missingCount=len(report),missingBytes=sum(v["bytes"] for v in report),
                groups=dict(collections.Counter(v["scope"] for v in report)),
                resolvedGraph=False, requiredFileCount=None, missing=report)


def verify_elf(data):
    need(data[:6]==b"\x7fELF\x02\x01" and int.from_bytes(data[18:20],"little")==183, "AArch64 ELF64")
    start = struct.unpack_from("<Q",data,32)[0]
    size, count = struct.unpack_from("<HH",data,54)
    need(size==56 and start+size*count<=len(data),"program headers")
    loads=[]
    for i in range(count):
        kind, _, off, addr, _, n, mem, align = struct.unpack_from("<IIQQQQQQ",data,start+i*size)
        if kind==1:
            need(n<=mem and off+n<=len(data) and align>=16384 and not (align & (align-1)) and
                 (addr-off)%align==0, "PT_LOAD alignment or bounds")
            loads.append(align)
    need(loads, "no load segments")
    return loads

def verify_run(root, work):
    # Read existing evidence, never rerun anything or create logs.
    ev = root/EVIDENCE
    pinned = rows(ev/"RECEIPTS.sha256")
    files(work,{n:pinned[n] for n in ("test-results.tsv","staged-inputs.sha256","aot-inputs.sha256")})
    files(work/"input",rows(ev/"source.sha256"))
    files(work/"ui",{k:v for k,v in rows(ev/"source.sha256").items() if k.startswith(FL+"/")})
    files(work/"input",rows(work/"staged-inputs.sha256"))
    for suite in ("ui","app"):
        need((work/"logs"/(suite+"-analysis.log")).read_text().endswith("No issues found!\n"), "analyzer")
    record=json.loads((ev/"attempt.json").read_text())
    for k,h in record["rawPrivateTestLogSha256"].items():
        need(digest(work/"logs"/(k+".log"))==h, "original private log")
    for item in record["unpackagedElf64Aarch64"].values():
        need(verify_elf((work/"input"/item["path"]).read_bytes())==item["loadAlignments"],"recorded ELF")
    return dict(status="original-aot-receipt-consistent", tests=342, apk=None, rerun=False, deviceVerified=False)

def signer_output(raw):
    hashes = re.findall(r"^Signer #\d+ certificate SHA-256 digest: ([A-Fa-f0-9]{64})$",raw,re.M)
    need([h.lower() for h in hashes]==[CERT] and re.search(r"^Number of signers: 1$", raw,re.M)
         and re.search(r"^Verified using v2 scheme .*: true$", raw,re.M), "original v2 preview signer")

def verify_016(apk, t, previous):
    record = json.loads((previous/"apk-checks.json").read_text())
    need(apk.stat().st_size == record["apkBytes"] and digest(apk)==BASE, "not the archived 0.1.6 APK")
    with zipfile.ZipFile(apk) as z:
        names=z.namelist()
        need(len(names)==len(set(names))==64 and z.testzip() is None, "CRC or duplicate entry")
        need({n:sha(z.read(n)) for n in names}==rows(previous/"apk-entries.sha256"), "archived ZIP")
        for lib, meta in record["nativeLibraries"].items():
            need(verify_elf(z.read("lib/"+ABI+"/"+lib))==meta["loadAlignmentBytes"], "ELF alignment")
    tools=t["android"]/P(BT).relative_to("android-sdk")
    with tempfile.TemporaryDirectory() as d:
        work=P(d)
        env=environment(t,work)
        signer_output(launch(work,[tools/"apksigner","verify","--verbose","--print-certs",apk],env).decode())
        launch(work,[tools/"zipalign","-c","-P","16","4",apk],env)
        badging=launch(work,[tools/"aapt2","dump","badging",apk],env).decode().splitlines()
        need(all(line in badging for line in record["packageBadging"]), "badging")
    need(digest(apk)==BASE, "APK changed")
    return dict(status="archived-0.1.6-only",sha256=BASE,signer=CERT,zipAlign16KiB=True,deviceVerified=False)

def xml_report(t, origin, sdk):
    import xml.etree.ElementTree as ET
    remote = t["archives"]/"repository2-3.xml"
    need(digest(remote) == "c1bd66511b4ecf20181810a5a63801265f17c971798c876a3addd45ac32718d5", "repository XML")
    official = ET.parse(remote).getroot()
    prior = rows(origin/"sdk-metadata.sha256")
    actual = {}
    def fields(node):
        return [node.tag, sorted(node.attrib.items()), node.text if (node.text or "").strip() else None,
                [fields(child) for child in node]]
    for coord in ("build-tools;36.0.0","build-tools;37.0.0","platforms;android-37.1","ndk;30.0.15729638"):
        path = str(P(*coord.split(";"))/"package.xml")
        prior_sha, here = prior["android-sdk/"+path], digest(sdk/path)
        need(here == INDEX["reproducedSdkXmlSha256"][path], "SDK XML pin")
        doc = ET.parse(sdk/path).getroot()
        local, = doc.findall("localPackage")
        need(local.get("path")==coord and local.get("obsolete")=="false", "package flags")
        ref, = official.findall("remotePackage[@path='"+coord+"']")
        item = {"priorSha256":prior_sha, "recoveredSha256":here, "sameBytes":here==prior_sha,
                "coordinate":coord, "fieldHashes":{}}
        if coord == "build-tools;36.0.0":
            need(here == prior_sha, "official SDK-generated 36 XML")
            item["origin"]="sdklib-32.3.1-local-scan"
        else:
            item["origin"]="repository2-3.xml"
            keys = ("type-details","revision","display-name","uses-license")
            need(tuple(c.tag for c in local)==keys, "package field order")
            need([c.tag for c in doc]==["license","localPackage"], "document structure")
            for k in keys+("license",):
                if k == "license":
                    label = ref.find("uses-license").get("ref")
                    original, = official.findall("license[@id='"+label+"']")
                    rebuilt, = doc.findall("license[@id='"+label+"']")
                    need(original.text==rebuilt.text, "license body")
                    item["licenseTextSha256"]=sha(original.text.encode())
                else:
                    original, = ref.findall(k)
                    rebuilt, = local.findall(k)
                need(fields(original) == fields(rebuilt), "field changed: "+k)
                item["fieldHashes"][k] = sha(compact(fields(rebuilt)))
        actual[path] = item
    return dict(repositorySha256=digest(remote), packages=actual, priorXmlFilesAvailable=False,
                fieldComparison="recovered vs official source, not old XML", acceptedLicenses=False)


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["source","inventory","check-aot","check-sdk","aot",
                                           "verify-run","verify-016","mirror"])
    for key in ["repo","objects","out","source","sdk","layout","apk","run"]:
        parser.add_argument("--"+key, type=P)
    parser.add_argument("--rewrite", type=P, default=HERE.parents[1])
    a = parser.parse_args()
    if a.action == "source":
        need(a.repo and a.out, "--repo and fresh --out required")
        return source(a.repo, a.objects, a.out)
    root = a.rewrite.resolve()
    ev = receipts(root)
    if a.action == "inventory":
        if a.source:
            check_source(a.source.resolve())
        return dict(status="receipts-only", archivePins=7, recoveryPins=5, receipts=44, sourceChecked=bool(a.source),
                    mavenPins=1095, toolsVerified=False, apkVerified=False)
    if a.action == "verify-run":
        need(a.run, "original --run directory required")
        test_record(a.run.resolve(),ev[2],save=False)
        return verify_run(root,a.run.resolve())
    need(a.sdk, "--sdk required")
    t = layout(a.sdk, a.layout)
    if a.action == "mirror":
        need(a.source, "clean --source required")
        return audit_mirror(a.source.resolve(), t, ev)
    mode = {"check-aot":"aot", "check-sdk":"sdk", "verify-016":"verify"}.get(a.action,a.action)
    check_sdk(t, ev, mode)
    if mode == "sdk":
        report=xml_report(t,ev[0],t["android"])
        need(report==json.loads((root/EVIDENCE/"xml-report.json").read_text()), "SDK field checks")
        return dict(status="sdk-pins-consistent",metadataOriginal=12,metadataReproduced=3,
                    mavenChecked=False,executed=False)
    if a.action == "check-aot":
        return dict(status="aot-inputs-consistent", executed=False)
    if mode == "verify":
        need(a.apk, "--apk required")
        return verify_016(a.apk.absolute(),t,ev[1])
    need(a.action=="aot" and a.source and a.out, "--source and fresh --out required")
    src = a.source.resolve()
    check_source(src)
    need(not any(a.out.resolve().is_relative_to(p) for p in [src,*t.values()]), "immutable inputs")
    work = fresh(a.out)
    stage = aot_phase(src,work,t,ev,environment(t,work))
    for path in ("aot/arm64-v8a/app.so",JNI):
        verify_elf((work/"input"/path).read_bytes())
    return dict(status="aot-only", tests=342, aot=stage["aot/arm64-v8a/app.so"], rust=stage[JNI],
                apk=None, signerVerified=False, deviceVerified=False)

if __name__ == "__main__":
    try:
        print(json.dumps(main(), ensure_ascii=False, separators=(",",":")))
    except (OSError, ValueError, KeyError, AttributeError, sp.CalledProcessError,
            ET.ParseError, struct.error, zipfile.BadZipFile) as e:
        failure = "subprocess failed, exit "+str(e.returncode) if isinstance(e, sp.CalledProcessError) else str(e)
        print("STOP: "+failure, file=sys.stderr)
        raise SystemExit(1)
