"""Check same-file Python class anchors and conservative source-scope outcomes."""

import argparse
import codecs
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from collect_python_module_class_links import candidate_links, class_links

SOURCE = """
@decorate
class Ω: pass
class Generic[T]: pass
class Direct(Ω, Generic): pass
class Before(Later): pass
class Later: pass
class Repeat: pass
class Rebound(Repeat): pass
if False:
    Repeat = object
class Alias: pass
from other import A as Alias
class Imported(Alias): pass
class Captured: pass
match values:
    case {"value": Captured}: pass
class Pattern(Captured): pass
class Global: pass
def install():
    global Global
    Global = object
class GlobalChild(Global): pass
class Context: pass
class Parenthesized((Context)): pass
def unrelated(Ω):
    class Nested(Ω): pass
class GenericLookup[T](Ω): pass
class Compound(Ω[T]): pass
class Comprehension: pass
[(a := x) for Comprehension in ()]
class NoCompShadow(Comprehension): pass
class Removed: pass
del Removed
class Deleted(Removed): pass
raise RuntimeError("the test must never execute the source")
"""

PRIVATE_GLOBALS = """
class _Holder__Base: pass
class __Base: pass
class _Holder__Method: pass
class _Inner__Nested: pass
class _Holder__Nested: pass
class __Unchanged: pass
class __dunder__: pass
class _K__Normalized: pass
class Holder:
    global __Base, __dunder__
    __Base = object
    def method[__T](self):
        def nested():
            global __Method
            del __Method
    class _Inner:
        if False:
            global __Nested
class ___:
    global __Unchanged
class K:
    global __Normalized
class Child(_Holder__Base, __Base, _Holder__Method, _Inner__Nested,
            _Holder__Nested, __Unchanged, __dunder__, _K__Normalized): pass
""".encode()

COMPREHENSION_WRITES = b"""
class ListBase: pass
class GeneratorBase: pass
[(ListBase := item) for item in ()]
((GeneratorBase := item) for item in ())
class Child(ListBase, GeneratorBase): pass
"""

NORMALIZED_KEYWORDS = """
class _class__Private: pass
class ｄｅｆ: pass
class ｃｌａｓｓ:
    global __Private, ｄｅｆ
class Child(_class__Private, ｄｅｆ): pass
""".encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    candidate = args.candidate.resolve(strict=True)
    for newline, prefix in (("\n", b""), ("\r\n", codecs.BOM_UTF8)):
        source = prefix + SOURCE.replace("\n", newline).encode()
        expected = class_links(source, "classes.py")
        actual = candidate_links(candidate, source, "classes.py")
        if actual != expected:
            raise AssertionError((expected, actual))
        assert [row["outcome"] for row in actual] == [
            "authored_class",
            "authored_class",
            "no_prior_class",
            "multiple_writes",
            "multiple_writes",
            "multiple_writes",
            "opaque_module_binding",
            "authored_class",
            "outside_scope",
            "outside_scope",
            "outside_scope",
            "authored_class",
            "multiple_writes",
        ]
        assert [
            row["target_class_start"] for row in actual if "target_class_start" in row
        ] == [
            source.index("class Ω".encode()),
            source.index(b"class Generic["),
            source.index(b"class Context:"),
            source.index(b"class Comprehension:"),
        ]
    wildcard = b"class Base: pass\nfrom something import *\nclass Child(Base): pass\n"
    expected = class_links(wildcard, "wildcard.py")
    assert candidate_links(candidate, wildcard, "wildcard.py") == expected
    assert [row["outcome"] for row in expected] == ["opaque_module_binding"]
    unreachable = b"class Base: pass\nraise RuntimeError()\nclass Child(Base): pass\n"
    expected = class_links(unreachable, "unreachable.py")
    assert candidate_links(candidate, unreachable, "unreachable.py") == expected
    assert [row["outcome"] for row in expected] == ["authored_class"]
    private = class_links(PRIVATE_GLOBALS, "private-globals.py")
    assert [row["outcome"] for row in private] == [
        "opaque_module_binding",
        "authored_class",
        "opaque_module_binding",
        "opaque_module_binding",
        "authored_class",
        "opaque_module_binding",
        "opaque_module_binding",
        "opaque_module_binding",
    ]
    assert candidate_links(candidate, PRIVATE_GLOBALS, "private-globals.py") == private
    comprehension = class_links(COMPREHENSION_WRITES, "comprehensions.py")
    assert [row["outcome"] for row in comprehension] == [
        "multiple_writes",
        "multiple_writes",
    ]
    assert candidate_links(candidate, COMPREHENSION_WRITES, "comprehensions.py") == (
        comprehension
    )
    normalized = class_links(NORMALIZED_KEYWORDS, "normalized.py")
    assert [row["outcome"] for row in normalized] == ["opaque_module_binding"] * 2
    assert (
        candidate_links(candidate, NORMALIZED_KEYWORDS, "normalized.py") == normalized
    )
    print("Python module class-link controls passed")


if __name__ == "__main__":
    main()
