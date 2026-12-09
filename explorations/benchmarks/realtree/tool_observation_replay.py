"""Offline structural replay of a comparison and its private observation bundle.

This reads no executable or subject path named by a receipt and launches nothing.
Only explicitly supplied binary artifacts are rehashed. A consistent receipt is not
proof that its self-reported process, corpus, provenance or host facts are authentic.
The result therefore never grants claim-grade status or dispatches to the ledger.

The supported transport is fdu.tool-observations/1 with the fixed-N v3 schedule.
POSIX canonical root spellings are required; alias provenance is not reconstructed.
Manifest, measurement and content references accept additive JSON metadata, as
specified by the public soft schema. Private record/context/result/raw/wait4 and
host-pressure envelopes also accept annotations. Only required fields enter replay;
ignored fields cannot override them, authorize extra files or establish a claim.
Full stored bytes remain digest-bound and all JSON still rejects duplicate keys.

Native/converted resource maps, argv/environment policy, sample metrics, fixed-N
order and recomputed v3 statistics remain closed contracts. Before/after host
snapshots must match the redacted report exactly, even when their envelopes carry
additional notes. Supporting new measured quantities requires explicit semantics.

Limits reject oversized input, never truncate it. Defaults may be raised explicitly
for a preregistered corpus. Gzip identity is its complete uncompressed content, not
compression headers. Files and their directory namespace must remain immutable
during this offline audit. Per-file descriptor checks do not provide a transactional
snapshot or containment against concurrent ancestor-directory replacement. Optional
replay fails closed where nonblocking, no-follow opens are unavailable; ordinary
comparison paths do not invoke it.
"""

from __future__ import annotations

import argparse
import copy
import gzip
import hashlib
import json
import math
import os
import posixpath
import re
import stat
import sys
import zlib
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any, cast

from benchmarks.realtree import compare_tools, measure

SCHEMA = "fdu.tool-observation-audit/1"
NATIVE_COUNTS = {
    "major_faults": "ru_majflt",
    "minor_faults": "ru_minflt",
    "input_blocks": "ru_inblock",
    "output_blocks": "ru_oublock",
    "voluntary_context_switches": "ru_nvcsw",
    "involuntary_context_switches": "ru_nivcsw",
}
RESOURCE_KEYS = {"user_cpu_ns", "system_cpu_ns", "peak_rss_bytes", *NATIVE_COUNTS}
RUSAGE_KEYS = {
    "ru_utime",
    "ru_stime",
    "ru_maxrss",
    "ru_ixrss",
    "ru_idrss",
    "ru_isrss",
    "ru_minflt",
    "ru_majflt",
    "ru_nswap",
    "ru_inblock",
    "ru_oublock",
    "ru_msgsnd",
    "ru_msgrcv",
    "ru_nsignals",
    "ru_nvcsw",
    "ru_nivcsw",
}
IDENTITY = ("pair", "tool", "ordinal", "warmup", "phase")


class AuditError(ValueError):
    """An observation cannot support the requested mechanical replay."""


@dataclass(frozen=True)
class Limits:
    json_bytes: int = 32 * 1024 * 1024
    blob_bytes: int = 256 * 1024 * 1024
    total_output_bytes: int = 1024 * 1024 * 1024
    observations: int = 10000


DEFAULT_LIMITS = Limits()


def require(condition: bool, message: str) -> None:
    if not condition:
        raise AuditError(message)


def integer(value: Any, label: str, minimum: int = 0) -> int:
    require(type(value) is int and value >= minimum, f"invalid {label}")
    return value


def number(value: Any, label: str) -> float:
    require(type(value) in (int, float), f"invalid {label}")
    require(math.isfinite(value) and value >= 0, f"invalid {label}")
    return value


def required_fields(value: Any, keys: set[str], label: str) -> dict[str, Any]:
    """Read a soft object's required projection without trusting extension metadata."""
    require(type(value) is dict and keys <= set(value), f"invalid {label} required fields")
    return {key: value[key] for key in keys}


def exact_fields(value: Any, keys: set[str], label: str) -> dict[str, Any]:
    """Keep closed numeric maps tied to the supported v3 resource contract."""
    fields = required_fields(value, keys, label)
    require(set(value) == keys, f"invalid {label} fields")
    return fields


