"""Held-out source-only loader boundaries and complete-capture refusal controls."""

from __future__ import annotations

import copy
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from qualify_captured_python_module_inventory import (
    canonical,
    digest,
    expected_sources,
    git_manifest,
    native_target,
    qualify_stream,
    require_path,
    stage_capture,
    strict_json,
    verify_capture,
    write_bytes_atomic,
)


def fixture(root, files, links=None):
    """Build a fixture manifest without borrowing a candidate's path or query rows."""
    entries = {"": {"path": "", "kind": "directory"}}
    payloads = {}
    for name, body in files.items():
        path = require_path(name)
        for parent in path.parents:
            key = "" if str(parent) == "." else str(parent)
            entries[key] = {"path": key, "kind": "directory"}
        payloads[name] = body
        entries[name] = {
            "path": name,
            "kind": "file",
            "staged_bytes": len(body),
            "staged_sha256": digest(body),
        }
    for name, target in (links or {}).items():
        path = require_path(name)
        for parent in path.parents:
            key = "" if str(parent) == "." else str(parent)
            entries[key] = {"path": key, "kind": "directory"}
        payloads[name] = os.fsencode(target)
        entries[name] = {
            "path": name,
            "kind": "symlink",
            "staged_bytes": len(payloads[name]),
            "staged_sha256": digest(payloads[name]),
        }
    manifest = {
        "import_root": "src",
        "entries": [value for _, value in sorted(entries.items())],
    }
    stage_capture(root, manifest, payloads)
    return manifest


def runner_rows(manifest, sources):
    return [
        *(
            {"record": "metadata", "path": entry["path"], "kind": entry["kind"]}
            for entry in reversed(manifest["entries"])
        ),
        *sources.values(),
        {
            "record": "summary",
            "import_root": manifest["import_root"],
            "files": len(sources),
            "lookups": sum(len(row["lookups"]) for row in sources.values()),
            "metadata_entries": len(manifest["entries"]),
            "worker_starts": 1,
            "metrics_preserved": True,
        },
    ]


def stream(rows):
    return ("\n".join(canonical(row) for row in rows) + "\n").encode()


