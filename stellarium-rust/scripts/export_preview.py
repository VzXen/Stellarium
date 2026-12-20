"""Package a Trunk --release --features pages build without repository files.

Run from stellarium-rust after building with Cargo path remapping:
  $env:RUSTFLAGS="--remap-path-prefix=$env:USERPROFILE=/build"
  trunk build --release --public-url ./ --features pages --dist target/pages-dist
  python scripts/export_preview.py target/pages-dist target/preview
The pages directory holds the publishable site. The separate design directory
has screen entry points for testing the mobile and desktop layouts locally.
"""
import argparse
import base64
import hashlib
import json
import re
import shutil
import subprocess
from pathlib import Path

APP = Path(__file__).resolve().parents[1]


def write(path, content):
    path.parent.mkdir(exist_ok=True, parents=True)
    path.write_text(content, encoding="utf-8", newline="\n")


def copy(path, dest):
    dest.parent.mkdir(exist_ok=True, parents=True)
    shutil.copyfile(path, dest)


def dependency_notices():
    data = subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--offline",
         "--filter-platform", "wasm32-unknown-unknown"], cwd=APP
    )
    notices = {}
    for package in json.loads(data)["packages"]:
        if not package["source"]:
            continue
        folder = Path(package["manifest_path"]).parent
        name = f'{package["name"]} {package["version"]}'
        files = []
        if "Apache-2.0" in package["license"]:
            notices.setdefault("Apache License 2.0 (see LICENSE.txt).", []).append(name)
        else:
            files.append("LICENSE-MIT" if (folder / "LICENSE-MIT").exists() else "LICENSE")
        if "Unicode-3.0" in package["license"]:
            files.append("LICENSE-UNICODE")
        for filename in files:
            text = (folder / filename).read_text(encoding="utf-8").strip()
            notices.setdefault(text, []).append(name)
    return "\n\n".join(", ".join(names) + "\n\n" + text for text, names in notices.items())


def export_pages(build, site):
    wasm, = build.glob("*.wasm")
    binary = wasm.read_bytes()
    if b"stellarium.preview.pref." not in binary or b"stellarium.pref." in binary:
        raise ValueError("Build with --features pages for isolated local storage")
    if re.search(rb"(?i)[a-z]:[\\/]users[\\/]|/(users|home)/[^/]+/\.cargo", binary):
        raise ValueError("Remap user paths with --remap-path-prefix before packaging")
    assets = ["index.html", "favicon.svg", "ui/sky.webp", "ui/js/app.js",
              "ui/css/foundation.css", "ui/css/shared.css", "ui/css/dashboard.css",
              "ui/css/workspace.css", "phone/index.html", "phone/frame.css", "phone/frame.js"]
    for pattern in ("stellarium-*.js", "stellarium-*.wasm", "styles-*.css",
                    "gamespace-*.css", "fonts/*.woff2"):
        required = list(build.glob(pattern))
        if not required:
            raise FileNotFoundError(pattern)
        assets.extend(p.relative_to(build).as_posix() for p in required)
    for name in assets:
        copy(build / name, site / name)
    copy(APP.parent / "LICENSE", site / "LICENSE.txt")
    copy(APP / "fonts/OFL.txt", site / "fonts/OFL.txt")
    notices = (APP.parent / "NOTICE.md").read_text(encoding="utf-8")
    write(site / "NOTICE.txt", notices + "\n\n## Web build dependencies\n\n" + dependency_notices() + "\n")
    write(site / ".nojekyll", "")
    html = (site / "index.html").read_text(encoding="utf-8")
    for name, expected in re.findall(r'href="\./([^"]+)"[^>]* integrity="sha384-([^"]+)"', html):
        actual = hashlib.sha384((site / name).read_bytes()).digest()
        if base64.b64encode(actual).decode() != expected:
            raise ValueError(f"Bad resource integrity: {name}")
    print(f"Pages: {len(assets) + 4} files in {site}")


