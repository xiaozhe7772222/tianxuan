"""Offline tests of preview publish order and no-overwrite rules."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest


FAKE_CLI = r"""
from hashlib import sha256
import json, os, sys
from pathlib import Path

state_file = Path(os.environ["FIXTURE"])
s = json.loads(state_file.read_text())
tool = Path(sys.argv[0]).name
a = sys.argv[1:]
ref = "refs/tags/" + os.environ["REQUESTED_TAG"]
sha = os.environ["BUILD_COMMIT"]

def save(op):
    s["writes"].append(op)
    if s.get("edit_notes_during_upload") and op.startswith("upload:"):
        s["body"] = "New unpublished maintainer notes"
    state_file.write_text(json.dumps(s))

if tool == "git":
    assert a[0] == "ls-remote"
    if s["ref"]:
        print(s["ref"] + "\t" + ref)
elif a[0] == "api":
    url = a[3] if a[1] == "-X" else a[2] if a[1] == "--paginate" else a[1]
    query = a[-1]
    if url.endswith("/git/refs"):
        assert not s["ref"] and f"sha={sha}" in a
        s["ref"] = sha
        save("tag")
        print(ref)
    elif "/git/ref/tags/" in url:
        st = s["ref"]
        if s.get("drift") and s["assets"]:
            st = "deed" * 10
        print(st)
    elif "/releases?" in url:
        print(1 if s["release"] else "")
    elif a[1:3] == ["-X", "PATCH"]:
        assert s["draft"] and len(s["assets"]) == 2
        s["draft"] = False
        save("publish")
    elif query == '[.tag_name,.target_commitish,.prerelease] | join(":")':
        print(os.environ["REQUESTED_TAG"] + ":" + s.get("target", sha) + ":true")
    elif query == ".name":
        print(s.get("name", "TianXuanDev Preview " + os.environ["REQUESTED_TAG"]))
    elif query == ".body":
        print(s.get("body", f"Android ARM64 development preview built from commit {sha}. Not an upgrade for the stable app."))
    elif query == ".draft":
        print(str(s["draft"]).lower())
    elif query == ".draft == false and .prerelease == true":
        print(str(not s["draft"]).lower())
    else:
        assert "@tsv" in query
        print("\n".join(f"{name}\tuploaded\t" + ("sha256:" + digest if digest else "")
                        for name,digest in s["assets"].items()))
elif a[:2] == ["release", "create"]:
    assert not s["release"] and "--verify-tag" in a and "--draft" in a and "--latest=false" in a
    s.update(release=True, draft=True)
    save("draft")
elif a[:2] == ["release", "upload"]:
    assert s["draft"] and "--clobber" not in a
    p = Path(a[3])
    assert p.name not in s["assets"]
    s["assets"][p.name] = sha256(p.read_bytes()).hexdigest()
    save("upload:"+p.name)
else:
    raise AssertionError(a)
"""


class PreviewPublisherTest(unittest.TestCase):
    SCRIPT = Path(__file__).resolve().parent / "publish_preview.sh"
    COMMIT = "abcd" * 10

    def run_flow(self, **overrides):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            state = root / "state"
            state.write_text(json.dumps(dict(
                dict(ref="", release=False, draft=False, assets={}, writes=[]), **overrides,
            )))
            for name in ("git", "gh"):
                shim = root / name
                shim.write_text(f"#!{sys.executable}\n" + FAKE_CLI)
                shim.chmod(0o700)
            files = [root / "TianXuanDev.apk", root / "TianXuanDev.apk.sha256"]
            for f in files:
                f.write_bytes(f.name.encode())
            env = dict(os.environ, PATH=f"{root}:{os.environ['PATH']}", FIXTURE=str(state),
                       GH_REPO="owner/repo", REQUESTED_TAG="dev-v0.38.0", BUILD_COMMIT=self.COMMIT)
            run = subprocess.run(["bash", self.SCRIPT, *files], env=env,
                                 capture_output=True, text=True, timeout=20)
            return run, json.loads(state.read_text())

    def test_creates_and_verifies_then_publishes(self):
        run, state = self.run_flow()
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(state["writes"], ["tag", "draft", "upload:TianXuanDev.apk",
                                           "upload:TianXuanDev.apk.sha256", "publish"])

    def test_resumes_partial_draft_with_matching_asset(self):
        apk = "TianXuanDev.apk"
        run, state = self.run_flow(ref=self.COMMIT, release=True, draft=True,
                                   assets={apk: hashlib.sha256(apk.encode()).hexdigest()})
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(state["writes"], ["upload:TianXuanDev.apk.sha256", "publish"])

    def test_foreign_commit_is_untouched(self):
        run, state = self.run_flow(ref="beef" * 10)
        self.assertNotEqual(run.returncode, 0)
        self.assertEqual(state["writes"], [])

    def test_existing_mismatched_draft_is_untouched(self):
        run, state = self.run_flow(ref=self.COMMIT, release=True, draft=True,
                                   assets={"TianXuanDev.apk": "a" * 64})
        self.assertNotEqual(run.returncode, 0)
        self.assertEqual(state["writes"], [])

    def test_other_asset_stops_before_any_upload(self):
        for name in ("unexpected.apk", "TianXuanDev.apk.sha256"):
            run, state = self.run_flow(ref=self.COMMIT, release=True, draft=True,
                                       assets={name: "f" * 64})
            self.assertNotEqual(run.returncode, 0)
            self.assertEqual(state["writes"], [])

    def test_unknown_asset_without_digest_stops_before_any_upload(self):
        run, state = self.run_flow(ref=self.COMMIT, release=True, draft=True,
                                   assets={"unexpected.apk": None})
        self.assertNotEqual(run.returncode, 0)
        self.assertEqual(state["writes"], [])

    def test_existing_matching_preview_is_idempotent(self):
        names = ("TianXuanDev.apk", "TianXuanDev.apk.sha256")
        run, state = self.run_flow(ref=self.COMMIT, release=True,
                                   assets={n: hashlib.sha256(n.encode()).hexdigest() for n in names})
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(state["writes"], [])

    def test_mismatched_draft_target_stops_before_any_upload(self):
        run, state = self.run_flow(ref=self.COMMIT, release=True, draft=True,
                                   target="cafe" * 10)
        self.assertNotEqual(run.returncode, 0)
        self.assertEqual(state["writes"], [])

    def test_custom_draft_notes_are_not_published(self):
        run, state = self.run_flow(ref=self.COMMIT, release=True, draft=True,
                                   body="Maintainer notes not intended for this workflow")
        self.assertNotEqual(run.returncode, 0)
        self.assertEqual(state["writes"], [])

    def test_draft_notes_modified_during_upload_are_not_published(self):
        run, state = self.run_flow(edit_notes_during_upload=True)
        self.assertNotEqual(run.returncode, 0)
        self.assertNotIn("publish", state["writes"])

    def test_tag_moved_after_upload_never_publishes(self):
        run, state = self.run_flow(drift=True)
        self.assertNotEqual(run.returncode, 0)
        self.assertEqual(state["writes"], ["tag", "draft", "upload:TianXuanDev.apk",
                                           "upload:TianXuanDev.apk.sha256"])


if __name__ == "__main__":
    unittest.main()
