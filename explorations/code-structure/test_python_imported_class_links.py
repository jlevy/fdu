"""Exercise authored Python bindings and closed source-module target resolution."""

import argparse
import codecs
import hashlib
import sys
import tempfile
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_imported_class_links import compare_inventory

IMPORTER = """
from .target import Café as Base
from . import PkgBase
from pkg.target import Café as Absolute
from .duplicate import Repeat
from .opaque import _Holder__Base as Opaque
from missing.pkg import Missing
from .namespace import Space
from .ordinary.nested import NotPackage
from .. import Escaped
from .importer import Loop as Circular
from .target import Café as Changed
from .target import Nobody as Unknown
class Child(Base, PkgBase, Absolute, Repeat, Opaque, Missing, Space, NotPackage,
            Escaped, Circular, Changed, Unknown, Later): pass
from .target import Café as Later
if False:
    Changed = object
class Generic[T](Base): pass
def nested():
    class Inner(Base): pass
class Compound(Base[T]): pass
class Loop: pass
raise RuntimeError("source should never execute")
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    candidate = args.candidate.resolve(strict=True)
    sources = {
        "pkg/__init__.py": b"class PkgBase: pass\n",
        "pkg/importer.py": codecs.BOM_UTF8 + IMPORTER.replace("\n", "\r\n").encode(),
        "pkg/target.py": codecs.BOM_UTF8
        + "@decorate\r\nclass Café[T]: pass\r\n".encode(),
        "pkg/duplicate.py": b"class Repeat: pass\nif False: Repeat = None\n",
        "pkg/opaque.py": (
            b"class _Holder__Base: pass\nclass Holder:\n    global __Base\n"
        ),
        "pkg/ordinary.py": b"pass\n",
        "pkg/wildcard.py": (
            b"from .target import Caf\xc3\xa9 as Base\nfrom .ordinary import *\n"
            b"class OpaqueChild(Base): pass\n"
        ),
    }
    sources = {PurePosixPath(name): content for name, content in sources.items()}
    inventory = {
        path: hashlib.sha256(contents).hexdigest() for path, contents in sources.items()
    }
    inventory[PurePosixPath("pkg/namespace/marker.txt")] = "fixture-marker"
    with tempfile.TemporaryDirectory(prefix="fdu-import-class-test-") as directory:
        root = Path(directory)
        for path in inventory:
            (root / path).parent.mkdir(parents=True, exist_ok=True)
            if path in sources:
                (root / path).touch(exist_ok=False)
        files, summary = compare_inventory(candidate, sources, inventory, root)
    assert not summary["mismatched_files"], files
    assert summary["files"] == 7
    records = {file["path"]: file for file in files}
    imports = records["pkg/importer.py"]["bases"]
    assert [row["outcome"] for row in imports] == [
        "linked",
        "linked",
        "linked",
        "no_unique_source_class",
        "no_unique_source_class",
        "external",
        "namespace",
        "not_package",
        "invalid_relative",
        "self_import",
        "multiple_writes",
        "no_unique_source_class",
        "no_prior_import",
        "outside_scope",
        "outside_scope",
        "outside_scope",
    ]
    importer = sources[PurePosixPath("pkg/importer.py")]
    target = sources[PurePosixPath("pkg/target.py")]
    first = imports[0]
    assert first["binding"] == "Base" and first["member"] == "Café"
    assert first["target_path"] == "pkg/target.py"
    assert first["target_class_start"] == target.index(b"class ")
    start, end = first["import_span"]
    assert importer[start:end] == "Café as Base".encode()
    assert imports[1]["target_path"] == "pkg/__init__.py"
    assert [row["outcome"] for row in records["pkg/wildcard.py"]["bases"]] == [
        "opaque_module_binding"
    ]
    print("Python imported-class controls passed")


if __name__ == "__main__":
    main()
