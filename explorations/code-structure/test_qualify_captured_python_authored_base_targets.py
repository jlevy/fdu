"""Held-out imported-alias, authored-target and fail-closed receipt controls."""

from __future__ import annotations

import codecs
import copy
import sys
import unittest
from pathlib import Path, PurePosixPath
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from qualify_captured_python_authored_base_targets import (
    project_authored_base_targets,
    projection_summary,
    qualify_authored_base_target_stream,
)
from qualify_captured_python_module_cycles import project_cycles
from qualify_captured_python_module_inventory import (
    canonical,
    expected_written_lookups,
    file_key,
    module_prerequisite_lookup,
    source_module_parts,
    strict_json,
)


def synthetic_runner_stream(manifest, sources, projection, graph):
    rows = [
        *(
            {"record": "metadata", "path": entry["path"], "kind": entry["kind"]}
            for entry in manifest["entries"]
        ),
        *sources.values(),
        projection,
        {"record": "cycles", "graph": graph},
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
    return "".join(canonical(row) + "\n" for row in rows)


def fixture(files, overrides=None):
    """Keep join controls in memory; FileFinder has its own retained-capture tests."""
    overrides = overrides or {}

    def lookup(module):
        initializers = []
        if module:
            for length in range(1, len(module.split(".")) + 1):
                path = "/".join(module.split(".")[:length]) + "/__init__.py"
                if path in files:
                    initializers.append(path)
        package = module.replace(".", "/") + "/__init__.py" if module else None
        plain = module.replace(".", "/") + ".py" if module else None
        if package in files:
            selected = "source", package
        elif plain in files:
            selected = "source", plain
        else:
            selected = ("external", None) if module else ("unsupported", None)
        outcome, target = overrides.get(module, selected)
        return {
            "module": module,
            "target": target,
            "outcome": outcome,
            "initializers": initializers,
        }

    originals, sources = {}, {}
    entries = {"": "directory"}
    for relative, body in sorted(files.items()):
        relative = PurePosixPath(relative)
        original = PurePosixPath("src") / relative
        path = original.as_posix()
        parts, kind = source_module_parts(relative)
        name = ".".join(parts)
        importer = {
            "name": name,
            "kind": kind,
            "file_key": file_key(original),
            "coverage": (
                "qualified" if lookup(name)["target"] == relative.as_posix() else "unselected"
            ),
        }
        with patch(
            "qualify_captured_python_module_inventory.source_choice",
            lambda module, _root: lookup(module),
        ):
            lookups = expected_written_lookups(body, original, relative, None)
        sources[path] = {
            "record": "source",
            "file": path,
            "importer": importer,
            "lookups": [
                module_prerequisite_lookup(item, importer, PurePosixPath("src")) for item in lookups
            ],
        }
        originals[path] = body
        entries[relative.as_posix()] = "file"
        for parent in relative.parents:
            entries["" if str(parent) == "." else str(parent)] = "directory"
    manifest = {
        "import_root": "src",
        "entries": [{"path": path, "kind": kind} for path, kind in sorted(entries.items())],
    }
    return originals, sources, project_cycles(sources), lookup, manifest


def projection(data):
    originals, sources, graph, lookup, _ = data
    return project_authored_base_targets(originals, "src", sources, graph, lookup)


def bases(result, path="src/reader.py"):
    return next(file["bases"] for file in result["files"] if file["file"] == path)


def encoded(rows):
    return ("\n".join(canonical(row) for row in rows) + "\n").encode()


class AuthoredBaseTargetTests(unittest.TestCase):
    def test_original_unicode_alias_bytes_and_decorated_generic_target(self):
        reader = (
            codecs.BOM_UTF8
            + ("from .target import Café as Base\r\nclass Child(Base): pass\r\n").encode()
        )
        target = codecs.BOM_UTF8 + "@replace\r\nclass Café[T]: pass\r\n".encode()
        data = fixture({"pkg/__init__.py": b"", "pkg/reader.py": reader, "pkg/target.py": target})
        result = projection(data)
        [base] = bases(result, "src/pkg/reader.py")
        self.assertEqual(base["outcome"], "linked")
        self.assertEqual(reader[slice(*base["span"])], b"Base")
        self.assertEqual(reader[slice(*base["import_span"])], "Café as Base".encode())
        self.assertEqual(
            base["target"],
            {
                "module_name": "pkg.target",
                "file": "src/pkg/target.py",
                "file_key": file_key(PurePosixPath("src/pkg/target.py")),
                "class_start": target.index(b"class "),
            },
        )
        self.assertEqual(result["semantics"], "authored_declaration")
        self.assertEqual(result["runtime_availability"], "unassessed")

    def test_unsupported_ambiguous_and_incomplete_cases_retain_every_base(self):
        data = fixture(
            {
                "reader.py": (
                    b"from target import Base\nfrom duplicate import Repeat\n"
                    b"from wildcard import Hidden\nfrom absent import Missing\n"
                    b"from reader import Self as Circular\nfrom native import Native\n"
                    b"from namespace import Space\nclass C(Base, Repeat, Hidden, Missing, Circular, Native, Space, Later): pass\n"
                    b"from target import Base as Later\nclass Self: pass\n"
                    b"class Compound(Base[int]): pass\ndef nested():\n    class Inner(Base): pass\n"
                ),
                "target.py": b"class Base: pass\n",
                "duplicate.py": b"class Repeat: pass\nif False: Repeat = None\n",
                "wildcard.py": b"from somewhere import *\nclass Hidden: pass\n",
            },
            {"native": ("unsupported", None), "namespace": ("namespace", "namespace")},
        )
        rows = bases(projection(data))
        self.assertEqual(
            [base["outcome"] for base in rows],
            [
                "linked",
                "no_unique_source_class",
                "no_unique_source_class",
                "external",
                "self_import",
                "unsupported",
                "namespace",
                "no_prior_import",
                "outside_scope",
                "outside_scope",
            ],
        )
        self.assertTrue(all(base["target"] is None for base in rows[1:7]))
        self.assertNotIn("module_choice", rows[-1])

    def test_cyclic_or_incomplete_source_context_does_not_withhold_authored_target(self):
        for back_edge in (
            b"from a import __name__ as active\n",
            b"from a import A\n",
            b"if False:\n    from a import A\n",
            b"import local.absent\nfrom a import A\n",
        ):
            with self.subTest(back_edge=back_edge):
                data = fixture(
                    {
                        "a.py": b"from b import B\nclass A(B): pass\n",
                        "b.py": back_edge + b"class B: pass\n",
                        "local/__init__.py": b"",
                    },
                    {"local.absent": ("missing_local", None)},
                )
                result = projection(data)
                [base] = bases(result, "src/a.py")
                self.assertEqual(base["outcome"], "linked")
                source, target = base["cycle_context"].values()
                self.assertTrue(
                    any(
                        component["cyclic"] and {source, target} <= set(component["members"])
                        for component in data[2]["primary"]["components"]
                    )
                )
                self.assertEqual(result["runtime_availability"], "unassessed")

    def test_canonical_module_name_and_file_identity_are_both_required(self):
        data = fixture(
            {
                "reader.py": b"from pkg.__init__ import Base\nclass C(Base): pass\n",
                "pkg/__init__.py": b"class Base: pass\n",
            }
        )
        self.assertEqual(bases(projection(data))[0]["outcome"], "unqualified_target_identity")
        data = fixture(
            {
                "reader.py": b"from target import Base\nclass C(Base): pass\n",
                "target.py": b"class Base: pass\n",
            }
        )
        data[1]["src/target.py"]["importer"]["name"] = "other"
        self.assertEqual(bases(projection(data))[0]["outcome"], "unqualified_target_identity")
        data[1]["src/target.py"]["importer"]["file_key"] = "f:r0:u:00"
        with self.assertRaisesRegex(ValueError, "file key"):
            projection(data)

    def test_unselected_importer_and_absent_original_target_fail_closed(self):
        data = fixture(
            {
                "reader.py": b"from target import Base\nclass C(Base): pass\n",
                "target.py": b"class Base: pass\n",
            }
        )
        data[1]["src/reader.py"]["importer"]["coverage"] = "unselected"
        self.assertEqual(bases(projection(data))[0]["outcome"], "unqualified_importer")
        data[1]["src/reader.py"]["importer"]["coverage"] = "qualified"
        del data[0]["src/target.py"]
        del data[1]["src/target.py"]
        self.assertEqual(bases(projection(data))[0]["outcome"], "unavailable_source")
        del data[1]["src/reader.py"]
        with self.assertRaisesRegex(ValueError, "sources differ"):
            projection(data)

    def test_join_requires_exact_original_from_module_and_alias_witnesses(self):
        good = fixture(
            {
                "reader.py": b"from target import Base as Bound\nclass C(Bound): pass\n",
                "target.py": b"class Base: pass\n",
            }
        )
        for mutate in (
            "alias_span",
            "alias_name",
            "alias_binding",
            "owner",
            "module",
            "choice",
            "duplicate",
        ):
            data = copy.deepcopy(good)
            lookups = data[1]["src/reader.py"]["lookups"]
            if mutate == "duplicate":
                lookups.append(copy.deepcopy(lookups[1]))
            elif mutate == "choice":
                lookups[0]["choice"]["target"] = "other.py"
            elif mutate == "module":
                lookups[0]["requested_module"] = "other"
            elif mutate == "owner":
                lookups[1]["owner"] = 0
            else:
                index = {"alias_span": 2, "alias_name": 0, "alias_binding": 1}[mutate]
                lookups[1]["alias"][index] = 0 if index == 2 else "Wrong"
            with self.subTest(mutation=mutate), self.assertRaises(ValueError):
                projection(data)

    def test_link_requires_both_cycle_vertices_and_the_exact_primary_edge(self):
        good = fixture(
            {
                "reader.py": b"from target import Base\nclass C(Base): pass\n",
                "target.py": b"class Base: pass\n",
            }
        )
        for mutation in ("missing_source", "wrong_target_key", "missing_edge", "wrong_edge"):
            data = copy.deepcopy(good)
            if mutation == "missing_source":
                data[2]["vertices"] = [
                    vertex for vertex in data[2]["vertices"] if vertex["name"] != "reader"
                ]
            elif mutation == "wrong_target_key":
                next(vertex for vertex in data[2]["vertices"] if vertex["name"] == "target")[
                    "file_key"
                ] = "f:r0:u:00"
            elif mutation == "missing_edge":
                data[2]["primary"]["edges"] = []
            else:
                data[2]["primary"]["edges"] = [edge[::-1] for edge in data[2]["primary"]["edges"]]
            with self.subTest(mutation=mutation), self.assertRaises(ValueError):
                projection(data)

    def test_complete_stream_rejects_missing_extra_mistyped_or_forged_facts(self):
        data = fixture(
            {
                "reader.py": b"from target import Base\nclass C(Base): pass\n",
                "target.py": b"class Base: pass\n",
                "zero.py": b"",
            }
        )
        result = projection(data)
        _, sources, graph, _, manifest = data
        raw = synthetic_runner_stream(manifest, sources, result, graph).encode()
        self.assertTrue(
            qualify_authored_base_target_stream(raw, manifest, sources, result)["exact"]
        )
        rows = [strict_json(line) for line in raw.splitlines()]
        authored_index = next(
            i for i, row in enumerate(rows) if row["record"] == "authored_base_targets"
        )
        reader_index = next(
            i for i, file in enumerate(result["files"]) if file["file"] == "src/reader.py"
        )
        variants = [
            rows[1:],
            rows[:-1],
            [*rows, rows[-1]],
            rows[:authored_index] + rows[authored_index + 1 :],
        ]
        for key, value in (
            ("class_start", True),
            ("base_ordinal", False),
            ("span", [0, 1]),
            ("binding", "Wrong"),
            ("member", "Wrong"),
            ("module", "other"),
            ("level", False),
            ("import_span", [0, 1]),
            ("outcome", "external"),
            ("module_choice", None),
            ("target", None),
            ("cycle_context", None),
        ):
            changed = copy.deepcopy(rows)
            changed[authored_index]["files"][reader_index]["bases"][0][key] = value
            variants.append(changed)
        for key, value in (
            ("module_name", "other"),
            ("file", "src/other.py"),
            ("file_key", "f:r0:u:00"),
            ("class_start", True),
        ):
            changed = copy.deepcopy(rows)
            changed[authored_index]["files"][reader_index]["bases"][0]["target"][key] = value
            variants.append(changed)
        for key, value in (("source_vertex", True), ("target_vertex", 999)):
            changed = copy.deepcopy(rows)
            changed[authored_index]["files"][reader_index]["bases"][0]["cycle_context"][key] = value
            variants.append(changed)
        for mutate in ("files", "semantics", "runtime", "cycle", "metadata", "summary", "source"):
            changed = copy.deepcopy(rows)
            if mutate == "files":
                changed[authored_index]["files"].pop()
            elif mutate == "semantics":
                changed[authored_index]["semantics"] = "runtime_class"
            elif mutate == "runtime":
                changed[authored_index]["runtime_availability"] = "available"
            elif mutate == "cycle":
                changed[-2]["graph"]["primary"]["components"] = []
            elif mutate == "metadata":
                changed[0]["kind"] = "other"
            elif mutate == "summary":
                changed[-1]["files"] = 0
            else:
                next(row for row in changed if row.get("file") == "src/reader.py")["lookups"] = []
            variants.append(changed)
        for index, changed in enumerate(variants):
            with self.subTest(variant=index), self.assertRaises(ValueError):
                qualify_authored_base_target_stream(encoded(changed), manifest, sources, result)
        for malformed in (
            raw[:-1],
            raw + b"\n",
            raw.replace(
                b'"runtime_availability":"unassessed"',
                b'"runtime_availability":"unassessed","runtime_availability":"unassessed"',
            ),
        ):
            with self.assertRaises(ValueError):
                qualify_authored_base_target_stream(malformed, manifest, sources, result)

    def test_stream_keeps_each_base_and_zero_base_files(self):
        data = fixture(
            {
                "reader.py": b"from target import Base\nclass C(Base, object): pass\n",
                "target.py": b"class Base: pass\n",
                "zero.py": b"",
            }
        )
        result = projection(data)
        self.assertEqual(projection_summary(result)["bases"], 2)
        self.assertEqual([row["outcome"] for row in bases(result)], ["linked", "no_prior_import"])
        records = [
            strict_json(line)
            for line in synthetic_runner_stream(data[4], data[1], result, data[2]).splitlines()
        ]
        self.assertIn("src/zero.py", [row.get("file") for row in records])
        self.assertEqual(records[-3], result)


if __name__ == "__main__":
    if sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        raise SystemExit("tests require CPython 3.12.13")
    unittest.main()