def digest(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def canonical(value: Any) -> str:
    return json.dumps(value, sort_keys=True, allow_nan=False, separators=(",", ":"))


def same(actual: Any, expected: Any, label: str) -> None:
    require(canonical(actual) == canonical(expected), f"{label} disagrees with replay")


def parse_json(raw: bytes, label: str) -> dict[str, Any]:
    def pairs(items):
        result = {}
        for key, value in items:
            require(key not in result, f"duplicate JSON key in {label}")
            result[key] = value
        return result

    def constant(_value):
        raise AuditError(f"nonfinite JSON number in {label}")

    def finite_float(value):
        parsed = float(value)
        require(math.isfinite(parsed), f"nonfinite JSON number in {label}")
        return parsed

    try:
        result = json.loads(
            raw, object_pairs_hook=pairs, parse_constant=constant, parse_float=finite_float
        )
    except (UnicodeError, json.JSONDecodeError, RecursionError, ValueError) as error:
        raise AuditError(f"invalid JSON in {label}") from error
    require(type(result) is dict, f"{label} must be an object")
    return result


def read_regular(path: Path, maximum: int) -> bytes:
    """Read a bounded regular file, refusing unsafe replacement descriptors.

    Nonblocking open avoids waiting on a FIFO substituted after lstat. The descriptor
    must prove its type, identity and size before any read. This does not impose an
    I/O deadline on a filesystem or freeze a mutable directory namespace.
    """
    integer(maximum, "read limit")
    if os.name != "posix" or not all(
        hasattr(os, flag) for flag in ("O_NONBLOCK", "O_NOFOLLOW", "O_CLOEXEC")
    ):
        raise AuditError("bounded no-follow evidence reads are unavailable on this platform")
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode), "evidence path is not a regular file")
    require(0 <= info.st_size <= maximum, "evidence file exceeds the read limit")
    fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW | os.O_CLOEXEC)
    try:
        opened = os.fstat(fd)
        require(stat.S_ISREG(opened.st_mode), "opened evidence is not a regular file")
        require(0 <= opened.st_size <= maximum, "opened evidence exceeds the read limit")
        require(
            (opened.st_dev, opened.st_ino, opened.st_size)
            == (info.st_dev, info.st_ino, info.st_size),
            "evidence changed while opening",
        )
        # Keep one owner even if fdopen itself fails. Read at most the observed size
        # plus one byte, so concurrent growth cannot consume the entire configured cap.
        with os.fdopen(fd, "rb", closefd=False) as handle:
            raw = handle.read(opened.st_size + 1)
        after = os.fstat(fd)
        require(
            (after.st_dev, after.st_ino, after.st_size)
            == (opened.st_dev, opened.st_ino, opened.st_size),
            "evidence changed while reading",
        )
        require(len(raw) == opened.st_size, "evidence size changed")
        return raw
    finally:
        os.close(fd)


def reference(value: Any, expected: str, maximum: int) -> tuple[str, int]:
    ref = required_fields(value, {"path", "sha256", "bytes"}, "content reference")
    require(ref["path"] == expected, "unexpected content reference path")
    require(
        type(ref["sha256"]) is str and re.fullmatch(r"[0-9a-f]{64}", ref["sha256"]) is not None,
        "invalid content digest",
    )
    size = integer(ref["bytes"], "content byte size")
    require(size <= maximum, "declared content exceeds the read limit")
    return ref["sha256"], size


def require_directory_members(directory: Path, expected: set[str], label: str) -> None:
    remaining = expected.copy()
    with os.scandir(directory) as entries:
        for entry in entries:
            require(entry.name in remaining, label)
            remaining.remove(entry.name)
    require(not remaining, label)


def read_blob(root: Path, ref: dict[str, Any], limits: Limits) -> bytes:
    claimed = ref.get("sha256")
    sha, size = reference(ref, f"blobs/{claimed}.gz", limits.blob_bytes)
    # Compressed bytes are capped too; arbitrary compression metadata must not
    # turn a tiny declared output into an unbounded input.
    compressed = read_regular(root / ref["path"], limits.blob_bytes + 1024 * 1024)
    import io

    try:
        with gzip.GzipFile(fileobj=io.BytesIO(compressed), mode="rb") as source:
            raw = source.read(size + 1)  # Forces EOF/trailer verification at exact size.
    except (OSError, EOFError, zlib.error) as error:
        raise AuditError("invalid compressed output") from error
    require(len(raw) == size and digest(raw) == sha, "output bytes or digest disagree")
    return raw


