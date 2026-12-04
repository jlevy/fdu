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
    print("Python module class-link controls passed")


if __name__ == "__main__":
    main()
