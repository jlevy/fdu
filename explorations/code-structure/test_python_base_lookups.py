"""Run independently labelled class-base lookup and refusal controls."""

import argparse
import codecs
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from collect_python_binding_oracle import class_base_loads
from compare_python_base_lookups import (
    compare_rows,
    compare_source,
    qualification_passed,
)
from test_python_binding_oracle import SCOPE_SOURCE

EXTRA_SCOPES = b"""
class Base: pass
def outer(Base):
    def declares_global():
        global Base
        def inner():
            class InheritedGlobal(Base): pass
    class IgnoresClassGlobal:
        global Base
        def method(self):
            class Closure(Base): pass
    class LocalName:
        Base = str
        class ClassLocal(Base): pass
def captured(Base):
    class LocalCell(Base): pass
    def use(): return Base
class Generic[T](T):
    class ParentGeneric[S](T): pass
    class GlobalInGeneric[S](Base): pass
class Private:
    __Base = object
    class PrivateInClass(__Base): pass
    class PrivateTypeParameter[__T](__T): pass
def local_bindings():
    class LoopTarget(Loop): pass
    for Loop in (): pass
    class MatchCapture(Capture): pass
    match None:
        case {"n": Capture}: pass
    class ExceptName(Error): pass
    try: pass
    except Exception as Error: pass
    class WalrusOwner(Walrus): pass
    [(Walrus := i) for i in ()]
    class ComprehensionTarget(Comprehension): pass
    [Comprehension for Comprehension in ()]
def annotation_bindings():
    class ParameterAnnotation(ParameterName): pass
    class ReturnAnnotation(ReturnName): pass
    def nested(value: (ParameterName := int)) -> (ReturnName := int): pass
def class_explicitly_uses_global(Base):
    class Holder:
        global Base
        class GenericUnderGlobal[T](Base): pass
        class GenericHasOwn[Base](Base): pass
def class_masks_closure(Base, Annotated):
    class Holder:
        Base = object
        Annotated: object
        class GenericUnderClassLocal[T](Base): pass
        class GenericUnderAnnotation[T](Annotated): pass
def class_explicitly_uses_nonlocal(Base):
    class Holder:
        nonlocal Base
        Base = object
        class GenericUnderNonlocal[T](Base): pass
"""

EXTRA_EXPECTED = {
    "InheritedGlobal": "global_lookup",
    "Closure": "enclosing_slot",
    "ClassLocal": "namespace_lookup",
    "LocalCell": "local_slot",
    "Generic": "local_slot",
    "ParentGeneric": "namespace_or_cell",
    "GlobalInGeneric": "namespace_or_global",
    "PrivateInClass": "namespace_lookup",
    "PrivateTypeParameter": "local_slot",
    "LoopTarget": "local_slot",
    "MatchCapture": "local_slot",
    "ExceptName": "local_slot",
    "WalrusOwner": "local_slot",
    "ComprehensionTarget": "global_lookup",
    "ParameterAnnotation": "local_slot",
    "ReturnAnnotation": "local_slot",
    "GenericUnderGlobal": "global_lookup",
    "GenericHasOwn": "local_slot",
    "GenericUnderClassLocal": "namespace_or_global",
    "GenericUnderAnnotation": "namespace_or_global",
    "GenericUnderNonlocal": "namespace_or_cell",
}