def schedule(document: dict[str, Any], limits: Limits) -> list[tuple[Any, ...]]:
    require(document.get("schema") == "fdu-tool-comparison-v3", "unsupported comparison schema")
    conditions = document["conditions"]
    require(type(conditions) is dict, "invalid comparison conditions")
    trials = integer(conditions["trials"], "trial count", 3)
    warmups = integer(conditions["warmups"], "warm-up count", 1)
    require(
        conditions["stopping_rule"] == "fixed-N-no-optional-stopping-v1",
        "unsupported stopping rule",
    )
    require(
        conditions["schedule"] == "competitor-adjacent-fdu-anchor-v1"
        and conditions["interleaved"] is True,
        "unsupported schedule",
    )
    require(
        conditions["confidence_interval"] == "paired-bootstrap-median-95-v1",
        "unsupported statistics version",
    )
    competitors, anchor = document["competitor_order"], document["anchor"]
    require(type(anchor) is str and bool(anchor), "invalid anchor")
    require(
        type(competitors) is list
        and bool(competitors)
        and all(type(n) is str and n for n in competitors),
        "invalid competitors",
    )
    require(
        len(set(competitors)) == len(competitors) and anchor not in competitors,
        "duplicate tool identity",
    )
    require(
        type(document["tools"]) is dict and set(document["tools"]) == {anchor, *competitors},
        "tool membership disagrees",
    )
    count = 2 * (trials + warmups) * len(competitors)
    require(count <= limits.observations, "sample count exceeds the observation limit")
    require(
        type(document["samples"]) is list and len(document["samples"]) == count,
        "fixed-N sample count disagrees",
    )
    expected = []
    for ordinal in range(-warmups, trials):
        offset = (ordinal + warmups) % len(competitors)
        ordered = competitors[offset:] + competitors[:offset]
        if (ordinal + warmups) % 2:
            ordered = list(reversed(ordered))
        for position, competitor in enumerate(ordered):
            arms = (anchor, competitor) if (ordinal + position) % 2 == 0 else (competitor, anchor)
            for arm in arms:
                expected.append((competitor, arm, ordinal, ordinal < 0))
    actual = []
    for sample in cast(list[dict[str, Any]], document["samples"]):
        require(type(sample) is dict, "invalid sample")
        require(
            type(sample["ordinal"]) is int and type(sample["warmup"]) is bool,
            "invalid sample ordinal",
        )
        actual.append(tuple(sample[k] for k in IDENTITY[:-1]))
    same(actual, expected, "fixed-N sample order")
    observations = []
    for identity in expected:
        tool = cast(dict[str, Any], document["tools"][identity[1]])
        require(tool["name"] == identity[1], "tool name disagrees")
        if tool.get("setup_command"):
            observations.append((*identity, "setup"))
        observations.append((*identity, "timed"))
    require(
        len(observations) <= limits.observations, "setup/timed count exceeds the observation limit"
    )
    return observations


def resources(record: dict[str, Any]) -> tuple[dict[str, Any], list[str]]:
    result = record["result"]
    integer(result["wall_ns"], "wall time")
    require(type(result["timed_out"]) is bool, "invalid timeout flag")
    exit_code = result["exit_code"]
    require(
        exit_code is None or (type(exit_code) is int and -127 <= exit_code <= 255),
        "invalid exit code",
    )
    floor = result["peak_rss_floor_bytes"]
    if floor is not None:
        integer(floor, "RSS floor")
    wait = required_fields(
        record["raw_observation"]["wait4"],
        {"available", "completed", "status", "error", "platform", "ru_maxrss_unit", "rusage"},
        "wait4",
    )
    require(
        type(wait["available"]) is bool and type(wait["platform"]) is str,
        "invalid wait4 availability",
    )
    platform = wait["platform"]
    unit = (
        "bytes"
        if platform == "darwin"
        else "KiB"
        if platform.startswith("linux")
        else "platform-native-unvalidated"
    )
    same(wait["ru_maxrss_unit"], unit, "native RSS unit")
    missing = []
    if not wait["available"]:
        require(
            all(wait[k] is None for k in ("completed", "status", "error", "rusage")),
            "unavailable wait4 carries counters",
        )
    else:
        require(type(wait["completed"]) is bool, "invalid reaper completion")
        require(
            wait["error"] is None or (type(wait["error"]) is str and bool(wait["error"])),
            "invalid reaper error",
        )
        if not wait["completed"]:
            require(result["timed_out"] is True, "unfinished reaper lacks a timeout")
        if wait["error"] is not None:
            require(
                wait["status"] is None and wait["rusage"] is None and exit_code is None,
                "failed wait4 carries successful termination evidence",
            )
        if wait["status"] is None:
            require(exit_code is None, "exit code lacks a wait status")
        else:
            status = integer(wait["status"], "wait status")
            require(status < 65536 and (status & 0x7F) != 0x7F, "nonterminal wait status")
            expected_exit = (status >> 8) & 0xFF if (status & 0x7F) == 0 else -(status & 0x7F)
            same(exit_code, expected_exit, "wait4 exit code")
        if wait["completed"] and wait["error"] is None:
            require(
                wait["rusage"] is not None and wait["status"] is not None,
                "successful wait4 lost its counters",
            )
    usage = wait["rusage"]
    expected = dict.fromkeys(RESOURCE_KEYS)
    if usage is None:
        missing.extend(sorted(RESOURCE_KEYS | {"cpu_ns"}))
    else:
        require(
            wait["available"] and unit != "platform-native-unvalidated",
            "resource platform is unsupported",
        )
        exact_fields(usage, RUSAGE_KEYS, "native rusage")
        for key, value in usage.items():
            if key in ("ru_utime", "ru_stime"):
                number(value, key)
            elif value is not None:
                integer(value, key)
        expected["user_cpu_ns"] = round(number(usage["ru_utime"], "user CPU") * 1_000_000_000)
        expected["system_cpu_ns"] = round(number(usage["ru_stime"], "system CPU") * 1_000_000_000)
        peak = integer(usage["ru_maxrss"], "native peak RSS") * (1024 if unit == "KiB" else 1)
        require(
            platform.startswith("linux") or floor is None,
            "RSS floor has no supported platform meaning",
        )
        expected["peak_rss_bytes"] = None if floor is not None and peak <= floor else peak
        if expected["peak_rss_bytes"] is None or (platform.startswith("linux") and floor is None):
            missing.append("peak_rss_bytes")
        for field, native in NATIVE_COUNTS.items():
            expected[field] = integer(usage[native], native)
    exact_fields(result["resources"], RESOURCE_KEYS, "converted resources")
    same(result["resources"], expected, "raw wait4 conversion")
    user, system = expected["user_cpu_ns"], expected["system_cpu_ns"]
    return {
        **expected,
        "wall_ns": result["wall_ns"],
        "cpu_ns": None if user is None or system is None else user + system,
    }, missing


