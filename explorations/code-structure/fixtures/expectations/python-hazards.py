# PEP 701 quote reuse, explicit continuation, soft keywords, and TYPE_CHECKING.
from typing import TYPE_CHECKING

# def FakePythonComment(): pass
text = "class FakePythonString: pass"
rendered = f"{dict(key="def FakePythonFString(): pass")["key"]}"
continued = 1 + \
    2
match = 3

if TYPE_CHECKING:
    class TypeOnly:
        pass


def inspect_match(value):
    match value:
        case {"kind": "def FakePythonPattern(): pass"}:
            def actual_in_case():
                return continued

            return actual_in_case()
    return match
