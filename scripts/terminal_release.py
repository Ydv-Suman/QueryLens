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


def notes(tag, body, assets, packages_ready=False):
    base = f"{HOME}/releases/download/{tag}/"
    rows = [
        "| Platform | Download | Size | Terminal command |",
        "| --- | --- | ---: | --- |",
    ]
    brew = "`brew install Ydv-Suman/tap/querylens`"
    scoop = ("`scoop bucket add querylens https://github.com/Ydv-Suman/homebrew-tap`"
             "<br>`scoop install querylens/querylens`")
    clients = {archive(tag, target): label for target, label in TARGETS.items()}
    order = (".dmg", ".exe", ".msi", ".deb", ".rpm", ".AppImage", ".app.tar.gz")
    desktop = {
        ".exe": "Windows (x64)", ".msi": "Windows (x64)",
        ".deb": "Linux (Debian/Ubuntu x64)", ".rpm": "Linux (Fedora/RHEL x64)",
        ".AppImage": "Linux (x64)",
    }
    downloads = []
    for name, asset in assets.items():
        if name in clients:
            platform = clients[name] + " · CLI"
            rank = len(order) + list(clients).index(name)
        elif name.startswith("QueryLens") and name.endswith(order):
            suffix = next(ext for ext in order if name.endswith(ext))
            rank = order.index(suffix)
            mac = "macOS (Apple Silicon)" if "aarch64" in name else "macOS (Intel)"
            platform = desktop.get(suffix, mac)
        else:
            continue
        downloads.append((rank, platform, name, asset["size"]))
    for _, platform, name, size in sorted(downloads):
        command = scoop if platform.startswith("Windows") else brew
        if not packages_ready:
            command += " *(pending)*"
        rows.append(f"| {platform} | [{name}]({base}{name}) | {size/1e6:.2f} MB | {command} |")

    terminal = f"""## Terminal

Install the terminal client from source on macOS, Linux or Windows with Rust and Cargo.

```sh
cargo install --locked --git {HOME}.git --tag {tag} querylens-tui
querylens
```"""
    heading = "## What's New"
    _, found, changes = body.replace("\r\n", "\n").partition(heading)
    if not found:
        changes = body
    return "\n\n".join(["\n".join(rows), terminal, heading, changes.strip()]).strip()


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
    body = current["body"]
    ready = "brew install Ydv-Suman/tap/querylens" in body and "*(pending)*" not in body
    gh("edit", tag, "--title", tag, "--notes", notes(tag, body, assets, ready))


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
    mode.add_argument("--packages-published", action="store_true")
    args = parser.parse_args()
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", args.tag):
        parser.error("Expected vMAJOR.MINOR.PATCH")
    if args.upload:
        upload(args.tag, args.upload)
    else:
        data = release(args.tag)
        if data["isDraft"] or data["isPrerelease"]:
            parser.error("Only published stable releases can update the tap")
        assets = {a["name"]: a for a in data["assets"]}
        files = downloads(args.tag, assets)
        if args.packages_published:
            gh("edit", args.tag, "--notes", notes(args.tag, data["body"], assets, True))
        else:
            manifests(args.tag, files, args.tap)