def command(record: dict[str, Any], identity: dict[str, Any], bindings: dict[Any, Any]) -> None:
    context, result, raw = record["context"], record["result"], record["raw_observation"]
    template = identity["setup_command" if context["phase"] == "setup" else "command"]
    argv = result["argv"]
    require(
        type(template) is list and type(argv) is list and len(template) == len(argv) and bool(argv),
        "command length disagrees",
    )
    require(
        all(type(x) is str and "\0" not in x for x in [*argv, *template]),
        "invalid command argument",
    )
    require(
        template[0] == "{binary}" and "{root}" in template,
        "command identity needs explicit binary and root arguments",
    )
    require(type(raw["cwd"]) is str and raw["cwd"].startswith("/"), "unsupported launch cwd")
    integer(raw["pid"], "process id", 1)
    env = cast(dict[str, str], raw["environment"])
    require(
        type(env) is dict and all(type(k) is str and type(v) is str for k, v in env.items()),
        "invalid child environment",
    )
    require(
        set(env) <= {"LANG", "LC_ALL", "TZ", "XDG_CACHE_HOME", "FDU_SCAN_DIAGNOSTICS"},
        "unexpected child environment override",
    )
    for key, value in {"LANG": "C", "LC_ALL": "C", "TZ": "UTC"}.items():
        same(env.get(key), value, "base child environment")
    summary = context["contract"] in compare_tools.FDU_SUMMARY_CONTRACTS
    same(env.get("FDU_SCAN_DIAGNOSTICS"), "1" if summary else None, "diagnostics environment")
    tool_key = context["tool"]
    bound_binary = bindings.setdefault(("binary", tool_key), argv[0])
    same(argv[0], bound_binary, "per-tool executable spelling")
    same(raw["cwd"], bindings.setdefault("cwd", raw["cwd"]), "launch cwd")
    timeout = number(context["timeout_seconds"], "timeout")
    require(timeout > 0, "timeout must be positive")
    same(timeout, bindings.setdefault("timeout", timeout), "timeout configuration")
    cache = env.get("XDG_CACHE_HOME")
    require(
        "cache_scope" not in identity or cache is not None,
        "declared cache scope has no environment binding",
    )
    if cache is not None:
        require(bool(cache) and cache.startswith("/"), "invalid cache directory")
        scope = identity.get("cache_scope", "comparison")
        require(scope in ("comparison", "tool", "sample"), "unknown cache scope")
        key = ("cache", scope, tool_key if scope != "comparison" else None)
        if scope == "sample":
            key += (context["pair"], context["ordinal"], context["warmup"])
        if key not in bindings:
            require(
                cache not in bindings.setdefault("cache_homes", set()),
                "distinct cache scopes reused a directory",
            )
            bindings["cache_homes"].add(cache)
        same(cache, bindings.setdefault(key, cache), "cache scope")
    builtin = compare_tools.CONTRACTS.get(context["contract"])
    if builtin is not None:
        require(
            builtin.writes_cache == (cache is not None),
            "cache environment disagrees with known contract",
        )
        same(identity["command"], list(builtin.argv), "known contract command")
        same(identity.get("setup_command", []), list(builtin.setup_argv), "known contract setup")
        same(identity["work_class"], builtin.work_class, "known contract work class")
        same(
            identity.get("primary_metric", "wall_ns"),
            builtin.primary_metric,
            "known contract primary metric",
        )
        same(
            identity.get("cache_scope", "comparison"),
            builtin.cache_scope,
            "known contract cache scope",
        )
    for declared, actual in zip(template, argv, strict=True):
        if declared == "{binary}":
            same(actual, bound_binary, "binary command argument")
        elif declared == "{root}":
            same(actual, bindings.setdefault("root", actual), "subject argument")
        elif "{cache}" in declared:
            require(cache is not None, "cache argument has no environment binding")
            same(actual, declared.replace("{cache}", cache), "cache command argument")
        else:
            same(actual, declared, "literal command argument")


