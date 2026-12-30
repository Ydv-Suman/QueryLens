"""Package the terminal release and generate pinned Homebrew and Scoop manifests."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

REPO = "Ydv-Suman/QueryLens"
HOME = f"https://github.com/{REPO}"
TARGETS = {
    "aarch64-apple-darwin": "macOS · Apple Silicon",
    "x86_64-apple-darwin": "macOS · Intel",
    "x86_64-pc-windows-msvc": "Windows · x64",
    "x86_64-unknown-linux-gnu": "Linux · x64",
    "aarch64-unknown-linux-gnu": "Linux · ARM64",
}
CHECKSUMS = "querylens-SHA256SUMS.txt"


def gh(*args):
    return subprocess.check_output(["gh", "release", *args, "--repo", REPO], text=True)


def release(tag):
    return json.loads(gh("view", tag, "--json", "assets,body,isDraft,isPrerelease"))


def archive(tag, target):
    suffix = "zip" if "windows" in target else "tar.gz"
    return f"querylens-{tag}-{target}.{suffix}"


def downloads(tag, assets):
    files = {}
    for target in TARGETS:
        name = archive(tag, target)
        asset = assets[name]
        digest = asset.get("digest") or ""
        if not re.fullmatch(r"sha256:[0-9a-f]{64}", digest) or asset["size"] <= 0:
            raise ValueError(f"Missing verified digest for {name}")
        files[target] = (f"{HOME}/releases/download/{tag}/{name}", digest[7:])
    return files


def notes(tag, body, assets):
    header = "| Platform | Download | Size |\n| --- | --- | ---: |"
    base = f"{HOME}/releases/download/{tag}/"
    desktop = []
    for name, asset in sorted(assets.items()):
        if not name.startswith("QueryLens"):
            continue
        if name.endswith((".dmg", ".app.tar.gz")):
            platform = "macOS · " + ("Apple Silicon" if "aarch64" in name else "Intel")
            label = "DMG" if name.endswith(".dmg") else "App archive (.tar.gz)"
        elif name.endswith((".exe", ".msi")):
            platform, label = "Windows · x64", name.split(".")[-1].upper() + " installer"
        elif name.endswith((".deb", ".rpm", ".AppImage")):
            platform, label = "Linux · x64", name.split(".")[-1]
        else:
            continue
        desktop.append(f"| {platform} | [{label}]({base}{name}) | {asset['size']/1e6:.2f} MB |")

    # Preserve the hand-written desktop table and all release notes on backfill.
    body = body.replace("\r\n", "\n")
    body = re.sub(r"<!-- terminal:start -->.*?<!-- terminal:end -->\s*", "", body, flags=re.S)
    before, heading, after = body.partition("## Terminal\n")
    if not heading:
        before, heading, after = body.partition("## What's New")
    if not heading:
        before, after = "", body
    if not before.strip() and desktop:
        before = header + "\n" + "\n".join(desktop)
    rows = []
    for target, platform in TARGETS.items():
        name = archive(tag, target)
        label = "ZIP" if name.endswith(".zip") else "TAR.GZ"
        rows.append(f"| {platform} | [{label}]({base}{name}) | {assets[name]['size']/1e6:.2f} MB |")
    terminal = "\n".join([
        "<!-- terminal:start -->", "## Terminal downloads", "", header, *rows, "",
        f"[SHA-256 checksums]({base}{CHECKSUMS})", "",
        "Extract the archive and run `./querylens` on macOS or Linux, or `.\\querylens.exe` on Windows.",
        "<!-- terminal:end -->",
    ])
    return "\n\n".join(filter(None, [before.strip(), terminal, (heading + after).strip()]))


def upload(tag, directory):
    current = release(tag)
    existing = {a["name"] for a in current["assets"]}
    # A published archive may already be pinned by a package manager.
    pending = [str(directory / archive(tag, t)) for t in TARGETS if archive(tag, t) not in existing]
    if pending:
        gh("upload", tag, *pending)
    current = release(tag)
    assets = {a["name"]: a for a in current["assets"]}
    files = downloads(tag, assets)
    sums = directory / CHECKSUMS
    sums.write_text("".join(f"{digest}  {archive(tag, t)}\n" for t, (_, digest) in files.items()))
    if CHECKSUMS not in assets:
        gh("upload", tag, str(sums))
    elif assets[CHECKSUMS]["digest"] != "sha256:" + hashlib.sha256(sums.read_bytes()).hexdigest():
        raise ValueError("Existing release checksum file differs")
    gh("edit", tag, "--notes", notes(tag, current["body"], assets))


def manifests(tag, files, root):
    version = tag[1:]
    formula = [
        "class Querylens < Formula",
        '  desc "Terminal database client for SQL and NoSQL databases"',
        f'  homepage "{HOME}"',
        f'  version "{version}"',
        '  license "MIT"',
    ]
    for os, suffix in [("macos", "apple-darwin"), ("linux", "unknown-linux-gnu")]:
        formula.extend(["", f"  on_{os} do"])
        if os == "linux":
            formula.extend(['    depends_on "dbus"', '    depends_on "openssl@3"', ""])
        for arch, cpu in [("aarch64", "arm"), ("x86_64", "intel")]:
            url, digest = files[f"{arch}-{suffix}"]
            formula.extend([f"    on_{cpu} do", f'      url "{url}"', f'      sha256 "{digest}"', "    end"])
        formula.append("  end")
    formula.extend(["", "  def install", '    bin.install "querylens"', "  end", "", "  test do"])
    # The original v1.1.0 binary always enters raw mode, including for --version.
    if tag == "v1.1.0":
        formula.append('    assert_predicate bin/"querylens", :executable?')
    else:
        formula.append('    assert_equal "querylens #{version}", shell_output("#{bin}/querylens --version").strip')
    formula.extend(["  end", "end", ""])
    url, digest = files["x86_64-pc-windows-msvc"]
    scoop = {
        "version": version, "description": "QueryLens terminal database client",
        "homepage": HOME, "license": "MIT",
        "architecture": {"64bit": {"url": url, "hash": digest}}, "bin": "querylens.exe",
    }
    for folder, filename, content in [
        ("Formula", "querylens.rb", "\n".join(formula)),
        ("bucket", "querylens.json", json.dumps(scoop, indent=4) + "\n"),
    ]:
        (root / folder).mkdir(parents=True, exist_ok=True)
        (root / folder / filename).write_text(content)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("tag")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--upload", type=Path)
    mode.add_argument("--tap", type=Path)
    args = parser.parse_args()
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", args.tag):
        parser.error("Expected vMAJOR.MINOR.PATCH")
    if args.upload:
        upload(args.tag, args.upload)
    else:
        data = release(args.tag)
        if data["isDraft"] or data["isPrerelease"]:
            parser.error("Only published stable releases can update the tap")
        manifests(args.tag, downloads(args.tag, {a["name"]: a for a in data["assets"]}), args.tap)
