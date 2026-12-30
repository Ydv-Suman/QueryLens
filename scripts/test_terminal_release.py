import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import terminal_release as tr


class TerminalRelease(unittest.TestCase):
    def setUp(self):
        self.tag = "v1.1.0"
        self.assets = {
            tr.archive(self.tag, t): {"size": 1234567, "digest": "sha256:" + str(i) * 64}
            for i, t in enumerate(tr.TARGETS)
        }

    def test_preserves_original_release_and_repeated_runs(self):
        original = "| Platform | Download | Size |\n| macOS | DMG | 10 MB |\n\n## Terminal\n\nCargo\n\n## What's New\n\nChanges"
        body = tr.notes(self.tag, original, self.assets)
        self.assertEqual(body, tr.notes(self.tag, body, self.assets))
        self.assertTrue(body.startswith("| Platform"))
        self.assertEqual(body.count("1.23 MB"), 5)
        self.assertTrue(body.endswith("## What's New\n\nChanges"))
        self.assertEqual(body.count("## Terminal"), 1)
        self.assertIn("--tag v1.1.0 querylens-tui", body)
        self.assertIn("| Terminal command |", body)
        self.assertIn("*(pending)*", body)
        ready = tr.notes(self.tag, body, self.assets, packages_ready=True)
        self.assertNotIn("*(pending)*", ready)
        self.assertIn("brew install Ydv-Suman/tap/querylens", ready)
        self.assertIn("scoop install querylens/querylens", ready)

    def test_new_release_and_manifests(self):
        self.assets["QueryLens_1.1.0_x64.dmg"] = {"size": 12300000}
        body = tr.notes(self.tag, "## What's New\n\nNew features", self.assets)
        self.assertIn("12.30 MB", body)
        self.assertIn("[QueryLens_1.1.0_x64.dmg](", body)
        self.assertEqual(body, tr.notes(self.tag, body, self.assets))
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            files = tr.downloads(self.tag, self.assets)
            tr.manifests(self.tag, files, root)
            formula = (root / "Formula/querylens.rb").read_text()
            scoop = json.loads((root / "bucket/querylens.json").read_text())
            for target, (url, digest) in files.items():
                if "windows" in target:
                    self.assertEqual(scoop["architecture"]["64bit"], {"url": url, "hash": digest})
                else:
                    self.assertIn(url, formula)
                    self.assertIn(digest, formula)

    def test_reject_missing_digest(self):
        next(iter(self.assets.values()))["digest"] = None
        with self.assertRaises(ValueError):
            tr.downloads(self.tag, self.assets)

    def test_backfill_never_replaces_published_archives(self):
        assets = [dict(name=name, **asset) for name, asset in self.assets.items()]
        with TemporaryDirectory() as tmp, patch.object(tr, "release", return_value={"assets": assets, "body": "Original"}), patch.object(tr, "gh") as gh:
            tr.upload(self.tag, Path(tmp))
            calls = [c.args for c in gh.call_args_list if c.args[0] == "upload"]
            self.assertEqual(calls, [("upload", self.tag, str(Path(tmp) / tr.CHECKSUMS))])
            self.assertEqual(len((Path(tmp) / tr.CHECKSUMS).read_text().splitlines()), 5)
