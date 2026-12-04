"""Strict, deliberately single-target audit for the nonshipping proof wheel."""

from __future__ import annotations

import base64
import csv
import hashlib
import importlib.util
import io
import json
import stat
import struct
import zipfile
from pathlib import Path, PurePosixPath

TARGET = "aarch64-apple-darwin"
TAG = "cp312-abi3-macosx_11_0_arm64"
PACKAGE = "fdu_packaging_probe"
WORKERS = {
    language: f"{PACKAGE}/_bin/fdu-parser-{language}" for language in ("python", "javascript")
}
# Thin/fat Mach-O in both byte orders, ELF, and PE, regardless of member suffix.
NATIVE_MAGICS = (
    b"\xfe\xed\xfa\xce",
    b"\xce\xfa\xed\xfe",
    b"\xfe\xed\xfa\xcf",
    b"\xcf\xfa\xed\xfe",
    b"\xca\xfe\xba\xbe",
    b"\xbe\xba\xfe\xca",
    b"\xca\xfe\xba\xbf",
    b"\xbf\xba\xfe\xca",
    b"\x7fELF",
    b"MZ",
)
atomic_spec = importlib.util.spec_from_file_location(
    "atomic_write", Path(__file__).resolve().parents[3] / "scripts/atomic_write.py"
)
assert atomic_spec is not None and atomic_spec.loader is not None
atomic_write = importlib.util.module_from_spec(atomic_spec)
atomic_spec.loader.exec_module(atomic_write)


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def record_hash(data: bytes) -> str:
    digest = hashlib.sha256(data).digest()
    return "sha256=" + base64.urlsafe_b64encode(digest).rstrip(b"=").decode()


def version(value: int) -> list[int]:
    return [value >> 16, (value >> 8) & 255, value & 255]


def native_metadata(data: bytes, *, executable: bool) -> dict:
    """Read Mach-O headers, not output from an executable under examination."""
    require(len(data) >= 32, "native header is truncated")
    magic, cpu, subtype, kind, count, size, _, _ = struct.unpack_from("<IiiIIIII", data)
    require(magic == 0xFEEDFACF, "native magic is not a thin 64-bit Mach-O")
    require(cpu == 0x0100000C and subtype == 0, "native architecture is not generic arm64")
    require(kind == (2 if executable else 6), "native file type differs")
    end = 32 + size
    require(end <= len(data), "native load commands are truncated")
    offset = 32
    floors, libraries, loaders = [], [], []
    for _ in range(count):
        require(offset + 8 <= end, "native load command header is truncated")
        command, length = struct.unpack_from("<II", data, offset)
        require(length >= 8 and length % 8 == 0 and offset + length <= end, "bad load command size")
        if command == 0x32:  # LC_BUILD_VERSION
            require(length >= 24, "native build version is truncated")
            platform, minimum, _, tools = struct.unpack_from("<IIII", data, offset + 8)
            require(platform == 1, "native platform is not macOS")
            require(24 + tools * 8 == length, "native build tools are truncated")
            floors.append(version(minimum))
        elif command in (0xC, 0x80000018, 0x8000001F, 0x20, 0x80000023, 0xE):
            minimum = 12 if command == 0xE else 24
            require(length >= minimum, "native linkage command is truncated")
            start = struct.unpack_from("<I", data, offset + 8)[0]
            require(minimum <= start < length, "bad native linkage string offset")
            raw = data[offset + start : offset + length]
            require(b"\0" in raw, "unterminated native linkage string")
            name = raw.split(b"\0", 1)[0].decode("utf-8")
            if command == 0xE:
                loaders.append(name)
            else:
                require(
                    name.startswith(("/usr/lib/", "/System/Library/Frameworks/"))
                    and ".." not in PurePosixPath(name).parts,
                    f"non-system native linkage: {name}",
                )
                libraries.append(name)
        require(command != 0x8000001C, "native RPATH is not qualified")
        offset += length
    require(offset == end, "native load command count differs")
    require(
        len(floors) == 1 and floors[0] <= [11, 0, 0], "native deployment floor exceeds wheel tag"
    )
    require(bool(libraries), "native system linkage is absent")
    require(loaders == (["/usr/lib/dyld"] if executable else []), "native loader differs")
    return {
        "architecture": "arm64",
        "kind": kind,
        "minimum_macos": floors[0],
        "libraries": libraries,
    }