def export_screens(site, design):
    # Preserve the complete application for each entry so search, settings
    # and back navigation still work. Share the binary and all other assets.
    source = (site / "index.html").read_text(encoding="utf-8")
    # These entries already provide dedicated phone and desktop views.
    source = re.sub(r'<a [^>]*href="phone/">.*?</a>', '', source)
    screens = re.findall(r'data-screen="([\w-]+)"', source)
    platforms = ["mobile", "desktop"]
    source = source.replace('href="favicon.svg"', 'href="../favicon.svg"')
    source = source.replace('href="./" hidden', 'href="" hidden')
    # All of the live screens are present in each entry. Combine their common
    # styles in cascade order, and query the width of the local review canvas.
    styles = re.findall(r'<link rel="stylesheet" href="([^"]+)"', source)
    source = re.sub(r'<link rel="stylesheet"[^>]+>\s*', "", source)
    copy(site / "ui/css/foundation.css", design / "css/foundation.css")
    shared = []
    for path in styles:
        if path.endswith("/foundation.css"):
            continue
        css = (site / path).read_text(encoding="utf-8").replace("../../fonts/", "../fonts/")
        css = re.sub(r'url\((["\']?)fonts/', r'url(\1../fonts/', css)
        css = re.sub(r'@media (?=\((?:min|max)-(?:width|height))', '@container review ', css)
        shared.append(re.sub(r'(?<=\d)vw\b', 'cqw', css))
    shared.append(".stage { container: review / size; margin-inline: auto; max-width: var(--canvas); }")
    write(design / "css/shared.css", "\n".join(shared))
    source = source.replace('<script defer src="ui/js/app.js"></script>', """
<link rel="stylesheet" href="../css/foundation.css">
<link rel="stylesheet" href="../css/shared.css">
<link rel="stylesheet" href="../css/SCREEN_KEY.css">
<script defer src="../js/app.js"></script>""")
    source = re.sub(r"(['\"])\./(stellarium-[^'\"]+\.(js|wasm))", r"\1../js/\2", source)
    for path in site.rglob("*"):
        if path.is_dir() or path.name in {"index.html", ".nojekyll"} or path.suffix == ".css" or path.parent == site / "phone":
            continue
        name = path.relative_to(site)
        if name.parts[0] == "ui":
            name = name.relative_to("ui")
        elif path.suffix in {".js", ".wasm"}:
            name = Path("js") / path.name
        copy(path, design / name)
    entries = []
    for device in platforms:
        for screen in screens:
            key = f"{device}-{screen}"
            entries.append(key)
            page = source.replace('id="app"', f'id="app" data-start="{screen}"', 1)
            write(design / "html" / f"{key}.html", page.replace("SCREEN_KEY", key))
            width = "390px" if device == "mobile" else "1440px"
            write(design / "css" / f"{key}.css",
                  f':root {{ --canvas: {width}; }} /* {screen} */\n')
    manifest = {"app": "stellarium", "platforms": platforms, "screens": entries,
                "sharedCss": ["foundation.css", "shared.css"]}
    for folder in ("html", "css", "js"):
        manifest[folder] = sorted(p.name for p in (design / folder).glob(f"*.{folder}"))
    manifest["sharedJs"] = manifest["js"]
    manifest["assets"] = sorted(p.relative_to(design).as_posix() for p in design.rglob("*")
                                if p.is_file() and p.suffix not in {".html", ".css", ".js"})
    write(design / "manifest.json", json.dumps(manifest, indent=2) + "\n")
    for file in design.rglob("*"):
        if file.suffix not in {".html", ".css"}:
            continue
        text = file.read_text(encoding="utf-8")
        for ref in re.findall(r'(?:href=|src=|url\()["\']?([^"\')\s]+)', text):
            if ref.startswith(("#", "%23", "data:", "https:", "http:")):
                continue
            if not (file.parent / ref).is_file():
                raise FileNotFoundError(f"{file.name}: {ref}")
    print(f"Design: {len(entries)} screen entries in {design}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    export_pages(args.build, args.output / "pages")
    export_screens(args.output / "pages", args.output / "stellarium-design")
