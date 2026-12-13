"""Local regression checks. No SDK, package, signer, secrets, or network."""
import collections
import json
import struct
import sys
import tempfile
import unittest
from pathlib import Path as P
from unittest.mock import patch

HERE = P(__file__).resolve().parent
sys.path.insert(0,str(HERE))
import offline as lane

ROOT = HERE.parents[1]


class Receipts(unittest.TestCase):
    def test_receipts(self):
        ev = lane.receipts(ROOT)
        self.assertEqual([len(lane.rows(p/"RECEIPTS.sha256"))+1 for p in ev], [10,12,11])
        current = ROOT/lane.EVIDENCE
        self.assertEqual(len(lane.rows(current/"RECEIPTS.sha256")),10)
        self.assertEqual(lane.digest(current/"input-check.json"),lane.CHECK)
        attempt = json.loads((current/"attempt.json").read_text())
        self.assertEqual((attempt["passed"],attempt["apk"],attempt["gradleStarted"]), (342,None,False))

    def test_published_gap_rows_match_old_pins(self):
        old,_,_ = lane.receipts(ROOT)
        ref = {}
        for line in (old/"mirror.sha256.tsv").read_text().splitlines():
            h,n,url = line.split("\t")
            repo, = [k for k,p in lane.REPOS.items() if url.startswith(p)]
            rel=url[len(lane.REPOS[repo]):]
            v=rel.split("/")
            ref[repo+"/"+rel] = (".".join(v[:-3])+":"+v[-3]+":"+v[-2],n,h)
        table=HERE/"missing-018.tsv"
        self.assertEqual(lane.digest(table),"291d07a0e3a25e10e469e04902f7b97a201944a87cdf1207c830245427685af5")
        seen=set()
        classes=collections.Counter()
        total=0
        for s in table.read_text().splitlines()[1:]:
            scope,name,n,h,rel=s.split("\t")
            self.assertNotIn(rel,seen)
            self.assertEqual(ref[rel],(name,n,h))
            seen.add(rel); total+=int(n); classes[scope]+=1
        self.assertEqual((len(seen),total),(374,196779469))
        self.assertEqual(classes,{"unproven":341,"agp-runtime":14,"plugin-marker":6,
                                  "dsl-runtime":8,"flutter-implementation":5})

    def test_hash_pins_reject_duplicate_and_parent_paths(self):
        with tempfile.TemporaryDirectory() as d:
            p=P(d)/"index"
            for tail in ("../x","/x","a/../x","x\n"+"a"*64+"  x"):
                p.write_text("a"*64+"  "+tail+"\n")
                with self.assertRaises(ValueError):
                    lane.rows(p)

    def test_existing_output_preserved(self):
        with tempfile.TemporaryDirectory() as d:
            p=P(d)/"input"
            p.write_text("original")
            with self.assertRaises(ValueError):
                lane.fresh(P(d))
            self.assertEqual(p.read_text(),"original")


class LogChecks(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.base=P(self.tmp.name)
        self.testfile=self.base/"test/a_test.dart"
        self.testfile.parent.mkdir()
        self.testfile.touch()
        self.log=self.base/"log"
        self.lines=["00:00 +0: loading "+str(self.testfile),"00:01 +0: "+str(self.testfile)+": sample",
                    "00:01 +1: All tests passed!"]

    def parse(self, lines):
        self.log.write_text("\n".join(lines)+"\n")
        return lane.cases(self.log,self.base,"test","ui",1)

    def test_only_exact_case_names(self):
        self.assertEqual(self.parse(self.lines),{("ui","test/a_test.dart","sample","pass")})

    def test_partial_duplicate_wrong_file_or_unstable_totals_block(self):
        a,b,c=self.lines
        for fixture in ([a,b], [a,b,c,c], [a,b,b,c], [a,b.replace("a_test","b_test"),c],
                        [a,b,c.replace("+1","+2")], [a,b,"00:01 +0 -1: Some tests failed."]):
            with self.assertRaises(ValueError):
                self.parse(fixture)

    def test_not_loaded_file_blocks(self):
        (self.testfile.parent/"b_test.dart").touch()
        with self.assertRaises(ValueError):
            self.parse(self.lines)


class ArchiveChecks(unittest.TestCase):
    def test_elf_limits(self):
        data=bytearray(120)
        data[:6]=b"\x7fELF\x02\x01"
        struct.pack_into("<H",data,18,183)
        struct.pack_into("<Q",data,32,64)
        struct.pack_into("<HH",data,54,56,1)
        struct.pack_into("<IIQQQQQQ",data,64,1,4,0,0,0,120,120,16384)
        self.assertEqual(lane.verify_elf(data),[16384])
        for offset,value in [(112,4096),(112,24576),(80,1),(96,121),(104,119),(64,0)]:
            bad=data.copy()
            struct.pack_into("<Q",bad,offset,value)
            with self.assertRaises(ValueError):
                lane.verify_elf(bad)

    def test_signer_parser_only(self):
        line="Signer #1 certificate SHA-256 digest: "+lane.CERT+"\n"
        sample="Verified using v2 scheme (APK Signature Scheme v2): true\nNumber of signers: 1\n"+line
        lane.signer_output(sample)
        for bad in (sample+line, sample.replace("true","false"), sample.replace(lane.CERT,"a"*64),
                    sample.replace("signers: 1","signers: 2")):
            with self.assertRaises(ValueError):
                lane.signer_output(bad)

    def test_wrong_archive_never_launches_tools(self):
        old=lane.receipts(ROOT)[1]
        with tempfile.TemporaryDirectory() as d, patch.object(lane,"launch") as cmd:
            p=P(d)/"invalid"
            p.write_bytes(b"not an APK")
            with self.assertRaises(ValueError):
                lane.verify_016(p,{},old)
            cmd.assert_not_called()


if __name__=="__main__":
    if len(sys.argv)==3 and sys.argv[1]=="--rewrite":
        ROOT=P(sys.argv[2]).resolve()
        del sys.argv[1:]
    unittest.main(verbosity=2)