def read_wheel(path: Path) -> tuple[dict[str, bytes], dict[str, zipfile.ZipInfo]]:
    with zipfile.ZipFile(path) as archive:
        entries = archive.infolist()
        names = [entry.filename for entry in entries]
        require(len(set(names)) == len(names), "duplicate wheel member")
        for entry in entries:
            name = PurePosixPath(entry.filename)
            require(
                not name.is_absolute() and ".." not in name.parts and "\\" not in entry.filename,
                "unsafe wheel member path",
            )
            require(not stat.S_ISLNK(entry.external_attr >> 16), "wheel symlink is not qualified")
        return (
            {entry.filename: archive.read(entry) for entry in entries},
            {entry.filename: entry for entry in entries},
        )


def audit_wheel(path: Path, inputs: dict) -> dict:
    require(path.name.endswith(f"-{TAG}.whl"), "wheel filename target differs")
    require(inputs["target"] == TARGET, "requested target is not qualified")
    contents, entries = read_wheel(path)
    records = [name for name in contents if name.endswith(".dist-info/RECORD")]
    require(len(records) == 1, "wheel must contain one RECORD")
    record = records[0]
    rows = list(csv.reader(io.StringIO(contents[record].decode())))
    require(all(len(row) == 3 for row in rows), "invalid RECORD row")
    require(len({row[0] for row in rows}) == len(rows), "duplicate RECORD row")
    require({row[0] for row in rows} == set(contents), "RECORD inventory differs")
    for name, digest, length in rows:
        if name == record:
            require(digest == length == "", "RECORD self-entry differs")
        else:
            require(digest == record_hash(contents[name]), f"RECORD hash differs: {name}")
            require(length == str(len(contents[name])), f"RECORD length differs: {name}")
    metadata = record.removesuffix("RECORD") + "WHEEL"
    tags = [
        line[5:] for line in contents[metadata].decode().splitlines() if line.startswith("Tag: ")
    ]
    require(tags == [TAG], "wheel metadata target differs")
    require(
        json.loads(contents[f"{PACKAGE}/inputs.json"]) == inputs, "wheel input manifest differs"
    )
    expected = set(WORKERS.values())
    require(
        {name for name in contents if name.startswith(f"{PACKAGE}/_bin/")} == expected,
        "worker inventory differs",
    )
    extensions = [name for name in contents if name.endswith(".so")]
    require(
        len(extensions) == 1 and extensions[0].startswith(f"{PACKAGE}/_native."),
        "extension inventory differs",
    )
    native_members = expected | set(extensions)
    unexpected = {
        name
        for name, data in contents.items()
        if name not in native_members
        and (data.startswith(NATIVE_MAGICS) or name.endswith((".dylib", ".dll", ".exe", ".pyd")))
    }
    require(not unexpected, f"unexpected native member: {sorted(unexpected)}")
    natives = {}
    for language, name in WORKERS.items():
        mode = entries[name].external_attr >> 16
        require(stat.S_ISREG(mode) and mode & 0o111 == 0o111, "worker executable mode differs")
        natives[language] = native_metadata(contents[name], executable=True)
        require(
            sha256(contents[name]) == inputs["workers"][language]["sha256"],
            "worker identity differs",
        )
        natives[language].update(
            {"sha256": sha256(contents[name]), "mode": oct(stat.S_IMODE(mode))}
        )
    natives["extension"] = native_metadata(contents[extensions[0]], executable=False)
    return {
        "wheel": path.name,
        "sha256": sha256(path.read_bytes()),
        "tag": TAG,
        "natives": natives,
        "native_members": sorted(native_members),
        "record_entries": len(rows),
    }