def local_checks(
    record: dict[str, Any],
    stdout: bytes,
    stderr: bytes,
    sample: dict[str, Any],
    document: dict[str, Any],
) -> list[str]:
    context, result = record["context"], record["result"]
    reasons = []
    if result["timed_out"]:
        reasons.append("command timed out")
    if result["exit_code"] != 0:
        reasons.append(f"command exited with {result['exit_code']}")
    pressure = required_fields(context["host_pressure"], {"before", "after"}, "host pressure")
    reported_pressure = required_fields(
        sample["host_pressure"], {"before", "after"}, "reported host pressure"
    )
    same(pressure, reported_pressure, "timed host observations")
    require(all(type(v) is dict for v in pressure.values()), "invalid pressure snapshot")
    conditions = document["conditions"]
    require(conditions["host_regime"] in measure.HOST_REGIMES, "unsupported host regime")
    workers = integer(
        conditions["host_acceptance"]["controlled_load_workers"], "controlled worker count"
    )
    for snapshot in pressure.values():
        if snapshot.get("logical_cpu_count") is not None:
            integer(snapshot["logical_cpu_count"], "logical CPU count", 1)
    regime = measure.HostRegime(conditions["host_regime"], {}, load_workers=workers)
    reasons.extend(measure._host_pressure_reasons(regime, pressure["before"], pressure["after"]))
    decoded = stderr.decode("utf-8", errors="replace")
    diagnostic = None
    semantic_sha, semantic_total, oracle_error, code_totals = None, None, None, None
    contract = context["contract"]
    if contract in compare_tools.FDU_SUMMARY_CONTRACTS:
        diagnostic, decoded, failures = compare_tools._extract_scan_diagnostics(decoded)
        reasons.extend(failures)
        reasons.extend(
            measure._validate_scan_diagnostics(
                diagnostic,
                require_macos_backend=record["raw_observation"]["wait4"]["platform"] == "darwin",
                expected_dirs_read=document["tree"]["counts"].get("directories"),
            )
        )
        if decoded.strip():
            reasons.append("fdu reported unexpected stderr outside the policy trace")
        semantic_sha, summary, clock, failure = compare_tools._summary_semantics(stdout)
        if failure is not None:
            reasons.append(failure)
        elif summary is not None:
            oracle_error = compare_tools._summary_oracle_error(summary, document["tree"], clock)
            if oracle_error is not None:
                reasons.append(oracle_error)
    elif contract == "dust":
        semantic_total, oracle_error = compare_tools._dust_semantics(
            stdout, decoded, document["tree"]
        )
        if oracle_error is not None:
            reasons.append(oracle_error)
    builtin = compare_tools.CONTRACTS.get(contract)
    if builtin is not None and builtin.code_table is not None:
        code_totals, failure = compare_tools._code_table_totals(builtin.code_table, stdout, decoded)
        if failure is not None:
            reasons.append(failure)
    for key, value in {
        "scan_diagnostics": diagnostic,
        "semantic_sha256": semantic_sha,
        "semantic_total_bytes": semantic_total,
        "summary_oracle_error": oracle_error,
        "code_totals": code_totals,
    }.items():
        same(sample[key], value, key)
    for stream, value in (
        ("stdout", stdout),
        ("stderr", decoded.encode("utf-8", errors="replace")),
    ):
        same(sample[stream + "_bytes"], len(value), stream + " length")
        same(sample[stream + "_sha256"], digest(value), stream + " digest")
    return reasons


def audit(
    measurement: Path,
    private: Path,
    *,
    binaries: Mapping[str, Path] | None = None,
    limits: Limits = DEFAULT_LIMITS,
) -> dict[str, Any]:
    """Verify a complete immutable bundle, returning only redacted structural findings."""
    try:
        return _audit(measurement, private, binaries=binaries, limits=limits)
    except AuditError:
        raise
    except (
        OSError,
        ValueError,
        TypeError,
        KeyError,
        IndexError,
        OverflowError,
        RecursionError,
    ) as error:
        raise AuditError(f"malformed or unreadable evidence ({type(error).__name__})") from error


