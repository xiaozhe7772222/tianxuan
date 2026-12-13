#!/usr/bin/env python3
"""Local mechanics only. No Maven artifacts are created or replaced in these tests."""
import contextlib
import hashlib
import json
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import verify as v

# A published TSV exercises byte checks, not a substitute for any POM.
B = (HERE / "pins.tsv").read_bytes()
FILE = ("pins.tsv", len(B), v.sha(B))


class Intake(unittest.TestCase):
    def test_exact_history(self):
        rows = v.manifest()
        self.assertEqual([int(x["ledgerLine"]) for x in rows], [750, 762, 797, 892])
        self.assertEqual([int(x["missingLine"]) for x in rows], [40, 52, 86, 175])
        self.assertEqual([int(x["bytes"]) for x in rows], [11929, 4606, 2963, 2301])
        self.assertEqual(len({x["sha256"] for x in rows}), 4)

    def test_recorded_inventory_arithmetic_not_a_rescan(self):
        d = json.loads((HERE / "member-audit.json").read_bytes())
        groups = list(d["groups"].values())
        self.assertEqual((d["ledgerSha256"], d["missingSha256"], d["classificationIndexSha256"]),
                         (v.LEDGER, v.MISSING, v.INDEX))
        self.assertEqual(sum(g["outer"] for g in groups), d["uniqueSources"])
        self.assertEqual(d["uniqueSources"] + sum(d["skippedIdenticalContainers"].values()), 838)
        self.assertEqual(d["sourcesByName"], 838)
        self.assertEqual({k: sum(g[k] for g in groups) for k in ("nested", "members", "opaqueNested")},
                         {"nested": 87, "members": 543872, "opaqueNested": 0})
        sizes = [r["bytes"] for r in v.manifest()]
        self.assertEqual([sum(g["sizeCandidates"][k] for g in groups) for k in sizes], [4,36,45,56])
        self.assertEqual(sum(sum(g["sha256Matches"].values()) for g in groups), 0)
        self.assertEqual(d["totals"], {"nested":87, "members":543872, "sizeCandidates":141, "sha256Matches":0})

    def test_changed_local_pin_fails(self):
        with patch.object(v, "canonical", return_value=B.replace(b"2.3.20", b"2.3.21", 1)):
            with self.assertRaises(ValueError):
                v.manifest()

    def test_real_tsv_descriptor(self):
        with v.offline_root(str(HERE)) as fd:
            v.check_file(fd, *FILE)
            with self.assertRaises(ValueError):
                v.check_file(fd, FILE[0], len(B) + 1, FILE[2])
            with self.assertRaises(ValueError):
                v.check_file(fd, FILE[0], len(B), "0" * 64)

    def test_bucket_never_supersedes_sha256(self):
        bucket = hashlib.sha1(B, usedforsecurity=False).hexdigest()
        with v.offline_root(str(HERE)) as fd:
            v.check_file(fd, *FILE, bucket=bucket)
            with self.assertRaises(ValueError):
                v.check_file(fd, *FILE, bucket="0" * 40)
            with self.assertRaises(ValueError):
                v.check_file(fd, FILE[0], len(B), "0" * 64, bucket=bucket)

    def test_component_rejections(self):
        for name in ("", ".", "..", "dir/sub", "\\bad", "\0"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                v.component(name)
        for path in ("", ".", "/", "relative", "https://example.invalid", "//", "/../p"):
            with self.subTest(path=path), self.assertRaises(ValueError), v.offline_root(path):
                self.fail("root should have failed")

    def test_reject_nonregular_and_hardlink(self):
        for mode, n in ((0o120000, 1), (0o010000, 1), (0o040000, 1), (0o100000, 2)):
            with self.subTest(mode=mode), self.assertRaises(ValueError):
                v.identity(SimpleNamespace(st_mode=mode, st_nlink=n))

    def test_real_path_framing(self):
        row = v.manifest()[0]
        expected = ("kotlin-gradle-plugin-2.3.20.pom", 11929, row["sha256"])
        with patch.object(v, "check_file") as check:
            v.match_one(10, "flat", row)
            check.assert_called_once_with(10, *expected)
        with patch.object(v, "directory", return_value=contextlib.nullcontext(20)) as d, \
                patch.object(v, "check_file") as check:
            v.match_one(10, "maven", row)
            d.assert_called_once_with(10, ["org", "jetbrains", "kotlin", "kotlin-gradle-plugin", "2.3.20"])
            check.assert_called_once_with(20, *expected)

    def test_gradle_only_exact_hash_buckets(self):
        row = v.manifest()[0]
        buckets = [SimpleNamespace(name="a"*40), SimpleNamespace(name="b"*40)]
        with patch.object(v, "directory", side_effect=lambda *_: contextlib.nullcontext(20)), \
                patch.object(v.os, "scandir", side_effect=lambda _: contextlib.nullcontext(buckets)), \
                patch.object(v, "check_file") as check:
            check.side_effect = [FileNotFoundError(), None]
            v.match_one(10, "gradle", row)
            self.assertEqual(check.call_args.kwargs, {"bucket": "b" * 40})
            check.side_effect = [None, None]
            with self.assertRaises(ValueError):
                v.match_one(10, "gradle", row)
            check.side_effect = [FileNotFoundError(), FileNotFoundError()]
            with self.assertRaises(FileNotFoundError):
                v.match_one(10, "gradle", row)
            buckets[0].name = "other"
            with self.assertRaises(ValueError):
                v.match_one(10, "gradle", row)

    def test_missing_rejected_and_matched_are_distinct(self):
        rows = v.manifest()
        with patch.object(v, "match_one") as match:
            for effects, code in (([None]*4, 0), ([None]*3+[FileNotFoundError()], 1),
                                  ([None]*3+[ValueError()], 2),
                                  ([OSError(), FileNotFoundError(), None, None], 2)):
                match.side_effect = effects
                result, status = v.inspect(rows, 3, "flat")
                self.assertEqual(len(result), 4)
                self.assertEqual(status, code)


if __name__ == "__main__":
    unittest.main()