def mutated_wheel(source: Path, destination: Path, mutation: str) -> None:
    """Keep RECORD valid so rejection proves more than a broken ZIP hash."""
    contents, entries = read_wheel(source)
    name = WORKERS["python"]
    if mutation == "missing":
        del contents[name]
    elif mutation == "text":
        contents[name] = b"not a native executable\n" * 4
    elif mutation == "wrong-target":
        data = bytearray(contents[name])
        struct.pack_into("<i", data, 4, 0x01000007)  # x86_64
        contents[name] = bytes(data)
    elif mutation == "identity":
        contents[name] = contents[WORKERS["javascript"]]
    elif mutation == "file-type":
        data = bytearray(contents[name])
        struct.pack_into("<I", data, 12, 6)  # MH_DYLIB instead of MH_EXECUTE
        contents[name] = bytes(data)
    elif mutation == "floor":
        data = bytearray(contents[name])
        offset = 32
        for _ in range(struct.unpack_from("<I", data, 16)[0]):
            command, length = struct.unpack_from("<II", data, offset)
            if command == 0x32:
                struct.pack_into("<I", data, offset + 12, 12 << 16)
                break
            offset += length
        else:
            raise ValueError("control could not find LC_BUILD_VERSION")
        contents[name] = bytes(data)
    elif mutation == "linkage":
        original = b"/usr/lib/libSystem.B.dylib"
        require(original in contents[name], "control could not find system linkage")
        contents[name] = contents[name].replace(original, b"/bad/lib/libSystem.B.dylib")
    elif mutation == "upward-linkage":
        name = next(name for name in contents if name.endswith(".so"))
        data = bytearray(contents[name])
        offset = 32
        for _ in range(struct.unpack_from("<I", data, 16)[0]):
            command, length = struct.unpack_from("<II", data, offset)
            if command == 0xC:
                struct.pack_into("<I", data, offset, 0x80000023)  # LC_LOAD_UPWARD_DYLIB
                start = offset + struct.unpack_from("<I", data, offset + 8)[0]
                require(data[start : start + 5] == b"/usr/", "control needs a system dylib")
                data[start : start + 4] = b"/bad"
                break
            offset += length
        else:
            raise ValueError("control could not find an extension dylib load")
        contents[name] = bytes(data)
    elif mutation == "extra-native":
        extension = next(name for name in contents if name.endswith(".so"))
        name = f"{PACKAGE}/unlisted-payload"
        contents[name] = contents[extension]
        entries[name] = zipfile.ZipInfo(name)
        entries[name].external_attr = (stat.S_IFREG | 0o755) << 16
    elif mutation == "mode":
        entries[name].external_attr = (stat.S_IFREG | 0o644) << 16
    elif mutation == "record":
        contents[name] += b"changed without updating RECORD"
    else:
        raise ValueError(f"unknown control: {mutation}")
    if mutation != "record":
        record = next(name for name in contents if name.endswith(".dist-info/RECORD"))
        output = io.StringIO(newline="")
        writer = csv.writer(output, lineterminator="\n")
        for member, data in sorted(contents.items()):
            writer.writerow(
                [
                    member,
                    "" if member == record else record_hash(data),
                    "" if member == record else len(data),
                ]
            )
        contents[record] = output.getvalue().encode()
    destination.parent.mkdir(parents=True)
    with (
        atomic_write.open_atomic(destination, "wb") as output,
        zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED) as archive,
    ):
        for name, data in contents.items():
            archive.writestr(entries[name], data)


def negative_controls(wheel: Path, inputs: dict, directory: Path) -> dict:
    controls = {}
    for mutation, message in {
        "missing": "worker inventory differs",
        "text": "native magic",
        "wrong-target": "native architecture",
        "identity": "worker identity differs",
        "file-type": "native file type differs",
        "floor": "native deployment floor",
        "linkage": "non-system native linkage",
        "upward-linkage": "non-system native linkage",
        "extra-native": "unexpected native member",
        "mode": "worker executable mode differs",
        "record": "RECORD hash differs",
    }.items():
        altered = directory / mutation / wheel.name
        mutated_wheel(wheel, altered, mutation)
        try:
            audit_wheel(altered, inputs)
        except ValueError as error:
            require(message in str(error), f"{mutation} rejected for an unrelated reason: {error}")
            controls[mutation] = {"rejected": True, "reason": str(error)}
        else:
            raise ValueError(f"{mutation} wheel was accepted")
    return controls
