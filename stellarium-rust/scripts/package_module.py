#!/usr/bin/env python3
"""Package Stellarium.apk into flashable KernelSU/Magisk module zips.

Usage: package_module.py <apk> [version] [version-code] [arch ...]

Each zip contains the daemons for exactly one CPU architecture. Stellarium
now ships 64-bit only, so the default is one arm64-v8a zip whose name has no
architecture suffix. Pass explicit arch arguments (arm64-v8a, armeabi-v7a) to
build extra variants; only then does the name include the architecture.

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

ARCH_BINARIES = {
    "arm64-v8a": (
        "sys.azenith-service",
        "sys.azenith-profilesettings",
        "sys.azenith-rianixiathermalcore",
        "sys.azenith-appmonitoring",
    ),
    "armeabi-v7a": (
        "sys.azenith-service",
        "sys.azenith-profilesettings",
        "sys.azenith-rianixiathermalcore",
        "sys.azenith-appmonitoring",
    ),
}

# Files customize.sh extracts with verify.sh's extract() helper. Every one of
# them needs a matching .sha256 entry next to it in the zip. The per-arch
# daemons are appended below; the other architecture is not packaged at all.
SHARED_SIDECAR_FILES = [
    "service.sh",
    "post-fs-data.sh",
    "action.sh",
    "cleanup.sh",
    "module.prop",
    "uninstall.sh",
    "azenithApplist.json",
    "module.banner.jpg",
    "Stellarium.apk",
]


def fail(message: str) -> "NoReturn":
    raise SystemExit(f"error: {message}")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def build(apk: Path, version: str, code: str, arch: str, include_arch: bool) -> Path:
    binaries = ARCH_BINARIES[arch]

    if STAGE.exists():
        shutil.rmtree(STAGE)
    shutil.copytree(META, STAGE)
    shutil.copy2(apk, STAGE / "Stellarium.apk")

    # Drop the other architecture completely, including its old sidecars.
    for other in ARCH_BINARIES:
        if other != arch:
            shutil.rmtree(STAGE / "libs" / other, ignore_errors=True)

    # customize.sh reads this before touching the libs tree so flashing the
    # wrong download fails with a clear message instead of a checksum error.
    # Write bytes: the comparison in customize.sh must not see a stray CR.
    (STAGE / "module.arch").write_bytes(arch.encode("ascii") + b"\n")

    sidecar_files = SHARED_SIDECAR_FILES + [
        f"libs/{arch}/{binary}" for binary in binaries
    ]
    for relative in sidecar_files:
        target = STAGE / relative
        if not target.is_file():
            fail(f"required module file missing: {relative}")
        sidecar = target.with_name(target.name + ".sha256")
        sidecar.write_text(sha256(target) + "\n", encoding="ascii")

    suffix = f"-{arch}" if include_arch else ""
    out = ROOT / f"Stellarium-App-{version}-{code}{suffix}.zip"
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

    return out


def main() -> None:
    if len(sys.argv) < 2:
        fail("usage: package_module.py <apk> [version] [version-code] [arch ...]")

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

    arches = sys.argv[4:] or ["arm64-v8a"]
    for arch in arches:
        if arch not in ARCH_BINARIES:
            fail(f"unsupported architecture: {arch} (use {', '.join(ARCH_BINARIES)})")

    if not (META / "module.prop").is_file():
        fail(f"module metadata missing: {META}")

    include_arch = len(arches) > 1
    for arch in arches:
        out = build(apk, version, code, arch, include_arch)
        print(f"{out} ({out.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
