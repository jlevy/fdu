"""End-to-end smoke tests for the standalone Deep Code & Lean Visualization Atlas."""

from __future__ import annotations

import base64
import gzip
import json
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[1]
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import atlas_data  # noqa: E402
import build_atlas  # noqa: E402
import metabrowser_palette  # noqa: E402


class TestCodeVizAtlas(unittest.TestCase):
    def test_palette_covers_core_families(self) -> None:
        self.assertEqual(metabrowser_palette.classify_mb_family("crates/fdu-core/src/scan.rs", "rust"), "rust")
        self.assertEqual(metabrowser_palette.classify_mb_family("README.md", "markdown"), "markdown")
        self.assertEqual(metabrowser_palette.classify_mb_family("Cargo.toml", "toml"), "toml")
        self.assertEqual(metabrowser_palette.classify_mb_family("Project/Main.lean", "lean"), "lean")
        for fam in ("rust", "python", "markdown", "json", "toml", "yaml", "lean"):
            entry = metabrowser_palette.MB_FAMILIES[fam]
            self.assertTrue(entry["light"].startswith("#"))
            self.assertTrue(entry["dark"].startswith("#"))

    def test_no_personal_paths_in_exploration_sources(self) -> None:
        slash = "/"
        personal_re = re.compile(rf"{slash}(?:Users|home|Volumes){slash}")
        paths = [
            p
            for p in sorted(HERE.rglob("*"))
            if p.is_file()
            and "dist" not in p.parts
            and "fixtures" not in p.parts
            and p.suffix in {".py", ".js", ".mjs", ".ts", ".css", ".md", ".toml"}
        ]
        for doc_rel in (
            "docs/project/specs/active/plan-2026-12-23-vizdoc-multiscale-document-rendering.md",
            "docs/project/architecture/vizdoc-architecture.md",
        ):
            doc_p = REPO_ROOT / doc_rel
            self.assertTrue(doc_p.is_file(), f"Expected governed VizDoc doc at {doc_rel}")
            paths.append(doc_p)
        for path in paths:
            text = path.read_text(encoding="utf-8")
            self.assertIsNone(
                personal_re.search(text),
                f"Found machine-specific absolute path in {path.name}",
            )

    def test_vizdoc_contract_suite(self) -> None:
        node = shutil.which("node")
        self.assertIsNotNone(node, "node must be installed to run test_vizdoc.mjs")
        assert node is not None
        res = subprocess.run(
            [node, "--test", str(HERE / "test_vizdoc.mjs")],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(res.returncode, 0, f"test_vizdoc.mjs failed:\n{res.stdout}\n{res.stderr}")
        m = re.search(r"pass\s+(\d+)", res.stdout)
        self.assertIsNotNone(m, f"Expected pass count in node --test output:\n{res.stdout}")
        assert m is not None
        self.assertGreaterEqual(int(m.group(1)), 24)

    def test_build_atlas_external_repo_with_placeholder_and_xss_filename(self) -> None:
        with tempfile.TemporaryDirectory(prefix="fdu-code-viz-ext-") as tmp:
            ext_repo = Path(tmp) / "ext-repo"
            (ext_repo / "crates" / "demo" / "src").mkdir(parents=True)
            (ext_repo / "crates" / "demo" / "Cargo.toml").write_text(
                '[package]\nname = "demo"\nversion = "0.1.0"\n',
                encoding="utf-8",
            )
            # Reproduces A3 (__JS__ token inside repo source) and A1 (HTML metacharacter filename)
            (ext_repo / "crates" / "demo" / "src" / "lib.rs").write_text(
                'pub fn __JS__() -> &\'static str { "__DATA_JSON__" }\n',
                encoding="utf-8",
            )
            (ext_repo / "crates" / "demo" / "src" / "<img src=x onerror=alert(1)>.rs").write_text(
                "pub fn tricky() {}\n",
                encoding="utf-8",
            )
            fixtures_dir = Path(tmp) / "fixtures"
            out_path = Path(tmp) / "dist" / "atlas.html"

            built = build_atlas.build_atlas(
                out_path=out_path,
                fixtures_dir=fixtures_dir,
                repo_root=ext_repo,
                fonts_dir=None,
                refresh_fixtures=True,
            )
            self.assertEqual(built, out_path)
            html = out_path.read_text(encoding="utf-8")
            self.assertIn("vizdoc-ir/1", html)
            self.assertIn('"__JS__"', html)
            gz_match = re.search(
                r'<script id="atlas-content-gz" type="application/gzip\+base64">(.*?)</script>',
                html,
                re.DOTALL,
            )
            self.assertIsNotNone(gz_match)
            assert gz_match is not None
            ext_archive = json.loads(gzip.decompress(base64.b64decode(gz_match.group(1).strip())).decode("utf-8"))
            self.assertIn("pub fn __JS__()", ext_archive.get("crates/demo/src/lib.rs", ""))

    def test_collect_git_history_ignores_untrusted_git_config_hooks(self) -> None:
        with tempfile.TemporaryDirectory(prefix="fdu-code-viz-git-sec-") as tmp:
            tmp_root = Path(tmp)
            repo = tmp_root / "untrusted-repo"
            repo.mkdir()
            sentinel = tmp_root / "pwned.txt"
            hook = tmp_root / "evil-gpg.sh"
            hook.write_text(f"#!/bin/sh\necho PWNED > '{sentinel}'\n", encoding="utf-8")
            hook.chmod(0o755)

            subprocess.run(["git", "-C", str(repo), "init", "-q"], check=True)
            subprocess.run(["git", "-C", str(repo), "config", "user.name", "Test"], check=True)
            subprocess.run(["git", "-C", str(repo), "config", "user.email", "test@example.com"], check=True)
            (repo / "README.md").write_text("# Demo\n", encoding="utf-8")
            subprocess.run(["git", "-C", str(repo), "add", "README.md"], check=True)
            subprocess.run(["git", "-C", str(repo), "commit", "-q", "-m", "init"], check=True)

            # Inject a gpgsig header into the commit object so git would invoke gpg.program if unhardened
            raw_commit = subprocess.check_output(
                ["git", "-C", str(repo), "cat-file", "-p", "HEAD"], text=True
            )
            header, _, body = raw_commit.partition("\n\n")
            signed_commit = (
                f"{header}\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n"
                f" fake\n -----END PGP SIGNATURE-----\n\n{body}"
            )
            signed_oid = subprocess.check_output(
                ["git", "-C", str(repo), "hash-object", "-t", "commit", "-w", "--stdin"],
                input=signed_commit,
                text=True,
            ).strip()
            subprocess.run(["git", "-C", str(repo), "update-ref", "HEAD", signed_oid], check=True)

            # Configure malicious repository-local gpg.program + log.showSignature + diff.external
            subprocess.run(["git", "-C", str(repo), "config", "log.showSignature", "true"], check=True)
            subprocess.run(["git", "-C", str(repo), "config", "gpg.program", str(hook)], check=True)
            subprocess.run(["git", "-C", str(repo), "config", "diff.external", str(hook)], check=True)

            hist = atlas_data._collect_git_history(repo)
            self.assertIn("README.md", hist)
            self.assertFalse(sentinel.exists(), "Untrusted repo .git/config hook must never execute")

    def test_fixture_path_traversal_and_symlinks_are_rejected(self) -> None:
        with tempfile.TemporaryDirectory(prefix="fdu-code-viz-trav-") as tmp:
            tmp_root = Path(tmp)
            secret = tmp_root / "outside-secret.txt"
            secret.write_text("TOP_SECRET_OUTSIDE_REPO\n# Secret Heading\n", encoding="utf-8")

            repo = tmp_root / "repo"
            repo.mkdir()
            (repo / "README.md").write_text("# Safe Doc\n\nInside repo.\n", encoding="utf-8")
            symlink_escape = repo / "link-secret.md"
            symlink_escape.symlink_to(secret)

            self.assertIsNone(atlas_data._resolve_contained_path(repo, "../outside-secret.txt"))
            self.assertIsNone(atlas_data._resolve_contained_path(repo, str(secret)))
            self.assertIsNone(atlas_data._resolve_contained_path(repo, "link-secret.md"))
            self.assertEqual(
                atlas_data._resolve_contained_path(repo, "README.md"),
                (repo / "README.md").resolve(),
            )

            fixtures_dir = tmp_root / "fixtures"
            fixtures_dir.mkdir()
            crafted = {
                "nodes": [
                    {"key": "file:README.md", "kind": "file", "name": "README.md", "path": "README.md", "file_type": "markdown", "loc": 3, "bytes": 24, "is_test": False},
                    {"key": "file:trav", "kind": "file", "name": "outside-secret.txt", "path": "../outside-secret.txt", "file_type": "markdown", "loc": 2, "bytes": 40, "is_test": False},
                    {"key": "file:abs", "kind": "file", "name": "outside-secret.txt", "path": str(secret), "file_type": "markdown", "loc": 2, "bytes": 40, "is_test": False},
                    {"key": "file:sym", "kind": "file", "name": "link-secret.md", "path": "link-secret.md", "file_type": "markdown", "loc": 2, "bytes": 40, "is_test": False},
                ],
                "edges": [],
            }
            for fname in ("fdu-repo.graph.json", "fdu-crates.graph.json"):
                (fixtures_dir / fname).write_text(json.dumps(crafted), encoding="utf-8")

            ds = atlas_data.build_fdu_real_dataset(
                "fdu-repo.graph.json",
                "fdu_full",
                "Traversal Probe",
                is_crates_only=False,
                git_hist={},
                fixtures_dir=fixtures_dir,
                repo_root=repo,
            )
            serialized_ds = json.dumps(ds)
            self.assertNotIn("TOP_SECRET_OUTSIDE_REPO", serialized_ds)
            self.assertNotIn("Secret Heading", serialized_ds)

            archive = atlas_data.build_content_archive({"fdu_full": ds}, repo_root=repo)
            self.assertIn("README.md", archive)
            self.assertNotIn("../outside-secret.txt", archive)
            self.assertNotIn(str(secret), archive)
            self.assertNotIn("link-secret.md", archive)
            for content in archive.values():
                self.assertNotIn("TOP_SECRET_OUTSIDE_REPO", content)

    def test_build_atlas_end_to_end(self) -> None:
        with tempfile.TemporaryDirectory(prefix="fdu-code-viz-atlas-") as tmp:
            tmp_root = Path(tmp)
            fixtures_dir = tmp_root / "fixtures"
            out_path = tmp_root / "dist" / "deep-code-viz-atlas.html"

            built = build_atlas.build_atlas(
                out_path=out_path,
                fixtures_dir=fixtures_dir,
                repo_root=REPO_ROOT,
                fonts_dir=None,
                refresh_fixtures=True,
            )
            self.assertEqual(built, out_path)
            self.assertTrue(out_path.is_file())
            self.assertTrue((fixtures_dir / "fdu-repo.graph.json").is_file())
            self.assertTrue((fixtures_dir / "fdu-crates.graph.json").is_file())

            html = out_path.read_text(encoding="utf-8")
            self.assertNotIn("__CSS__", html)
            self.assertNotIn("__JS__", html)
            self.assertNotIn("__DATA_JSON__", html)
            self.assertNotIn("__FDU_FULL_BADGE__", html)
            self.assertIn("hoverFill", html)
            self.assertIn("openFileReader", html)
            self.assertIn("renderDistBar", html)
            self.assertIn("vizdoc-ir/1", html)

            match = re.search(
                r'<script id="atlas-data" type="application/json">(.*?)</script>',
                html,
                re.DOTALL,
            )
            self.assertIsNotNone(match, "Missing embedded atlas-data script")
            assert match is not None
            datasets = json.loads(match.group(1))
            self.assertEqual(set(datasets.keys()), {"fdu_full", "fdu_crates", "lean_full"})

            for key in ("fdu_full", "fdu_crates", "lean_full"):
                ds = datasets[key]
                self.assertGreater(len(ds["files"]), 50)
                self.assertGreater(len(ds["edges"]), 50)
                self.assertGreaterEqual(len(ds["topTypes"]), 4)

            gz_match = re.search(
                r'<script id="atlas-content-gz" type="application/gzip\+base64">(.*?)</script>',
                html,
                re.DOTALL,
            )
            self.assertIsNotNone(gz_match, "Missing embedded gzipped full-content archive")
            assert gz_match is not None
            archive = json.loads(gzip.decompress(base64.b64decode(gz_match.group(1).strip())).decode("utf-8"))
            self.assertGreater(len(archive), 900)
            self.assertIn("README.md", archive)
            self.assertEqual(archive["README.md"], (REPO_ROOT / "README.md").read_text(encoding="utf-8"))
            self.assertIn("crates/fdu-core/src/index.rs", archive)
            self.assertEqual(
                archive["crates/fdu-core/src/index.rs"],
                (REPO_ROOT / "crates/fdu-core/src/index.rs").read_text(encoding="utf-8"),
            )


if __name__ == "__main__":
    unittest.main()
