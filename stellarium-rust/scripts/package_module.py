#!/usr/bin/env python3
"""Package Stellarium.apk into a flashable KernelSU/Magisk module zip.

Usage: package_module.py <apk> [version] [version-code]

The module metadata lives in ../module. The APK is copied to Stellarium.apk
so customize.sh can install it on first flash and action.sh can reinstall it.

The AZenith daemons verify module.prop at runtime. Its exact `version=` string
and `name=Stellarium` are part of that contract, so the prop is shipped as-is;
only the outer artifact name uses the app version and commit count. Hash
sidecars are regenerated here because validate.sh checks every extracted file.
"""

from __future__ import annotations

import hashlib
import os
import shutil
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
META = ROOT / "module"
STAGE = ROOT / "target" / "module-stage"

# Files customize.sh extracts with verify.sh's extract() helper. Every one of
# them needs a matching .sha256 entry next to it in the zip.
SIDECAR_FILES = [
    "service.sh",
    "post-fs-data.sh",
    "action.sh",
    "cleanup.sh",
    "module.prop",
    "uninstall.sh",
    "azenithApplist.json",
    "module.banner.jpg",
    "Stellarium.apk",
    "libs/arm64-v8a/sys.azenith-service",
    "libs/arm64-v8a/sys.azenith-profilesettings",
    "libs/arm64-v8a/sys.azenith-rianixiathermalcore",
    "libs/arm64-v8a/sys.azenith-appmonitoring",
    "libs/armeabi-v7a/sys.azenith-service",
    "libs/armeabi-v7a/sys.azenith-profilesettings",
    "libs/armeabi-v7a/sys.azenith-rianixiathermalcore",
    "libs/armeabi-v7a/sys.azenith-appmonitoring",
]


def fail(message: str) -> "NoReturn":
    raise SystemExit(f"error: {message}")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main() -> None:
    if len(sys.argv) < 2:
        fail("usage: package_module.py <apk> [version] [version-code]")

    apk = Path(sys.argv[1])
    if not apk.is_absolute():
        apk = (Path.cwd() / apk).resolve()
    if not apk.is_file():
        fail(f"APK not found: {apk}")

    version = (
        sys.argv[2]
        if len(sys.argv) > 2
        else (ROOT / "version").read_text(encoding="utf-8")
    ).strip()
    code = (
        sys.argv[3]
        if len(sys.argv) > 3
        else os.environ.get("STELLARIUM_VERSION_CODE", "571")
    ).strip()

    if not (META / "module.prop").is_file():
        fail(f"module metadata missing: {META}")

    if STAGE.exists():
        shutil.rmtree(STAGE)
    shutil.copytree(META, STAGE)
    shutil.copy2(apk, STAGE / "Stellarium.apk")

    # Old upstream sidecars are meaningless after the scripts and prop were
    # adapted. Replace every one we rely on with a hash of the staged file.
    for relative in SIDECAR_FILES:
        target = STAGE / relative
        if not target.is_file():
            fail(f"required module file missing: {relative}")
        sidecar = target.with_name(target.name + ".sha256")
        sidecar.write_text(sha256(target) + "\n", encoding="ascii")

    out = ROOT / f"Stellarium-App-{version}-{code}.zip"
    if out.exists():
        out.unlink()

    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for path in sorted(STAGE.rglob("*")):
            if not path.is_file():
                continue
            arcname = path.relative_to(STAGE).as_posix()
            info = zipfile.ZipInfo.from_file(path, arcname)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.date_time = (2026, 1, 1, 0, 0, 0)
            mode = 0o755 if path.suffix == ".sh" or path.name == "update-binary" else 0o644
            info.external_attr = (0o100000 | mode) << 16
            zf.writestr(info, path.read_bytes())

    print(f"{out} ({out.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
