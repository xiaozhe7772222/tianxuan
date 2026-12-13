#!/usr/bin/env python3
"""Verify a TianXuan APK before publishing. No network or private key access."""
from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
from pathlib import Path

from apkmanifest import apk_identity


def find_apksigner() -> str:
    explicit = os.environ.get("APKSIGNER")
    if explicit:
        p = Path(explicit)
        if p.is_file() and os.access(p, os.X_OK):
            return str(p.resolve())
        raise ValueError("APKSIGNER does not name an executable")
    for name in ("ANDROID_SDK_ROOT", "ANDROID_HOME"):
        if path := os.environ.get(name):
            root = Path(path) / "build-tools"
            versions = sorted(
                (d for d in root.glob("*") if re.fullmatch(r"[0-9]+(?:\.[0-9]+)*", d.name)),
                key=lambda d: tuple(map(int, d.name.split("."))),
                reverse=True,
            )
            for version in versions:
                p = version / "apksigner"
                if p.is_file() and os.access(p, os.X_OK):
                    return str(p.resolve())
    if tool := shutil.which("apksigner"):
        return tool
    raise ValueError("Android SDK Build Tools (apksigner) required")


def verify(
    apk: Path, version: str, code: str, *, require_pin: bool = False,
    preview: bool = False, workbench: bool = False,
) -> None:
    if preview and workbench:
        raise ValueError("select exactly one preview channel")
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version) or not re.fullmatch(r"[1-9][0-9]*", code):
        raise ValueError("expected stable version and numeric versionCode")
    if not apk.is_file():
        raise ValueError("APK file not found")
    pkg, name, number = apk_identity(str(apk))
    variant = "workbench" if workbench else "dev" if preview else None
    package_id = f"top.wkbin.tianxuan.{variant}" if variant else "top.wkbin.tianxuan"
    version_name = f"{version}-{variant}" if variant else version
    if (pkg, name, str(number)) != (package_id, version_name, code):
        raise ValueError("APK package/version/versionCode do not match the selected release channel")
    p = subprocess.run(
        [find_apksigner(), "verify", "--verbose", "--print-certs", str(apk.resolve())],
        capture_output=True,
        text=True,
        timeout=120,
        check=False,
    )
    if p.returncode != 0:
        raise ValueError("apksigner could not verify this APK; do not publish")
    if not re.search(r"^Verified using v(?:2|3(?:\.[12])?) scheme .*: true\s*$", p.stdout, re.MULTILINE):
        raise ValueError("APK is missing a verified v2 or v3 signature")
    if not re.search(r"^Number of signers: 1\s*$", p.stdout, re.MULTILINE):
        raise ValueError("APK must have exactly one release signer")
    # SDK 37 prints per-scheme signer lines; earlier tools print a single #1.
    # The same cert can appear more than once, but conflicting fingerprints
    # require an explicit review rather than silently accepting either signer.
    fingerprints = {
        digest.lower() for digest in re.findall(
            r"^(?:Signer #1 |V[23](?:\.[0-9]+)? Signer(?: #1)?: )certificate SHA-256 digest: ([0-9a-fA-F]{64})[ \t]*$",
            p.stdout,
            re.MULTILINE,
        )
    }
    if len(fingerprints) != 1:
        raise ValueError("could not identify the release signer")
    actual = next(iter(fingerprints))
    expected = os.environ.get("TIANXUAN_RELEASE_CERT_SHA256", "").strip().lower()
    if require_pin and not expected:
        raise ValueError("set TIANXUAN_RELEASE_CERT_SHA256 to the approved public signing certificate digest")
    if expected and (not re.fullmatch(r"[0-9a-f]{64}", expected)
                     or actual != expected):
        raise ValueError("APK certificate does not match the configured release signer")
    print(f"Release certificate SHA-256: {actual}")
    print(f"Signed release verified: {pkg} {name} ({number})")


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("apk", type=Path)
    p.add_argument("version")
    p.add_argument("version_code")
    channel = p.add_mutually_exclusive_group()
    channel.add_argument("--preview", action="store_true", help="require the independent TianXuanDev package")
    channel.add_argument("--workbench", action="store_true", help="require the side-by-side workbench package")
    p.add_argument("--require-pin", action="store_true", help="refuse publishing without the approved certificate digest")
    a = p.parse_args()
    try:
        verify(a.apk, a.version, a.version_code, require_pin=a.require_pin, preview=a.preview, workbench=a.workbench)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        p.exit(1, f"Release verification failed: {error}\n")


if __name__ == "__main__":
    main()
