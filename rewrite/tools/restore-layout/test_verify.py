#!/usr/bin/env python3
"""Local negative controls. Synthetic archives are in-memory only."""
import io
import sys
import tarfile
import unittest
from pathlib import Path as P

sys.path.insert(0, str(P(__file__).resolve().parent))
import verify as v


def archive(patch=None):
    names = [
        (".", None),
        ("./README.txt", v.r.COMMIT.encode() + b" Not an APK"),
        ("./SHA256SUMS", b"external digest"),
        ("./aot", None),
        ("./aot/example", b"x"),
    ]
    if patch:
        patch(names)
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as fake:
        for name, payload in names:
            item = tarfile.TarInfo(name)
            if payload is None:
                item.type = tarfile.DIRTYPE
            elif payload == "link":
                item.type = tarfile.SYMTYPE
                item.linkname = "./SHA256SUMS"
            else:
                item.size = len(payload)
            fake.addfile(item, io.BytesIO(payload) if item.isfile() else None)
    buf.seek(0)
    with tarfile.open(fileobj=buf, mode="r:") as stream:
        return v.capsule_members(stream, {"aot/example": v.r.sha(b"x")}, b"external digest", {})


class Payload(unittest.TestCase):
    def test_exact_members(self):
        self.assertEqual(archive(), 1)

    def test_no_repeated_names(self):
        self.assertRaisesRegex(ValueError, "duplicate", archive, lambda a: a.append(a[-1]))

    def test_no_hidden_file(self):
        self.assertRaisesRegex(ValueError, "extra", archive, lambda a: a.append(("./unexpected", b"y")))

    def test_path_and_links(self):
        for name in ("../bad", ".//bad", "/bad", "./aot/../example", "a\\b", "a//b"):
            with self.subTest(name=name):
                self.assertRaisesRegex(ValueError, "unsafe", archive, lambda a: a.append((name, b"x")))
        self.assertRaisesRegex(ValueError, "plain file", archive,
                               lambda a: a.__setitem__(-1, ("./aot/example", "link")))

    def test_lost_file_or_directory(self):
        for index in (-1, -2):
            self.assertRaisesRegex(ValueError, "missing", archive, lambda a: a.pop(index))

    def test_modified_payload(self):
        self.assertRaisesRegex(ValueError, "bytes differ", archive,
                               lambda a: a.__setitem__(-1, ("./aot/example", b"y")))

    def test_no_self_attestation(self):
        self.assertRaisesRegex(ValueError, "embedded manifest", archive,
                               lambda a: a.__setitem__(2, ("./SHA256SUMS", b"tampered sums")))


class Snapshot(unittest.TestCase):
    OLD = [dict(path="central/a", bytes=1), dict(path="central/b", bytes=2)]

    def test_ignore_row_order(self):
        self.assertTrue(v.comparison(self.OLD, list(reversed(self.OLD)))["sameMissingSet"])

    def test_same_size_swap_is_not_same_snapshot(self):
        result = v.comparison(self.OLD, [self.OLD[0], dict(path="central/c", bytes=2)])
        self.assertEqual(result["recovered"], ["central/b"])
        self.assertEqual(result["newlyMissing"], ["central/c"])
        self.assertFalse(result["sameMissingSet"])

    def test_changed_size_and_duplicate_rejected(self):
        self.assertRaisesRegex(ValueError, "metadata drift", v.comparison, self.OLD, [dict(path="central/b", bytes=1)])
        self.assertRaisesRegex(ValueError, "duplicate", v.comparison, self.OLD, self.OLD * 2)

    def test_complete_is_drift_too(self):
        result = v.comparison(self.OLD, [])
        self.assertFalse(result["sameMissingSet"])
        self.assertEqual(result["stillMissing"], 0)
        self.assertEqual(len(result["recovered"]), 2)


class Layout(unittest.TestCase):
    def test_all_mapped_installs(self):
        table = v.checked(v.HERE / "install-map.tsv", v.MAP)
        matrix = list(v.csv.DictReader(table.read_text().splitlines(), delimiter="\t"))
        self.assertEqual(len({row["archive"] for row in matrix}), 12)
        self.assertEqual(sum(int(row["files"]) for row in matrix), 43887)
        self.assertEqual(sum(int(row["links"]) for row in matrix), 244)
        self.assertEqual([row["alias"] for row in matrix if row["prefix"] == "."], ["android"])

    def test_dart_uri_with_build_tag(self):
        self.assertEqual(v.as_uri(P("/sdk file/dep-0.3.3+1")), "file:///sdk%20file/dep-0.3.3+1")

    def test_stale_absolute_roots_rejected(self):
        old = dict(configVersion=2, generatorVersion="3.14.3", flutterVersion="3.50.3",
                   flutterRoot="file:///old", pubCache="file:///pub")
        self.assertRaisesRegex(ValueError, "stale", v.check_config, old, P("/new"), P("/pub"), {})

    def test_lock_rejects_name_or_origin_change(self):
        lock = ('  x:\n    dependency: transitive\n    description:\n      name: x\n'
                '      sha256: "' + "1" * 64 + '"\n      url: "https://pub.dev"\n'
                '    source: hosted\n    version: "1.0.0+1"\n')
        self.assertEqual(v.hosted(lock, 1)["x"][0], "x-1.0.0+1")
        for raw in (lock.replace("name: x", "name: y"), lock.replace("pub.dev", "else.invalid"), lock * 2):
            self.assertRaises(ValueError, v.hosted, raw, 1)


if __name__ == "__main__":
    unittest.main()