def _audit(
    measurement: Path, private: Path, *, binaries: Mapping[str, Path] | None, limits: Limits
) -> dict[str, Any]:
    for limit in vars(limits).values():
        integer(limit, "audit limit", 1)
    for directory in (private, private / "records", private / "blobs"):
        require(
            stat.S_ISDIR(directory.lstat().st_mode),
            "private evidence directory is a link or non-directory",
        )
    require_directory_members(
        private, {"manifest.json", "records", "blobs"}, "unlisted private evidence entries"
    )
    report_raw = read_regular(measurement, limits.json_bytes)
    document = parse_json(report_raw, "comparison")
    manifest = parse_json(read_regular(private / "manifest.json", limits.json_bytes), "manifest")
    manifest = required_fields(
        manifest, {"schema", "retention", "measurement", "records"}, "manifest"
    )
    require(manifest["schema"] == "fdu.tool-observations/1", "unsupported observation schema")
    require(
        manifest["retention"] == "private original process output and environment",
        "unsupported retention policy",
    )
    expected = schedule(document, limits)
    require(
        type(document["baseline_drift"]) is list
        and type(document["tree_mutated_during_run"]) is list,
        "invalid tree change evidence",
    )
    for tool in document["tools"].values():
        require(
            all(type(tool[k]) is str and tool[k] for k in ("contract", "work_class", "version")),
            "invalid tool declaration",
        )
    conditions = document["conditions"]
    require(
        conditions["campaign_stage"] in ("exploratory", "discovery", "held-out"),
        "unknown campaign stage",
    )
    same(conditions["os_cache"], "warm-steady", "OS cache declaration")
    same(
        conditions["os_cache_evidence"],
        compare_tools._warm_cache_evidence(conditions["warmups"]),
        "warm-up evidence",
    )
    for key, value in {
        "quiet_max_load_per_cpu": measure.QUIET_MAX_LOAD_PER_CPU,
        "controlled_max_excess_load_per_cpu": measure.CONTROLLED_MAX_EXCESS_LOAD_PER_CPU,
        "quiet_max_cpu_busy_pct": measure.QUIET_MAX_CPU_BUSY_PCT,
        "controlled_max_excess_cpu_busy_pct": measure.CONTROLLED_MAX_EXCESS_CPU_BUSY_PCT,
    }.items():
        same(conditions["host_acceptance"][key], value, "host acceptance declaration")
    if conditions["campaign_stage"] == "held-out":
        require(
            conditions["host_regime"] != "uncontrolled"
            and document["tools"][document["anchor"]]["contract"]
            in compare_tools.FDU_SUMMARY_CONTRACTS,
            "held-out declaration bypasses the runner guard",
        )
        require(
            all(
                type(document.get(k)) is dict and document[k].get("claim_grade") is True
                for k in ("provenance", "installation")
            ),
            "held-out declaration lacks its runner attestations",
        )
        require(
            not compare_tools._apple_silicon_apfs_scope_reasons(document["provenance"]),
            "held-out declared scope contradicts the runner guard",
        )
    same(
        required_fields(
            manifest["measurement"], {"sha256", "bytes", "observations"}, "measurement binding"
        ),
        {"sha256": digest(report_raw), "bytes": len(report_raw), "observations": len(expected)},
        "report binding",
    )
    require(
        type(manifest["records"]) is list and len(manifest["records"]) == len(expected),
        "record count disagrees",
    )
    require_directory_members(
        private / "records",
        {f"{i:06d}.json" for i in range(len(expected))},
        "record directory membership",
    )
    samples = {tuple(s[k] for k in IDENTITY[:-1]): s for s in document["samples"]}
    replayed = copy.deepcopy(document["samples"])
    for sample in replayed:
        sample["valid"], sample["reasons"] = True, []
    semantic_mismatches = compare_tools._invalidate_semantic_mismatches(
        replayed, anchor=document["anchor"]
    )
    code_mismatches = compare_tools._invalidate_unstable_code_totals(replayed)
    same(document["semantic_mismatches"], semantic_mismatches, "semantic mismatch accounting")
    summary_keys = {"code_totals", "code_total_mismatches"}
    provided_summary = summary_keys & document.keys()
    anchor_contract = compare_tools.CONTRACTS.get(document["tools"][document["anchor"]]["contract"])
    if provided_summary or (anchor_contract is not None and anchor_contract.code_table is not None):
        require(provided_summary == summary_keys, "incomplete code totals summary")
        same(document["code_total_mismatches"], code_mismatches, "code mismatch accounting")
        same(document["code_totals"], compare_tools._code_totals_by_tool(replayed), "code totals")
    else:
        require(not code_mismatches, "missing code mismatch accounting")
    global_reasons = {}
    for sample in replayed:
        if document["baseline_drift"]:
            sample["reasons"].append("the measured tree disagreed with its preregistered baseline")
        if document["tree_mutated_during_run"]:
            sample["reasons"].append("the measured tree changed during the run")
        global_reasons[tuple(sample[k] for k in IDENTITY[:-1])] = sample["reasons"]
    bindings: dict[Any, Any] = {}
    blob_names, unverified_metrics, unavailable = set(), set(), set()
    unavailable_by_phase = {"setup": set(), "timed": set()}
    output_bytes, setup, invalid_raw = 0, None, 0
    for index, (ref, identity) in enumerate(zip(manifest["records"], expected, strict=True)):
        sha, size = reference(ref, f"records/{index:06d}.json", limits.json_bytes)
        raw = read_regular(private / ref["path"], limits.json_bytes)
        require(len(raw) == size and digest(raw) == sha, "record bytes or digest disagree")
        record = parse_json(raw, "observation")
        record = required_fields(
            record, {"context", "result", "raw_observation", "stdout", "stderr"}, "observation"
        )
        context = required_fields(
            record["context"],
            {*IDENTITY, "contract", "work_class", "timeout_seconds", "host_pressure"},
            "context",
        )
        same(tuple(context[k] for k in IDENTITY), identity, "observation identity/order")
        tool = document["tools"][context["tool"]]
        same(context["contract"], tool["contract"], "tool contract")
        same(context["work_class"], tool["work_class"], "work class")
        record["result"] = required_fields(
            record["result"],
            {"argv", "exit_code", "resources", "peak_rss_floor_bytes", "timed_out", "wall_ns"},
            "process result",
        )
        record["raw_observation"] = required_fields(
            record["raw_observation"],
            {"environment", "cwd", "pid", "wait4"},
            "raw process observation",
        )
        command(record, tool, bindings)
        derived, missing = resources(record)
        unavailable.update(missing)
        unavailable_by_phase[context["phase"]].update(missing)
        streams = []
        for stream in ("stdout", "stderr"):
            output_bytes += integer(record[stream]["bytes"], "stream byte count")
            require(
                output_bytes <= limits.total_output_bytes, "total output exceeds the audit limit"
            )
            streams.append(read_blob(private, record[stream], limits))
            blob_names.add(Path(record[stream]["path"]).name)
        result = record["result"]
        if context["phase"] == "setup":
            require(
                context["host_pressure"] is None,
                "setup unexpectedly carries timed host observations",
            )
            setup = result
            continue
        sample = samples[identity[:-1]]
        require(
            type(sample["valid"]) is bool
            and type(sample["reasons"]) is list
            and all(type(r) is str and r for r in sample["reasons"]),
            "invalid sample disposition",
        )
        require(sample["valid"] == (not sample["reasons"]), "sample validity contradicts reasons")
        same(sample["peak_rss_floor_bytes"], result["peak_rss_floor_bytes"], "sample RSS floor")
        local = local_checks(record, streams[0], streams[1], sample, document)
        if setup is not None:
            same(
                sample.get("setup"),
                {"exit_code": setup["exit_code"], "wall_ns": setup["wall_ns"]},
                "setup result",
            )
            if setup["timed_out"]:
                local.append("untimed setup command timed out")
            if setup["exit_code"] != 0:
                local.append(f"untimed setup command exited with {setup['exit_code']}")
        else:
            require("setup" not in sample, "sample invents a setup result")
        setup = None
        global_for_sample = global_reasons[identity[:-1]]
        require(
            all(r in sample["reasons"] for r in [*local, *global_for_sample]),
            "sample omits a mechanically known failure",
        )
        has_local = any(r not in global_for_sample for r in sample["reasons"])
        metrics = sample["metrics"]
        require(
            type(metrics) is dict
            and set(derived) <= set(metrics) <= set(derived) | {"component_ns"},
            "unexpected sample metrics",
        )
        for key, value in metrics.items():
            if value is not None:
                integer(value, "sample metric")
            if key not in derived:
                unverified_metrics.add(key)
            if has_local:
                require(value is None, "locally invalid sample retained claim metrics")
            elif key in derived:
                same(value, derived[key], "sample " + key)
        if not sample["valid"]:
            invalid_raw += 1
    require_directory_members(private / "blobs", blob_names, "blob directory membership")
    root = bindings.get("root")
    require(type(root) is str and bool(root), "missing subject binding")
    canonical_root = posixpath.normpath(posixpath.join(bindings["cwd"], cast(str, root)))
    same(
        digest(canonical_root.encode("utf-8", errors="surrogateescape")),
        document["tree"]["root_id"],
        "canonical subject path identity (aliases need separate provenance)",
    )
    expected_oracle_errors = [
        {
            "pair": s["pair"],
            "tool": s["tool"],
            "ordinal": s["ordinal"],
            "warmup": s["warmup"],
            "reason": s["summary_oracle_error"],
        }
        for s in document["samples"]
        if s["summary_oracle_error"] is not None
    ]
    same(
        document["summary_oracle_mismatches"], expected_oracle_errors, "oracle mismatch accounting"
    )
    same(
        document["invalid_samples"],
        sum(not s["warmup"] and not s["valid"] for s in document["samples"]),
        "invalid sample count",
    )
    same(document["statistics"], compare_tools._statistics(document), "comparison statistics")
    same(document["overall"], compare_tools._overall(document), "overall statistics")
    rehashed = []
    for name, tool in document["tools"].items():
        require(
            type(tool["binary_sha256"]) is str
            and re.fullmatch(r"[0-9a-f]{64}", tool["binary_sha256"]) is not None,
            "invalid declared binary digest",
        )
        integer(tool["binary_size_bytes"], "declared binary size", 1)
        if binaries is not None:
            require(
                set(binaries) == set(document["tools"]),
                "explicit artifacts must cover exactly the measured tools",
            )
            payload = read_regular(binaries[name], limits.blob_bytes)
            same(digest(payload), tool["binary_sha256"], "explicit binary artifact digest")
            same(len(payload), tool["binary_size_bytes"], "explicit binary artifact size")
            rehashed.append(name)
    return {
        "schema": SCHEMA,
        "status": "structurally-consistent",
        "claim_grade": False,
        "measurement_sha256": digest(report_raw),
        "observations": len(expected),
        "timed_samples": len(document["samples"]),
        "invalid_raw_samples_preserved": invalid_raw,
        "unique_output_blobs": len(blob_names),
        "referenced_output_bytes": output_bytes,
        "explicit_binary_artifacts_rehashed": sorted(rehashed),
        "resource_metrics_inconclusive": sorted(unavailable),
        "resource_unavailability_by_phase": {
            key: sorted(value) for key, value in unavailable_by_phase.items()
        },
        "python_version": sys.version.split()[0],
        "output_metrics_requiring_semantic_replay": sorted(unverified_metrics),
        "statistics_recomputed": True,
        "required_gates": [
            "Independent same-work output/native-oracle equivalence and completeness, "
            "including custom output metrics",
            "Capture-time executable, worker, wheel, source, corpus/license "
            "and installation provenance",
            "Preregistration, artifact identity, cache/start-state "
            "and process-lineage/RSS-scope attestations",
            "Independent quiet-host/regime qualification and retention-instrumentation effects",
            "Explicit claim-grade verifier and ledger admission; this audit grants neither",
        ],
        "replay_sources": replay_source_hashes(),
    }


