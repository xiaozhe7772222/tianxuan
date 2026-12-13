#!/usr/bin/env python3
"""Offline checks of the failure evidence, not Gradle or product tests."""
import copy
import csv
import json
import sys
import unittest
from pathlib import Path as P

HERE = P(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import verify as v

ACTUAL = (HERE / "actual-configuration.txt").read_text()
EDGES = (HERE / "diagnostic-edges.tsv").read_text()
D = json.loads((HERE / "evidence.json").read_bytes())
OLD = v.fixed(HERE.parents[1] / "tools/recover-arm64/missing-018.tsv", v.PIN).decode()
INDEX = (HERE / "missing-by-coordinate.tsv").read_text()


class Verify(unittest.TestCase):
    def test_evidence_only(self):
        v.validate_claims(D)
        v.validate_manifest(HERE)
        self.assertEqual(v.classify(ACTUAL, EDGES, OLD, D["groups"]), (INDEX, D["tiers"]))

    def test_actual_duplicate_not_fifth_coordinate(self):
        self.assertEqual(len(v.project_failures(ACTUAL)), 4)
        self.assertEqual(ACTUAL.count("> Could not find "), 5)

    def test_no_credit_for_early_or_different_failure(self):
        for token in ("TX-NET distinct=1 interfaces=lo", "offline=true", "workers=1",
                      "verified-repositories=google,central,plugin,flutter", "line: 20",
                      "dev.flutter.flutter-plugin-loader", "project ':gradle'", "'classpath'",
                      "kotlin-gradle-plugin-api-2.3.20.pom", "BUILD FAILED in "):
            with self.subTest(token=token), self.assertRaises(ValueError):
                v.project_failures(ACTUAL.replace(token, "changed", 1))

    def test_actual_no_reordered_remote_or_wrong_version_locations(self):
        for before, after in (("file:<MIRROR>/google/", "file:<MIRROR>/central/"),
                              ("file:", "https:"), ("2.3.20.pom", "2.2.20.pom"),
                              (" - file:", " - FILE:")):
            with self.subTest(after=after), self.assertRaises(ValueError):
                v.project_failures(ACTUAL.replace(before, after, 1))

    def test_no_apk_or_graph_claims(self):
        for key, bad in (("applicationRuntimeGraphReached", True), ("apk", "candidate"),
                         ("signingStarted", True), ("deviceVerified", True), ("requiredFileCount", 24),
                         ("verifiedMirrorFiles", 1095), ("commit", "other"), ("offline", False),
                         ("allGradleExitCodes", 0), ("privateLogSha256", {})):
            with self.subTest(key=key), self.assertRaises(ValueError):
                v.validate_claims({**D, key:bad})

    def test_full_historical_bijection_including_fixtures(self):
        covered = []
        fixture_count = 0
        snapshot = OLD.splitlines()
        for item in csv.DictReader(INDEX.splitlines(), delimiter="\t"):
            for name in ("priorPomLine", "priorModuleLine", "priorJarLine", "priorFixturesLine"):
                if not item[name]:
                    continue
                line = int(item[name])
                covered.append(line)
                _, gav, size, _, path = snapshot[line - 1].split("\t")
                self.assertEqual(gav, item["coordinate"])
                if name == "priorPomLine":
                    self.assertEqual(size, item["pomBytes"])
                    self.assertEqual(path, "central/" + v.pom(gav))
                if name == "priorFixturesLine":
                    self.assertTrue(path.endswith("-test-fixtures.jar"))
                    fixture_count += 1
        self.assertEqual(fixture_count, 5)
        self.assertEqual(sorted(covered), list(range(2, 376)))

    def test_not_every_missing_file_is_a_blocker(self):
        self.assertEqual([D["tiers"][k]["files"] for k in v.GROUPS], [4,19,1,26,6,318])
        self.assertEqual(D["tiers"]["actual-pom"]["bytes"], 21799)
        self.assertIsNone(D["requiredFileCount"])

    def test_no_truncated_or_duplicate_chains(self):
        for bad in (EDGES.rsplit("\n", 2)[0] + "\n", EDGES + EDGES.splitlines()[1] + "\n",
                    EDGES.replace(EDGES.splitlines()[1], EDGES.splitlines()[2])):
            with self.assertRaises(ValueError):
                v.classify(ACTUAL, bad, OLD, D["groups"])

    def test_no_location_inflation(self):
        gav = "org.sonatype.oss:oss-parent:9"
        self.assertIn(gav + "\tomitted", EDGES)
        self.assertNotIn(gav + "\t4", EDGES)
        with self.assertRaises(ValueError):
            v.classify(ACTUAL, EDGES.replace(gav + "\tomitted", gav + "\t4", 1), OLD, D["groups"])

    def test_path_and_origin_checks(self):
        for old, new in (("central/", "../central/"), ("central/", "unknown/"),
                         ("app-markers\t", "invented\t"), ("com.android.application:", "unknown:"),
                         ("com.google.crypto.tink:tink:", "different:group:")):
            with self.subTest(new=new), self.assertRaises(ValueError):
                v.classify(ACTUAL, EDGES.replace(old, new, 1), OLD, D["groups"])

    def test_more_than_one_view_does_not_mean_more_rows(self):
        trace = copy.deepcopy(D["groups"])
        trace["app-markers"]["edges"] = trace["app-markers"]["artifactFailures"]
        with self.assertRaises(ValueError):
            v.classify(ACTUAL, EDGES, OLD, trace)

    def test_omitted_search_and_required_by_not_a_location(self):
        gav = "org.sonatype.oss:oss-parent:9"
        first = f"Could not find {gav}."
        header = "\nSearched in the following locations:\n"
        tail = "\nRequired by:\n    fake:via:1"
        msg = lambda text: [{"type":"ModuleVersionNotFoundException", "message":text}]
        self.assertEqual(v.terminal(msg(first + tail)), (gav, [], False))
        paths = "\n".join("- " + url for url in v.local_urls(gav))
        self.assertEqual(v.terminal(msg(first + header + paths + tail)), (gav, [], True))
        with self.assertRaises(ValueError):
            v.terminal(msg(first + header + paths.splitlines()[0]))

    def test_missing_legend_line_or_pom_relocation(self):
        for old in ("\n".join(OLD.splitlines()[:-1]), OLD.replace(".pom\n", ".jar\n", 1),
                    OLD.replace("central/org/", "plugin/org/")):
            with self.assertRaises(ValueError):
                v.classify(ACTUAL, EDGES, old, D["groups"])


if __name__ == "__main__":
    unittest.main()
