"""Require compiler witnesses for Python class-base scope and original positions."""

import codecs
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from collect_python_binding_oracle import class_base_loads

SCOPE_SOURCE = b"""
class Base: pass
class ModuleChild(Base): pass
def parameter(Base):
    class ParameterChild(Base): pass
def assigned_later():
    class LaterChild(Base): pass
    Base = object
def explicit_global():
    global Base
    class GlobalChild(Base): pass
def enclosing(Base):
    def nested():
        nonlocal Base
        class NonlocalChild(Base): pass
class Namespace:
    Base = object
    class NamespaceChild(Base): pass
def enclosing_class(Base):
    class Holder:
        class ClassClosureChild(Base): pass
class TypeParameterChild[Base](Base): pass
class AttributeChild(pkg.Base): pass
if False:
    class UnreachableChild(Base): pass
raise RuntimeError("the oracle must never execute the fixture")
"""


class BindingCompilerOracle(unittest.TestCase):
    def test_known_loads_and_unqualified_outcomes(self):
        records = class_base_loads(SCOPE_SOURCE, "scope.py")
        self.assertEqual(
            [
                (
                    row["class_name"],
                    row["outcome"],
                    [load["opcode"] for load in row["compiler_loads"]],
                )
                for row in records
            ],
            [
                ("ModuleChild", "observed_load", ["LOAD_GLOBAL"]),
                ("ParameterChild", "observed_load", ["LOAD_FAST"]),
                ("LaterChild", "observed_load", ["LOAD_FAST_CHECK"]),
                ("GlobalChild", "observed_load", ["LOAD_GLOBAL"]),
                ("NonlocalChild", "observed_load", ["LOAD_DEREF"]),
                ("NamespaceChild", "observed_load", ["LOAD_NAME"]),
                ("ClassClosureChild", "observed_load", ["LOAD_FROM_DICT_OR_DEREF"]),
                ("TypeParameterChild", "observed_load", ["LOAD_FAST"]),
                ("AttributeChild", "observed_load", ["LOAD_NAME"]),
                ("UnreachableChild", "no_load", []),
            ],
        )
        by_class = {row["class_name"]: row for row in records}
        self.assertEqual(
            by_class["NonlocalChild"]["compiler_loads"][0]["code_object"],
            "enclosing.<locals>.nested",
        )
        self.assertEqual(
            by_class["TypeParameterChild"]["compiler_loads"][0]["code_object"],
            "<generic parameters of TypeParameterChild>",
        )
        simple = class_base_loads(b"class ImportedChild(Base): pass\n", "module.py")
        self.assertEqual(simple[0]["compiler_loads"][0]["opcode"], "LOAD_NAME")

    def test_bom_crlf_and_normalized_original_spelling(self):
        name = "Ke\u0301"
        encoded = name.encode()
        source = (
            codecs.BOM_UTF8
            + f"class Β({name}): pass\r\nclass Child({name}): pass\r\n".encode()
        )
        first = source.index(encoded)
        second = source.index(encoded, first + len(encoded))
        rows = class_base_loads(source, "nonascii.py")
        self.assertEqual(
            [r["base_span"] for r in rows],
            [
                [first, first + len(encoded)],
                [second, second + len(encoded)],
            ],
        )
        self.assertEqual([r["source_text"] for r in rows], [name, name])
        self.assertEqual([r["authored_name"] for r in rows], ["Ké", "Ké"])
        self.assertEqual(
            [r["compiler_loads"][0]["compiler_name"] for r in rows], ["Ké", "Ké"]
        )
        self.assertEqual(rows[0]["class_start"], len(codecs.BOM_UTF8))

    def test_invalid_scope_and_unsupported_byte_encoding_are_explicit(self):
        with self.assertRaises(SyntaxError):
            class_base_loads(
                b"def invalid():\n    nonlocal missing\n    class Child(missing): pass\n",
                "invalid.py",
            )
        with self.assertRaisesRegex(ValueError, "positions unavailable"):
            class_base_loads(
                b"# coding: latin-1\nclass Child(Base): pass\n", "latin.py"
            )


if __name__ == "__main__":
    unittest.main()