def replay_source_hashes() -> dict[str, str]:
    hashes = {}
    for filename in (__file__, compare_tools.__file__, measure.__file__):
        require(isinstance(filename, str), "replay source file is unavailable")
        source = Path(cast(str, filename))
        hashes[source.name] = digest(read_regular(source, DEFAULT_LIMITS.json_bytes))
    return hashes


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("measurement", type=Path)
    parser.add_argument("private", type=Path)
    parser.add_argument("--binary", action="append", default=[], metavar="TOOL=PATH")
    parser.add_argument("--max-json-bytes", type=int, default=Limits.json_bytes)
    parser.add_argument("--max-blob-bytes", type=int, default=Limits.blob_bytes)
    parser.add_argument("--max-total-output-bytes", type=int, default=Limits.total_output_bytes)
    parser.add_argument("--max-observations", type=int, default=Limits.observations)
    args = parser.parse_args()
    try:
        binaries = {}
        for item in args.binary:
            name, separator, path = item.partition("=")
            require(
                bool(separator and name and path) and name not in binaries,
                "invalid explicit binary mapping",
            )
            binaries[name] = Path(path)
        result = audit(
            args.measurement,
            args.private,
            binaries=binaries or None,
            limits=Limits(
                args.max_json_bytes,
                args.max_blob_bytes,
                args.max_total_output_bytes,
                args.max_observations,
            ),
        )
    except AuditError as error:
        print(f"observation replay refused: {error}", file=sys.stderr)
        return 1
    print(json.dumps(result, indent=2, sort_keys=True, allow_nan=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