class CapturedModuleInventoryTests(unittest.TestCase):
    def test_native_loader_precedence_and_unsupported_shadows(self):
        files = {
            "module.py": b"raise AssertionError('must never execute')\n",
            "package/__init__.py": b"",
            "package.py": b"",
            "package.so": b"",
            "package/child.py": b"",
            "namespace/data.txt": b"",
            "namespace/child.py": b"",
            "both/data.txt": b"",
            "both.py": b"",
            "both/child.py": b"",
            "native.py": b"",
            "native.cpython-312-darwin.so": b"",
            "bytecode.pyc": b"",
            "win.pyd": b"",
            "badpkg/__init__.py": b"",
            "badpkg/__init__.abi.so": b"",
            "badpkg.py": b"",
            "badbyte/__init__.pyc": b"",
            "badbyte.py": b"",
            "stub.pyi": b"",
            "cached/__pycache__/__init__.cpython-312.pyc": b"",
            "valid/__init__.py": b"",
            "target.py": b"",
        }
        links = {
            "link.py": "target.py",
            "linked": "package",
            "syminit/__init__.py": "../target.py",
            "valid.py": "target.py",
        }
        cases = {
            "module": ("source", "module.py"),
            "module.child": ("not_package", None),
            "package": ("source", "package/__init__.py"),
            "package.child": ("source", "package/child.py"),
            "package.missing": ("missing_local", None),
            "absent.child": ("external", None),
            "namespace": ("namespace", "namespace"),
            "namespace.child": ("source", "namespace/child.py"),
            "both": ("source", "both.py"),
            "both.child": ("not_package", None),
            "native": ("unsupported", None),
            "bytecode": ("unsupported", None),
            "win": ("unsupported", None),
            "badpkg": ("unsupported", None),
            "badbyte": ("unsupported", None),
            "link": ("unsupported", None),
            "linked": ("unsupported", None),
            "syminit": ("unsupported", None),
            "valid": ("source", "valid/__init__.py"),
            "stub": ("external", None),
            "cached": ("namespace", "cached"),
            "a..b": ("unsupported", None),
        }
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(root, files, links)
            for name, expected in cases.items():
                with self.subTest(name=name):
                    self.assertEqual(native_target(name, root / "src"), expected)
            verify_capture(root, manifest)

    def test_loader_guards_use_the_captured_child_spelling(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(
                root,
                {
                    "Pkg/__init__.abi3.so": b"",
                    "pkg.py": b"class Base: pass\n",
                    "Loud/__init__.py": b"pass\n",
                    "loud.so": b"",
                    "case_init/__INIT__.py": b"pass\n",
                    "case_init.py": b"class Base: pass\n",
                },
            )
            staged = verify_capture(root, manifest)
            self.assertEqual(native_target("pkg", staged), ("source", "pkg.py"))
            self.assertEqual(native_target("loud", staged), ("unsupported", None))
            self.assertEqual(
                native_target("case_init", staged), ("source", "case_init.py")
            )

    def test_relative_capture_root_preserves_package_precedence(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(
                root, {"pkg/__init__.py": b"pass\n", "pkg.py": b"class Base: pass\n"}
            )
            staged = verify_capture(root, manifest)
            relative = Path(os.path.relpath(staged))
            for form in (staged, relative):
                self.assertEqual(
                    native_target("pkg", form), ("source", "pkg/__init__.py")
                )
                self.assertEqual(
                    native_target("pkg.child", form), ("missing_local", None)
                )

    def test_initializer_trace_crosses_namespace_and_survives_terminal_failure(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            fixture(
                root,
                {
                    "top/__init__.py": b"raise AssertionError('never execute')\n",
                    "top/ns/sub/__init__.py": b"",
                    "top/ns/sub/child.py": b"",
                    "top/ns/sub/blocked.so": b"",
                },
            )
            for suffix, outcome, target in [
                ("", "source", "top/ns/sub/__init__.py"),
                (".child", "source", "top/ns/sub/child.py"),
                (".missing", "missing_local", None),
                (".blocked", "unsupported", None),
            ]:
                with self.subTest(suffix=suffix):
                    trace = []
                    self.assertEqual(
                        native_target(
                            "top.ns.sub" + suffix, root / "src", initializers=trace
                        ),
                        (outcome, target),
                    )
                    self.assertEqual(trace, ["top/__init__.py", "top/ns/sub/__init__.py"])

    def test_original_queries_relative_imports_unicode_and_zero_files(self):
        source = (
            "# café\r\nfrom .base import B\r\nfrom .. import C\r\n"
            "from ...outside import D\r\nfrom external import E\r\n"
            "class Élève(B, C, D, E): pass\r\n"
        ).encode()
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(
                root,
                {
                    "pkg/sub/current.py": source,
                    "pkg/sub/base.py": b"class B: pass\n",
                    "zero.py": b"# empty\n",
                },
            )
            sources = expected_sources(root, manifest)
            self.assertEqual(len(sources), 3)
            self.assertEqual(sources["src/zero.py"]["lookups"], [])
            rows = sources["src/pkg/sub/current.py"]["lookups"]
            self.assertEqual([row["base_ordinal"] for row in rows], [0, 1, 2, 3])
            self.assertEqual(
                [row["class_start"] for row in rows], [source.index(b"class ")] * 4
            )
            self.assertEqual(
                [(row["module"], row["outcome"], row["target"]) for row in rows],
                [
                    ("pkg.sub.base", "source", "pkg/sub/base.py"),
                    ("pkg", "namespace", "pkg"),
                    (None, "unsupported", None),
                    ("external", "external", None),
                ],
            )
            self.assertIsNone(rows[1]["requested_module"])
            self.assertTrue(
                qualify_stream(
                    stream(runner_rows(manifest, sources)), manifest, sources
                )["exact"]
            )

    def test_relative_lookup_refuses_unqualified_directory_components(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            source = b"from .target import Base\nclass Child(Base): pass\n"
            manifest = fixture(
                root,
                {
                    "data.with.dot/use.py": source,
                    "data-with-dash/use.py": source,
                    "data.with.dot/target.py": b"class Base: pass\n",
                    "data-with-dash/target.py": b"class Base: pass\n",
                    "🦀/use.py": source,
                    "🦀/target.py": b"class Base: pass\n",
                    "café/use.py": source,
                    "café/target.py": b"class Base: pass\n",
                    "café.py": b"class Base: pass\n",
                    "named.py": "from café import Base\nclass Child(Base): pass\n".encode(),
                },
            )
            rows = expected_sources(root, manifest)
            for path in (
                "src/data.with.dot/use.py",
                "src/data-with-dash/use.py",
                "src/🦀/use.py",
                "src/café/use.py",
            ):
                [lookup] = rows[path]["lookups"]
                self.assertEqual(lookup["outcome"], "unsupported")
                self.assertIsNone(lookup["module"])
                self.assertIsNone(lookup["target"])
            [written] = rows["src/named.py"]["lookups"]
            self.assertEqual(written["outcome"], "source")
            self.assertEqual(written["target"], "café.py")

    def test_lookup_witnesses_obey_original_binding_scope(self):
        source = (
            b"from target import Base\nclass Yes(Base): pass\n"
            b"def later():\n    from target import Inner\n    class No(Inner): pass\n"
            b"from target import Rebound\nRebound = object\nclass AlsoNo(Rebound): pass\n"
            b"from target import Compound\nclass Other(Compound.Member): pass\n"
        )
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(
                root, {"current.py": source, "target.py": b"class Base: pass\n"}
            )
            sources = expected_sources(root, manifest)
            self.assertEqual(len(sources["src/current.py"]["lookups"]), 1)
            self.assertEqual(
                sources["src/current.py"]["lookups"][0]["class_start"],
                source.index(b"class Yes"),
            )

    def test_written_import_lookups_distinguish_possible_members_and_exclusions(self):
        source = (
            b"import pkg.ns.child as bound, external\n"
            b"from pkg import member, alias\n"
            b"from pkg.__init__ import member\n"
            b"from plain import item\n"
            b"from pkg import *\n"
            b"def nested():\n    from pkg.ns import child\n"
        )
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(
                root,
                {
                    "reader.py": source,
                    "pkg/__init__.py": b"",
                    "pkg/member.py": b"",
                    "pkg/ns/child.py": b"",
                    "plain.py": b"",
                },
            )
            sources = expected_sources(root, manifest, written_imports=True)
            lookups = sources["src/reader.py"]["lookups"]
            self.assertEqual(len(lookups), 13)
            self.assertEqual(lookups[0]["alias"][:2], ["pkg.ns.child", "bound"])
            self.assertEqual(lookups[0]["choice"]["target"], "pkg/ns/child.py")
            self.assertEqual(lookups[1]["choice"]["outcome"], "external")
            self.assertEqual(lookups[3]["choice"]["target"], "pkg/member.py")
            self.assertEqual(lookups[4]["choice"]["outcome"], "missing_local")
            self.assertEqual(lookups[5]["choice"]["target"], "pkg/__init__.py")
            self.assertEqual(lookups[6]["exclusion"], "unqualified_package")
            self.assertEqual(lookups[8]["exclusion"], "unqualified_package")
            self.assertEqual(lookups[10]["exclusion"], "star")
            self.assertEqual(lookups[11]["choice"]["outcome"], "namespace")
            self.assertEqual(lookups[12]["choice"]["target"], "pkg/ns/child.py")
            self.assertEqual(lookups[12]["owner"], source.index(b"def nested"))
            self.assertEqual(
                lookups[12]["statement_span"],
                [source.index(b"from pkg.ns import child"), len(source) - 1],
            )
            records = runner_rows(manifest, sources)
            qualified = qualify_stream(
                stream(records), manifest, sources, written_imports=True
            )
            self.assertEqual(
                qualified["roles"],
                {"from_module": 5, "import_alias": 2, "possible_from_member": 6},
            )
            self.assertEqual(
                qualified["exclusions"], {"star": 1, "unqualified_package": 2}
            )
            for key in ("role", "alias", "owner", "choice"):
                corrupt = copy.deepcopy(records)
                reader = next(row for row in corrupt if row.get("file") == "src/reader.py")
                reader["lookups"][12][key] = None
                with self.subTest(key=key), self.assertRaises(ValueError):
                    qualify_stream(
                        stream(corrupt), manifest, sources, written_imports=True
                    )

    def test_module_prerequisites_classify_importers_destinations_and_initializers(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(
                root,
                {
                    "__init__.py": b"import __init__\n",
                    "class.py": b"",
                    "café.py": b"",
                    "invalid-name/reader.py": b"import pkg\n",
                    "pkg.py": b"import pkg, pkg.__init__\n",
                    "pkg/__init__.py": b"import pkg, pkg.__init__, pkg.ns\n",
                    "pkg/ns/deep/__init__.py": b"",
                    "pkg/ns/deep/blocked.so": b"",
                    "pkg/ns/deep/reader.py": (
                        "import pkg, pkg.ns.deep, pkg.ns.deep.reader, pkg.ns.deep.blocked\n"
                        "from pkg import *\n"
                        "import café\n"
                    ).encode(),
                },
            )
            sources = expected_sources(root, manifest, module_prerequisites=True)
            root_init = sources["src/__init__.py"]
            self.assertEqual(root_init["importer"]["name"], "__init__")
            self.assertEqual(root_init["importer"]["kind"], "module")
            self.assertEqual(root_init["lookups"][0]["destination"]["kind"], "module")
            self.assertEqual(sources["src/class.py"]["importer"]["coverage"], "qualified")

            package = sources["src/pkg/__init__.py"]
            package_key = "f:r0:u:" + b"src/pkg/__init__.py".hex()
            self.assertEqual(
                package["importer"],
                {
                    "name": "pkg",
                    "kind": "package",
                    "file_key": package_key,
                    "coverage": "qualified",
                },
            )
            direct, alternate, namespace = package["lookups"]
            self.assertEqual(
                direct["destination"],
                {
                    "name": "pkg",
                    "path": "pkg/__init__.py",
                    "kind": "package",
                    "file_key": package_key,
                    "identity": "canonical",
                },
            )
            self.assertEqual(
                alternate["destination"],
                direct["destination"]
                | {
                    "name": "pkg.__init__",
                    "kind": "module",
                    "identity": "alternate_source",
                },
            )
            self.assertEqual(
                namespace["destination"],
                {
                    "name": "pkg.ns",
                    "path": "pkg/ns",
                    "kind": "namespace",
                    "file_key": None,
                    "identity": "canonical",
                },
            )
            introduced = {
                "name": "pkg",
                "path": "pkg/__init__.py",
                "file_key": package_key,
                "role": "already_introduced_ancestor",
            }
            for lookup in package["lookups"]:
                self.assertEqual(lookup["ordered_prerequisites"], [introduced])

            shadow = sources["src/pkg.py"]
            self.assertEqual(shadow["importer"]["name"], "pkg")
            self.assertEqual(shadow["importer"]["coverage"], "unselected")
            invalid = sources["src/invalid-name/reader.py"]
            self.assertIsNone(invalid["importer"]["name"])
            self.assertEqual(invalid["importer"]["coverage"], "unsupported_name")
            prerequisite = introduced | {"role": "prerequisite"}
            for lookup in [*shadow["lookups"], *invalid["lookups"]]:
                self.assertEqual(lookup["ordered_prerequisites"], [prerequisite])

            reader = sources["src/pkg/ns/deep/reader.py"]
            ancestor, deep, self_lookup, blocked, _, star, unicode_lookup = reader[
                "lookups"
            ]
            self.assertEqual(ancestor["destination"], direct["destination"])
            self.assertEqual(ancestor["ordered_prerequisites"], [introduced])
            self.assertEqual(
                self_lookup["destination"]["file_key"], reader["importer"]["file_key"]
            )
            self.assertEqual(blocked["choice"]["outcome"], "unsupported")
            self.assertIsNone(blocked["destination"])
            deep_initializer = {
                "name": "pkg.ns.deep",
                "path": "pkg/ns/deep/__init__.py",
                "file_key": "f:r0:u:" + b"src/pkg/ns/deep/__init__.py".hex(),
                "role": "already_introduced_ancestor",
            }
            for lookup in (deep, self_lookup, blocked):
                self.assertEqual(
                    lookup["ordered_prerequisites"], [introduced, deep_initializer]
                )
            self.assertIsNone(star["choice"])
            self.assertIsNone(star["destination"])
            self.assertEqual(star["ordered_prerequisites"], [])
            self.assertEqual(
                sources["src/café.py"]["importer"]["coverage"], "unsupported_name"
            )
            self.assertEqual(unicode_lookup["destination"]["identity"], "canonical")

            legacy = expected_sources(root, manifest, written_imports=True)
            for path, row in sources.items():
                stripped = row.copy()
                del stripped["importer"]
                stripped["lookups"] = [
                    {
                        key: value
                        for key, value in lookup.items()
                        if key not in {"destination", "ordered_prerequisites"}
                    }
                    for lookup in row["lookups"]
                ]
                self.assertEqual(canonical(stripped), canonical(legacy[path]))
            qualified = qualify_stream(
                stream(runner_rows(manifest, sources)),
                manifest,
                sources,
                module_prerequisites=True,
            )
            legacy_report = qualify_stream(
                stream(runner_rows(manifest, legacy)),
                manifest,
                legacy,
                written_imports=True,
            )
            self.assertEqual(
                qualified,
                legacy_report
                | {
                    "importer_coverage": {
                        "qualified": 5,
                        "unselected": 1,
                        "unsupported_name": 2,
                    },
                    "initializer_roles": {
                        "already_introduced_ancestor": 11,
                        "prerequisite": 3,
                    },
                    "destination_identities": {"alternate_source": 2, "canonical": 10},
                },
            )

    def test_module_prerequisite_stream_rejects_identity_and_sequence_corruption(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(
                root,
                {
                    "reader.py": b"import pkg.deep\n",
                    "pkg/__init__.py": b"",
                    "pkg/deep/__init__.py": b"",
                },
            )
            sources = expected_sources(root, manifest, module_prerequisites=True)
            records = runner_rows(manifest, sources)
            reader_index = next(
                index
                for index, row in enumerate(records)
                if row.get("file") == "src/reader.py"
            )
            for part, key, value in [
                ("importer", "file_key", "f:r0:u:00"),
                ("importer", "coverage", "unselected"),
                ("destination", "identity", "alternate_source"),
                ("destination", "kind", "module"),
                ("initializer", "role", "already_introduced_ancestor"),
                ("initializer", "file_key", None),
            ]:
                corrupt = copy.deepcopy(records)
                row = corrupt[reader_index]
                lookup = row["lookups"][0]
                fields = {
                    "importer": row["importer"],
                    "destination": lookup["destination"],
                    "initializer": lookup["ordered_prerequisites"][0],
                }[part]
                fields[key] = value
                with self.subTest(part=part, key=key), self.assertRaises(ValueError):
                    qualify_stream(
                        stream(corrupt), manifest, sources, module_prerequisites=True
                    )
            corrupt = copy.deepcopy(records)
            corrupt[reader_index]["lookups"][0]["ordered_prerequisites"].reverse()
            with self.assertRaises(ValueError):
                qualify_stream(
                    stream(corrupt), manifest, sources, module_prerequisites=True
                )

    def test_stream_rejects_forgery_omissions_duplicates_and_partial_terminal(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(
                root,
                {
                    "current.py": b"from pkg.target import Base\nclass C(Base): pass\n",
                    "pkg/__init__.py": b"",
                    "pkg/target/__init__.py": b"class Base: pass\n",
                    "zero.py": b"",
                },
            )
            sources = expected_sources(root, manifest)
            good = runner_rows(manifest, sources)
            self.assertTrue(qualify_stream(stream(good), manifest, sources)["exact"])
            source_index = next(
                i for i, row in enumerate(good) if row.get("file") == "src/current.py"
            )
            variants = [
                good[1:],
                good[:-1],
                [*good, good[-1]],
                [*good[:1], good[0], *good[1:]],
                [*good[:-2], good[-1]],
            ]
            trace = ["pkg/__init__.py", "pkg/target/__init__.py"]
            self.assertEqual(good[source_index]["lookups"][0]["initializers"], trace)
            for field, value in [
                ("initializers", []),
                ("initializers", trace[::-1]),
                ("initializers", [*trace, trace[0]]),
                ("module", "other"),
                ("requested_module", "other"),
                ("target", "other.py"),
                ("outcome", "external"),
                ("level", False),
                ("class_start", 0),
                ("base_ordinal", 1),
            ]:
                changed = copy.deepcopy(good)
                changed[source_index]["lookups"][0][field] = value
                variants.append(changed)
            for field, value in [
                ("files", 2),
                ("lookups", 0),
                ("metadata_entries", 999),
                ("worker_starts", True),
                ("metrics_preserved", 1),
                ("import_root", "."),
            ]:
                changed = copy.deepcopy(good)
                changed[-1][field] = value
                variants.append(changed)
            changed = copy.deepcopy(good)
            changed[0]["kind"] = "other"
            variants.append(changed)
            changed = copy.deepcopy(good)
            changed[source_index]["lookups"] = []
            changed[-1]["lookups"] = 0
            variants.append(changed)
            variants.append(
                [
                    *good[:source_index],
                    good[source_index],
                    good[0],
                    *good[source_index + 1 :],
                ]
            )
            for index, changed in enumerate(variants):
                with self.subTest(variant=index), self.assertRaises(ValueError):
                    qualify_stream(stream(changed), manifest, sources)
            for raw in [
                stream(good)[:-1],
                stream(good) + b"\n",
                stream(good).replace(
                    b'"worker_starts":1', b'"worker_starts":1,"worker_starts":1'
                ),
            ]:
                with self.assertRaises(ValueError):
                    qualify_stream(raw, manifest, sources)
            with self.assertRaises(ValueError):
                strict_json('{"x":NaN}')

    def test_capture_checks_originals_metadata_and_symlink_payloads(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(
                root,
                {"current.py": b"# original\n", "data/marker.txt": b""},
                {"link": "data"},
            )
            write_bytes_atomic(root / "src/current.py", b"# changed\n")
            with self.assertRaises(ValueError):
                verify_capture(root, manifest)
            write_bytes_atomic(root / "src/current.py", b"# original\n")
            (root / "src/extra").mkdir()
            with self.assertRaises(ValueError):
                verify_capture(root, manifest)
            (root / "src/extra").rmdir()
            (root / "src/link").unlink()
            os.symlink("elsewhere", root / "src/link")
            with self.assertRaises(ValueError):
                verify_capture(root, manifest)
            for name in ["/root", "../root", "a//b", "a/./b", "a/../b", "a\\b", "a\nb"]:
                with self.assertRaises(ValueError):
                    require_path(name)

    def test_git_staging_binds_originals_and_all_metadata(self):
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary) / "repo"
            repo.mkdir()
            subprocess.run(["git", "init", "-q", str(repo)], check=True)
            (repo / "src/pkg/data").mkdir(parents=True)
            original = b"\xef\xbb\xbf# original CRLF\r\nclass C: pass\r\n"
            write_bytes_atomic(repo / "src/pkg/__init__.py", original)
            write_bytes_atomic(repo / "src/pkg/data/file.txt", b"real metadata payload")
            os.symlink("pkg", repo / "src/alias")
            subprocess.run(["git", "-C", str(repo), "add", "."], check=True)
            subprocess.run(
                [
                    "git",
                    "-C",
                    str(repo),
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                    "commit",
                    "-qm",
                    "fixture",
                ],
                check=True,
            )
            commit = subprocess.check_output(
                ["git", "-C", str(repo), "rev-parse", "HEAD"], text=True
            ).strip()
            leaves = []
            for raw in subprocess.check_output(
                ["git", "-C", str(repo), "ls-tree", "-r", "-z", commit, "--", "src"]
            ).split(b"\0"):
                if raw:
                    header, path = raw.split(b"\t")
                    leaves.append((path.decode()[4:], header.split()[2].decode()))
            pin = {
                "commit": commit,
                "import_root": "src",
                "source_files": 1,
                "leaf_manifest_sha256": digest(
                    "".join(
                        f"{blob}\t{name}\n" for name, blob in sorted(leaves)
                    ).encode()
                ),
            }
            manifest, payloads = git_manifest(repo, pin)
            root = Path(temporary) / "capture"
            stage_capture(root, manifest, payloads)
            self.assertEqual((root / "src/pkg/__init__.py").read_bytes(), original)
            self.assertEqual((root / "src/pkg/data/file.txt").read_bytes(), b"")
            self.assertTrue((root / "src/alias").is_symlink())
            self.assertEqual(
                native_target("pkg.data", root / "src"), ("namespace", "pkg/data")
            )
            self.assertEqual(len(expected_sources(root, manifest)), 1)
            with self.assertRaises(ValueError):
                git_manifest(repo, {**pin, "leaf_manifest_sha256": "0" * 64})


if __name__ == "__main__":
    if sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        raise SystemExit("tests require CPython 3.12.13")
    unittest.main()