def check_compound_bases(candidate):
    root = "Ke\u0301"
    source = (
        "def outer(package):\n"
        "    class Inner(package.api.Base): pass\n"
        "    class Holder:\n"
        "        package = object\n"
        "        class Generic[T](package.api.Base[tuple[T, ...]]): pass\n"
        f"class Spelling(({root}.𝔅) # [ inside a comment\n"
        "               [(str), tuple[int, ...]]): pass\n"
        "class Unsupported(factory().Base, Base[T][U], Base[T].Part, Base | T, *bases): pass\n"
        "if False:\n"
        "    class NoEvidence(pkg.Base[int]): pass\n"
        "raise RuntimeError('the evidence runners must never execute this fixture')\n"
    )
    for newline in ("\n", "\r\n", "\r"):
        original = codecs.BOM_UTF8 + source.replace("\n", newline).encode()
        oracle = class_base_loads(original, "compound.py")
        rows = compare_source(candidate, original, oracle)
        statuses = [row["status"] for row in rows]
        if statuses != [
            "exact_attribute",
            "exact_subscript",
            "exact_subscript",
            *(["unsupported_expression"] * 5),
            "no_load",
        ]:
            raise AssertionError(rows)
        for row, segments, lookup, root_bytes, brackets in zip(
            rows[:3],
            [["package", "api", "Base"], ["package", "api", "Base"], ["Ké", "B"]],
            ["local_slot", "namespace_or_global", "module_lookup"],
            [b"package", b"package", root.encode()],
            [None, b"[tuple[T, ...]]", b"[(str), tuple[int, ...]]"],
            strict=True,
        ):
            observed = row["candidate"]
            compound = observed["compound"]
            if (
                compound["segments"] != segments
                or observed["lookup"] != lookup
                or original[slice(*compound["root_span"])] != root_bytes
                or (
                    original[slice(*compound["type_arguments_span"])]
                    if compound["type_arguments_span"] is not None
                    else None
                )
                != brackets
            ):
                raise AssertionError(row)

        changed = [dict(row["candidate"]) for row in rows]
        changed[0].pop("compound")
        changed[1]["compound"] = {**changed[1]["compound"], "segments": ["package"]}
        changed[2]["compound"] = {
            **changed[2]["compound"],
            "type_arguments_span": changed[2]["compound"]["root_span"],
        }
        result = compare_rows(oracle, changed)
        if [row["status"] for row in result[:3]] != ["mismatch"] * 3:
            raise AssertionError(result)


def check_qualification(candidate):
    for source, accepted in (
        (b"class Child(pkg.Base): pass\n", True),
        (b"class Child(Base[int]): pass\n", True),
        (b"class Child(factory()): pass\n", False),
        (
            (
                b"class Exact(Base): pass\n"
                b"if False:\n    class WithoutCompilerEvidence(Base[int]): pass\n"
            ),
            False,
        ),
    ):
        oracle = class_base_loads(source, "qualification.py")
        rows = compare_source(candidate, source, oracle)
        if qualification_passed(Counter(row["status"] for row in rows)) != accepted:
            raise AssertionError(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    candidate = args.candidate.resolve(strict=True)
    first = compare_source(
        candidate, SCOPE_SOURCE, class_base_loads(SCOPE_SOURCE, "scope.py")
    )
    statuses = [row["status"] for row in first]
    if statuses != ["exact"] * 8 + ["exact_attribute", "no_load"]:
        raise AssertionError(first)

    extra = compare_source(
        candidate, EXTRA_SCOPES, class_base_loads(EXTRA_SCOPES, "extra.py")
    )
    if any(row["status"] != "exact" for row in extra):
        raise AssertionError([row for row in extra if row["status"] != "exact"])
    observed = {
        row["candidate"]["class_name"]: row["candidate"]["lookup"] for row in extra
    }
    if observed != EXTRA_EXPECTED:
        raise AssertionError(observed)

    wrong_lookup = [dict(row["candidate"]) for row in extra]
    wrong_lookup[0]["lookup"] = "namespace_lookup"
    wrong_lookup[1]["span"] = wrong_lookup[0]["span"]
    reference = class_base_loads(EXTRA_SCOPES, "extra.py")
    corrupted = compare_rows(reference, wrong_lookup)
    if [row["status"] for row in corrupted[:2]] != ["mismatch", "mismatch"]:
        raise AssertionError(corrupted[:2])
    try:
        compare_rows(reference, wrong_lookup[:-1])
    except ValueError as error:
        if "denominator differs" not in str(error):
            raise
    else:
        raise AssertionError("a missing candidate record was accepted")

    base = "Ke\u0301"
    bytes_source = codecs.BOM_UTF8 + f"class Ω({base}): pass\r\n".encode()
    bytes_rows = compare_source(
        candidate, bytes_source, class_base_loads(bytes_source, "original.py")
    )
    [row] = bytes_rows
    if row["status"] != "exact" or row["candidate"]["text"] != base:
        raise AssertionError(row)

    check_compound_bases(candidate)
    check_qualification(candidate)
    print(
        "Python binding controls passed: lexical slots, class scopes, dotted bases and brackets"
    )


if __name__ == "__main__":
    main()
