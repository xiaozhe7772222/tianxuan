#!/usr/bin/env python3
"""Offline release-gate tests; the APK and Android signing tool are independent inputs."""
import contextlib
import io
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import verify_signed_release as gate

CERT = "a" * 64
OUTPUT = (
    "Verifies\nVerified using v2 scheme (APK Signature Scheme v2): true\n"
    "Verified using v3 scheme (APK Signature Scheme v3): false\n"
    "Number of signers: 1\n"
    f"Signer #1 certificate SHA-256 digest: {CERT}\n"
)


class TestVerifier(unittest.TestCase):
    def check_apk(self, *, status=0, output=OUTPUT, package="top.wkbin.tianxuan",
                  name="0.37.0", pin="", require_pin=False, preview=False, workbench=False):
        with tempfile.TemporaryDirectory() as d:
            apk = Path(d, "release.apk")
            apk.touch()
            with patch.dict(os.environ, TIANXUAN_RELEASE_CERT_SHA256=pin), \
                    patch.object(gate, "find_apksigner", return_value="/fixture/apksigner"), \
                    patch.object(gate, "apk_identity", return_value=(package, name, 53)), \
                    patch.object(gate.subprocess, "run",
                                 return_value=subprocess.CompletedProcess([], status, output, "")) as tool, \
                    contextlib.redirect_stdout(io.StringIO()):
                gate.verify(apk, "0.37.0", "53", require_pin=require_pin, preview=preview, workbench=workbench)
                self.assertEqual(tool.call_args.args[0][1:4], ["verify", "--verbose", "--print-certs"])

    def test_signed_release_with_matching_pin(self):
        self.check_apk(pin=CERT.upper())

    def test_build_tools_37_reports_signer_per_scheme(self):
        modern = OUTPUT.replace("Signer #1 ", "V3.0 Signer: ")
        self.check_apk(pin=CERT, output=modern + f"V2.0 Signer: certificate SHA-256 digest: {CERT}\n")

    def test_conflicting_scheme_certificates_fail_closed(self):
        modern = OUTPUT.replace("Signer #1 ", "V3.0 Signer: ")
        with self.assertRaisesRegex(ValueError, "identify the release signer"):
            self.check_apk(output=modern + f"V2.0 Signer: certificate SHA-256 digest: {'b' * 64}\n")

    def test_bad_apk_signer_result(self):
        with self.assertRaisesRegex(ValueError, "could not verify"):
            self.check_apk(status=1)

    def test_wrong_package(self):
        with self.assertRaisesRegex(ValueError, "package/version"):
            self.check_apk(package="top.wkbin.tianxuan.dev")

    def test_workbench_only_accepts_its_own_identity(self):
        self.check_apk(package="top.wkbin.tianxuan.workbench", name="0.37.0-workbench", workbench=True)
        with self.assertRaisesRegex(ValueError, "package/version"):
            self.check_apk(package="top.wkbin.tianxuan.dev", name="0.37.0-dev", workbench=True)
        with self.assertRaisesRegex(ValueError, "package/version"):
            self.check_apk(package="top.wkbin.tianxuan.workbench", name="0.37.0-workbench", preview=True)

    def test_preview_channels_are_mutually_exclusive(self):
        with self.assertRaisesRegex(ValueError, "exactly one preview channel"):
            self.check_apk(preview=True, workbench=True)

    def test_multiple_signers(self):
        with self.assertRaisesRegex(ValueError, "exactly one"):
            self.check_apk(output=OUTPUT.replace("signers: 1", "signers: 2"))

    def test_missing_verified_signature(self):
        with self.assertRaisesRegex(ValueError, "missing a verified"):
            self.check_apk(output=OUTPUT.replace(": true", ": false"))

    def test_publish_requires_certificate_pin(self):
        with self.assertRaisesRegex(ValueError, "approved public signing certificate"):
            self.check_apk(require_pin=True)

    def test_wrong_signing_certificate(self):
        with self.assertRaisesRegex(ValueError, "configured release signer"):
            self.check_apk(pin="b" * 64)


if __name__ == "__main__":
    unittest.main()
