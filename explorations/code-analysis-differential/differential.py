"""Compare fdu's code analysis with tokei and scc, language by language, on real corpora.

Manual QA, not part of `make check`: the corpora are other repositories at pinned commits,
and the reference tools are installed by hand. The procedure, the margins, and how to read
the output are in docs/project/guides/code-analysis-differential-runbook.md.

Every subcommand runs against a corpus directory holding only a repository's tracked
files, made with `git archive`, so every tool walks the same population with its ignore
handling off.

    collect CORPUS OUT --fdu BIN --tool tokei=BIN [--tool scc=BIN ...]
        Run each tool once with JSON output, and keep the reports and a manifest in OUT.
    compare OUT --corpus CORPUS [--json RESULT] [--markdown TABLE]
        Join the reports file by file, check the margins, and attribute every difference.
    firstdiff OUT --corpus CORPUS --tool NAME [--language ID ...]
        For each file the two tools count differently, find a differing line and a
        reproducing window. Assign its class in OUT/firstdiff-NAME.tsv for compare.
    cache CORPUS --fdu BIN --cache-dir DIR [--json RESULT]
        Cached equals cold: the code view cold, cached twice, and under --analyze=all.
    python CORPUS OUT
        Run with an interpreter that has the `fdu` package installed: the Python API's
        per-language totals against the command line's in OUT.

compare and cache exit 1 when a check fails; compare prints UNATTRIBUTED for any file it
cannot place in a named class. `--self-test` checks the joins, the margins, and the rules
on built inputs, without any tool.

Stdlib only, like scripts/qa_peer_agreement.py. Every file is written whole through
scripts/atomic_write.py. OUT holds the tools' raw reports, which list every file of the
corpus; keep it outside the checkout.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    # The repository root, for the shared atomic writer and the correctness normalizer.
    sys.path.insert(0, str(ROOT))

from scripts.atomic_write import write_bytes_atomic, write_text_atomic  # noqa: E402
from tests.correctness.answer import answer, content_source_of  # noqa: E402

SCHEMA = "fdu-code-differential-v1"
# The three per-file metrics fdu's list view sorts by. `code_blank_lines` is the code
# analyzer's blank count; `blank_lines` would be the line analyzer's, which also counts
# whitespace-only lines inside comments.
FDU_METRICS = ("code_lines", "comment_lines", "code_blank_lines")
METRIC_NAMES = ("code", "comment", "blank")

# fdu's counted languages, and every name tokei 14/15 or scc 4.1 gives the same language.
# A tool that splits one of fdu's languages in two, as scc does with `TypeScript Typings`
# for `.d.ts` or tokei with `TSX`, still counts the same language; a file the tool names
# anything else is a classification difference, attributed below.
SAME_LANGUAGE: dict[str, frozenset[str]] = {
    "c": frozenset({"C", "C Header"}),
    "cpp": frozenset({"C++", "C++ Header"}),
    "csharp": frozenset({"C#"}),
    "go": frozenset({"Go"}),
    "java": frozenset({"Java"}),
    "javascript": frozenset({"JavaScript", "JSX"}),
    "kotlin": frozenset({"Kotlin"}),
    "lean": frozenset({"Lean"}),
    "php": frozenset({"PHP"}),
    "python": frozenset({"Python"}),
    "ruby": frozenset({"Ruby"}),
    "rust": frozenset({"Rust"}),
    "shell": frozenset({"Shell", "BASH", "Zsh", "Fish"}),
    "sql": frozenset({"SQL"}),
    "swift": frozenset({"Swift"}),
    "typescript": frozenset({"TypeScript", "TSX", "TypeScript Typings"}),
}
TOOL_TO_FDU = {name: language for language, names in SAME_LANGUAGE.items() for name in names}

# Margins, per language, against at least one reference tool. A language's figure passes
# when |fdu - tool| <= max(relative * tool, floor). The relative bounds are the survey's
# and the Lean evidence's observed agreement with headroom: on the Linux C family the
# three tools agree within 0.02% on code and comments and 0.06% on blanks, and on Mathlib
# within 0.2%. Comments and blanks get a wider bound because the tools differ by
# convention there (Python docstrings, blank lines in strings and doc comments). The floor
# keeps a language with a few hundred lines from failing on one construct.
MARGINS = {"code": 0.02, "comment": 0.05, "blank": 0.05}
MARGIN_FLOOR = 10


@dataclass(frozen=True)
class DivergenceClass:
    """A named reason two counters disagree, documented in the runbook."""

    name: str
    #: `population` for which files a language holds, `lines` for how a file is counted.
    kind: str
    #: Whose reading departs from the language's: a tool's name, `fdu`, or `convention`
    #: where the language does not decide and the tools chose differently.
    owner: str
    summary: str


CLASSES: dict[str, DivergenceClass] = {
    c.name: c
    for c in (
        # Population: which files a language holds.
        DivergenceClass(
            "shebang-script",
            "population",
            "tool",
            "a file with no recognized extension that fdu classifies by its `#!` line and "
            "the tool does not count",
        ),
        DivergenceClass(
            "modeline",
            "population",
            "tool",
            "fdu identifies a file by an editor modeline that the other tool does not read",
        ),
        DivergenceClass(
            "extension-unknown-to-tool",
            "population",
            "tool",
            "an extension fdu maps to the language and the tool does not recognize",
        ),
        DivergenceClass(
            "extension-unknown-to-fdu",
            "population",
            "fdu",
            "an extension the tool maps to the language and fdu does not recognize",
        ),
        DivergenceClass(
            "tool-other-language",
            "population",
            "convention",
            "an extension the tools assign to different languages",
        ),
        # Lines: how a file is counted. The survey's and the Lean evidence's classes keep
        # their names here.
        DivergenceClass(
            "docstring-as-comment",
            "lines",
            "convention",
            "scc counts a Python docstring as comment; fdu and tokei count it as code",
        ),
        DivergenceClass(
            "code-after-close",
            "lines",
            "tokei",
            "tokei counts the line on which a multi-line comment closes as comment, "
            "whatever code follows the close",
        ),
        DivergenceClass(
            "code-between-comments",
            "lines",
            "tokei",
            "tokei counts a line that starts with a closed block comment and ends with "
            "another as comment, although code sits between them",
        ),
        DivergenceClass(
            "marker-in-string",
            "lines",
            "tool",
            "a comment marker inside a string literal opens a comment in a tool that does "
            "not read the language's strings",
        ),
        DivergenceClass(
            "quote-in-regex",
            "lines",
            "tool",
            "a quote inside a JavaScript or TypeScript regular expression literal opens a "
            "string in a tool that does not read regular expressions",
        ),
        DivergenceClass(
            "quote-in-nested-template",
            "lines",
            "tool",
            "a quote in a nested JavaScript template keeps a peer's string open past its end",
        ),
        DivergenceClass(
            "comment-in-heredoc",
            "lines",
            "tool",
            "a peer counts a line of shell here-document body text starting with # as a comment",
        ),
        DivergenceClass(
            "blank-in-string",
            "lines",
            "convention",
            "a blank line inside a multi-line string: fdu counts every line of the string as "
            "code, the tool counts a blank",
        ),
        DivergenceClass(
            "doc-comment-markdown",
            "lines",
            "convention",
            "tokei reads Rust doc comments as embedded Markdown and counts an empty `///` "
            "or `//!` line as blank or omits a standalone marker; fdu counts it as comment",
        ),
        DivergenceClass(
            "form-feed",
            "lines",
            "scc",
            "scc counts a line holding only a form feed as code",
        ),
    )
}

Counts = tuple[int, int, int]


@dataclass(frozen=True)
class FileRecord:
    """One file as one tool reports it: its language name and its three counts."""

    language: str
    counts: Counts
    #: How fdu classified the file (`extension`, `shebang`, `filename`, ...); None for a
    #: reference tool.
    source: str | None = None


# ---------------------------------------------------------------------------------------
# Running the tools


def tool_kind(name: str) -> str:
    """`tokei` or `scc`, from a tool's name on the command line (`tokei15`, `scc`)."""
    for kind in ("tokei", "scc"):
        if name.startswith(kind):
            return kind
    raise SystemExit(f"tool {name!r}: name must start with tokei or scc")


def fdu_code_argv(fdu: str, root: str = ".") -> list[str]:
    return [
        fdu,
        "--analyze=code",
        "--view=code",
        "--no-gitignore",
        "--cache=off",
        "--format=json",
        "--quiet",
        root,
    ]


def fdu_files_argv(fdu: str, metric: str, root: str = ".") -> list[str]:
    return [
        fdu,
        "--analyze=code",
        "--view=list",
        f"--sort={metric}",
        "--limit=all",
        "--size=apparent",
        "--no-gitignore",
        "--cache=off",
        "--format=json",
        "--quiet",
        root,
    ]


def tool_argv(kind: str, binary: str, root: str = ".") -> list[str]:
    """Each tool's per-file JSON with every ignore source off.

    scc keeps two built-in exclusions that no flag here turns off: `.git`, `.hg`, and
    `.svn` directories, and lock files such as `Cargo.lock` and `package-lock.json`.
    Neither holds a language fdu counts. Its large-file limits are raised so it drops no
    file, as the Lean evidence ran it.
    """
    if kind == "tokei":
        return [binary, "--no-ignore", "--hidden", "--output", "json", root]
    return [
        binary,
        "--no-config",
        "--no-gitignore",
        "--no-ignore",
        "--no-scc-ignore",
        "--no-gitmodule",
        "--no-complexity",
        "--no-cocomo",
        "--no-size",
        "--by-file",
        "--format",
        "json",
        "--large-byte-count",
        "1000000000",
        "--large-line-count",
        "1000000000",
        root,
    ]


def run(argv: Sequence[str], cwd: Path | str | None = None) -> bytes:
    """A command's stdout; a nonzero exit is an error, with its stderr."""
    result = subprocess.run(list(argv), cwd=cwd, capture_output=True, check=False)
    if result.returncode != 0:
        raise SystemExit(
            f"{argv[0]} exited {result.returncode}: {result.stderr.decode(errors='replace')}"
        )
    return result.stdout


def version_of(binary: str) -> str:
    return run([binary, "--version"]).decode().strip().splitlines()[0]


def sha256_of(path: str) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def collect(corpus: Path, out: Path, fdu: str, tools: Mapping[str, str], label: str) -> None:
    out.mkdir(parents=True, exist_ok=True)
    files = [p for p in corpus.rglob("*") if p.is_file() and not p.is_symlink()]
    manifest = {
        "schema": SCHEMA,
        "corpus": {
            "label": label,
            "files": len(files),
            "bytes": sum(p.stat().st_size for p in files),
        },
        "tools": {
            "fdu": {"kind": "fdu", "version": version_of(fdu), "sha256": sha256_of(fdu)},
        },
        "binaries": {"fdu": str(Path(fdu).resolve())},
    }
    write_bytes_atomic(out / "fdu-code.json", run(fdu_code_argv(fdu), cwd=corpus))
    for metric in FDU_METRICS:
        write_bytes_atomic(
            out / f"fdu-files-{metric}.json", run(fdu_files_argv(fdu, metric), corpus)
        )
    for name, binary in tools.items():
        kind = tool_kind(name)
        write_bytes_atomic(out / f"{name}.json", run(tool_argv(kind, binary), cwd=corpus))
        manifest["tools"][name] = {
            "kind": kind,
            "version": version_of(binary),
            "sha256": sha256_of(binary),
        }
        manifest["binaries"][name] = str(Path(binary).resolve())
    write_text_atomic(out / "manifest.json", json.dumps(manifest, indent=2) + "\n")
    print(f"{label}: {len(files)} files; reports in {out}")


# ---------------------------------------------------------------------------------------
# Reading the reports


def load_fdu_files(out: Path) -> tuple[dict[str, FileRecord], dict[str, tuple[str, str]]]:
    """fdu's counted files, and every classified file's (file type, source).

    A file is counted when its code-lines sort value is present; a file of a type fdu
    recognizes but cannot count, such as CSS, has none.
    """
    metric_rows: list[dict[str, int]] = []
    classified: dict[str, tuple[str, str]] = {}
    for metric in FDU_METRICS:
        document = json.loads((out / f"fdu-files-{metric}.json").read_bytes())
        values: dict[str, int] = {}
        for report in document["reports"]:
            for row in report.get("files") or []:
                if row.get("kind") != "file":
                    continue
                classification = row.get("classification") or {}
                if classification.get("file_type"):
                    classified[row["path"]] = (
                        classification["file_type"],
                        classification.get("source") or "",
                    )
                if row.get("sort_value") is not None:
                    values[row["path"]] = row["sort_value"]
        metric_rows.append(values)
    code, comment, blank = metric_rows
    counted = {
        path: FileRecord(
            classified[path][0],
            (value, comment.get(path, 0), blank.get(path, 0)),
            classified[path][1],
        )
        for path, value in code.items()
    }
    return counted, classified


def _stats_with_blobs(stats: Mapping[str, object]) -> Counts:
    """A tokei file's counts with its embedded languages folded in.

    tokei moves lines it reads as another language (Markdown in Rust doc comments, script
    in HTML) out of the file's own counts and into `blobs`, and its text table's
    `(Total)` row adds them back. The sum is the whole file, as fdu counts it.
    """
    code = int(stats["code"])  # type: ignore[arg-type]
    comments = int(stats["comments"])  # type: ignore[arg-type]
    blanks = int(stats["blanks"])  # type: ignore[arg-type]
    for blob in (stats.get("blobs") or {}).values():  # type: ignore[union-attr]
        c, m, b = _stats_with_blobs(blob)
        code, comments, blanks = code + c, comments + m, blanks + b
    return (code, comments, blanks)


def load_tokei(document: Mapping[str, object]) -> dict[str, FileRecord]:
    files: dict[str, FileRecord] = {}
    for language, entry in document.items():
        if language == "Total":
            continue
        for report in entry["reports"]:  # type: ignore[index]
            path = str(report["name"]).removeprefix("./")
            files[path] = FileRecord(language, _stats_with_blobs(report["stats"]))
    return files


def load_scc(document: Sequence[Mapping[str, object]]) -> dict[str, FileRecord]:
    files: dict[str, FileRecord] = {}
    for language in document:
        for entry in language.get("Files") or []:  # type: ignore[union-attr]
            path = str(entry["Location"]).removeprefix("./")
            files[path] = FileRecord(
                str(language["Name"]), (entry["Code"], entry["Comment"], entry["Blank"])
            )
    return files


def load_tool(out: Path, name: str) -> dict[str, FileRecord]:
    document = json.loads((out / f"{name}.json").read_bytes())
    return load_tokei(document) if tool_kind(name) == "tokei" else load_scc(document)


def fdu_language_table(out: Path) -> dict[str, dict[str, int]]:
    """fdu's code view, as it prints it: each counted language's selected tally."""
    document = json.loads((out / "fdu-code.json").read_bytes())
    table: dict[str, dict[str, int]] = {}
    for row in document["reports"][0]["code"]["languages"]:
        selected = row["selected"]
        if selected["analyzed_files"]:
            table[row["language"]] = {
                "files": selected["analyzed_files"],
                "code": selected["code_lines"],
                "comment": selected["comment_lines"],
                "blank": selected["blank_lines"],
            }
    return table


# ---------------------------------------------------------------------------------------
# Population: which files each language holds


def population_class(
    path: str,
    fdu_type: str | None,
    fdu_source: str | None,
    tool_language: str | None,
) -> str | None:
    """The named reason a file sits in a language for one tool and not the other."""
    suffix = Path(path).suffix.lower().lstrip(".")
    if fdu_type and tool_language is None:
        if fdu_source == "shebang":
            return "shebang-script"
        if fdu_source == "modeline":
            return "modeline"
        if fdu_source == "extension":
            return "extension-unknown-to-tool"
        return None
    if tool_language and fdu_type is None:
        return "extension-unknown-to-fdu" if suffix else None
    if fdu_type and tool_language and TOOL_TO_FDU.get(tool_language) != fdu_type:
        return "tool-other-language"
    return None


@dataclass
class Population:
    matched: list[str]
    #: (path, class or None, fdu type, tool language), for files in the language on one
    #: side only.
    differing: list[tuple[str, str | None, str | None, str | None]]


def populations(
    fdu_files: Mapping[str, FileRecord],
    fdu_classified: Mapping[str, tuple[str, str]],
    tool_files: Mapping[str, FileRecord],
) -> dict[str, Population]:
    """For each language either side counts, the files both count in it and the rest."""
    result: dict[str, Population] = defaultdict(lambda: Population([], []))
    for path, record in fdu_files.items():
        tool = tool_files.get(path)
        tool_language = tool.language if tool else None
        if tool and TOOL_TO_FDU.get(tool.language) == record.language:
            result[record.language].matched.append(path)
        else:
            reason = population_class(path, record.language, record.source, tool_language)
            result[record.language].differing.append((path, reason, record.language, tool_language))
    for path, tool in tool_files.items():
        language = TOOL_TO_FDU.get(tool.language)
        if language is None:
            continue
        fdu = fdu_files.get(path)
        if fdu is not None and fdu.language == language:
            continue
        if fdu is not None:
            # Counted by fdu as another language: listed under that language already, and
            # here too, so each language's figures name every file it lacks.
            reason = population_class(path, fdu.language, fdu.source, tool.language)
            result[language].differing.append((path, reason, fdu.language, tool.language))
            continue
        fdu_type = (fdu_classified.get(path) or (None, None))[0]
        reason = population_class(path, None, None, tool.language)
        if fdu_type is not None:
            # fdu recognizes the file as a type it does not count in this language.
            reason = "tool-other-language" if fdu_type != language else reason
        result[language].differing.append((path, reason, fdu_type, tool.language))
    return dict(result)


# ---------------------------------------------------------------------------------------
# Margins


def within(fdu: int, tool: int, metric: str) -> bool:
    return abs(fdu - tool) <= max(MARGINS[metric] * tool, MARGIN_FLOOR)


def percent(fdu: int, tool: int) -> float | None:
    return None if tool == 0 else 100.0 * (fdu - tool) / tool


def sums(records: Iterable[FileRecord]) -> Counts:
    totals = [0, 0, 0]
    for record in records:
        for i in range(3):
            totals[i] += record.counts[i]
    return (totals[0], totals[1], totals[2])


@dataclass
class LanguageComparison:
    language: str
    tool: str
    fdu_files: int
    tool_files: int
    fdu: Counts
    reference: Counts
    matched_files: int
    matched_fdu: Counts
    matched_tool: Counts
    equal_files: int
    differing_files: list[str]
    lines_apart: Counts
    population: dict[str, int]
    unattributed_population: list[tuple[str, str | None, str | None]]

    def passes(self, metric: str) -> bool:
        i = METRIC_NAMES.index(metric)
        return within(self.fdu[i], self.reference[i], metric)


def compare_language(
    language: str,
    tool: str,
    population: Population,
    fdu_files: Mapping[str, FileRecord],
    tool_files: Mapping[str, FileRecord],
) -> LanguageComparison:
    fdu_side = [r for r in fdu_files.values() if r.language == language]
    tool_side = [r for r in tool_files.values() if TOOL_TO_FDU.get(r.language) == language]
    matched_fdu = sums(fdu_files[p] for p in population.matched)
    matched_tool = sums(tool_files[p] for p in population.matched)
    differing = sorted(p for p in population.matched if fdu_files[p] != tool_files[p])
    differing = [p for p in differing if fdu_files[p].counts != tool_files[p].counts]
    apart = [0, 0, 0]
    for path in differing:
        for i in range(3):
            apart[i] += abs(fdu_files[path].counts[i] - tool_files[path].counts[i])
    reasons = Counter(reason or "UNATTRIBUTED" for _, reason, _, _ in population.differing)
    return LanguageComparison(
        language=language,
        tool=tool,
        fdu_files=len(fdu_side),
        tool_files=len(tool_side),
        fdu=sums(fdu_side),
        reference=sums(tool_side),
        matched_files=len(population.matched),
        matched_fdu=matched_fdu,
        matched_tool=matched_tool,
        equal_files=len(population.matched) - len(differing),
        differing_files=differing,
        lines_apart=(apart[0], apart[1], apart[2]),
        population=dict(reasons),
        unattributed_population=[
            (path, fdu_type, tool_language)
            for path, reason, fdu_type, tool_language in population.differing
            if reason is None
        ],
    )


def read_firstdiff(out: Path, tool: str) -> dict[str, dict[str, str]]:
    """firstdiff's rows for one tool, by path, or nothing if it has not been run."""
    path = out / f"firstdiff-{tool}.tsv"
    if not path.exists():
        return {}
    lines = path.read_text(encoding="utf-8").splitlines()
    header = lines[0].split("\t")
    return {
        row["path"]: row
        for row in (dict(zip(header, line.split("\t"), strict=True)) for line in lines[1:])
    }


def compare(out: Path, corpus: Path, json_path: Path | None, markdown_path: Path | None) -> int:
    manifest = json.loads((out / "manifest.json").read_bytes())
    tools = [name for name in manifest["tools"] if name != "fdu"]
    fdu_files, fdu_classified = load_fdu_files(out)
    printed = fdu_language_table(out)
    failures: list[str] = []
    languages_out: list[dict[str, object]] = []
    comparisons: dict[str, dict[str, LanguageComparison]] = defaultdict(dict)
    attributions: dict[str, dict[str, dict[str, str]]] = {}
    for tool in tools:
        tool_files = load_tool(out, tool)
        attributions[tool] = read_firstdiff(out, tool)
        for language, population in sorted(
            populations(fdu_files, fdu_classified, tool_files).items()
        ):
            comparisons[language][tool] = compare_language(
                language, tool, population, fdu_files, tool_files
            )
    for language in sorted(comparisons):
        by_tool = comparisons[language]
        fdu_printed = printed.get(language)
        any_fdu = next(iter(by_tool.values()))
        if fdu_printed and (
            fdu_printed["files"],
            fdu_printed["code"],
            fdu_printed["comment"],
            fdu_printed["blank"],
        ) != (any_fdu.fdu_files, *any_fdu.fdu):
            failures.append(f"{language}: fdu's code view and its file rows disagree")
        verdicts: dict[str, list[str]] = {}
        for metric in METRIC_NAMES:
            verdicts[metric] = [t for t, c in by_tool.items() if c.passes(metric)]
        entry: dict[str, object] = {
            "language": language,
            "fdu": {
                "files": any_fdu.fdu_files,
                **dict(zip(METRIC_NAMES, any_fdu.fdu, strict=True)),
            },
            "within_margin_of": verdicts,
            "tools": {},
        }
        for tool, c in by_tool.items():
            classes = Counter(
                attributions[tool].get(path, {}).get("class", "not probed")
                for path in c.differing_files
            )
            examples = {
                cls: next(
                    f"{path}:{attributions[tool][path]['line']}"
                    for path in c.differing_files
                    if attributions[tool].get(path, {}).get("class") == cls
                )
                for cls in classes
                if cls != "not probed"
            }
            entry["tools"][tool] = {  # type: ignore[index]
                "files": c.tool_files,
                **dict(zip(METRIC_NAMES, c.reference, strict=True)),
                "delta_percent": {
                    m: percent(c.fdu[i], c.reference[i]) for i, m in enumerate(METRIC_NAMES)
                },
                "population": c.population,
                "matched_files": c.matched_files,
                "matched_fdu": dict(zip(METRIC_NAMES, c.matched_fdu, strict=True)),
                "matched_tool": dict(zip(METRIC_NAMES, c.matched_tool, strict=True)),
                "equal_files": c.equal_files,
                "differing_files": len(c.differing_files),
                "lines_apart": dict(zip(METRIC_NAMES, c.lines_apart, strict=True)),
                "first_divergence_classes": dict(classes),
                "examples": examples,
            }
            for path, fdu_type, tool_language in c.unattributed_population:
                failures.append(
                    f"UNATTRIBUTED population {language} vs {tool}: {path} "
                    f"(fdu {fdu_type}, {tool} {tool_language})"
                )
        for metric in METRIC_NAMES:
            if verdicts[metric]:
                continue
            # Out of margin against every tool: each differing file must be attributed.
            for tool, c in by_tool.items():
                unattributed = [
                    p
                    for p in c.differing_files
                    if attributions[tool].get(p, {}).get("class") in (None, "", "UNATTRIBUTED")
                ]
                if unattributed:
                    failures.append(
                        f"{language} {metric}: outside the margin of every tool, and "
                        f"{len(unattributed)} differing files vs {tool} are unattributed "
                        f"(first: {unattributed[0]})"
                    )
        languages_out.append(entry)
    result = {
        "schema": SCHEMA,
        "corpus": manifest["corpus"],
        "tools": manifest["tools"],
        "margins": {"relative": MARGINS, "floor_lines": MARGIN_FLOOR},
        "languages": languages_out,
        "failures": failures,
    }
    del corpus  # Reserved for population rules that read a file's first line.
    text = render(result)
    print(text)
    if json_path:
        write_text_atomic(json_path, json.dumps(result, indent=2) + "\n")
    if markdown_path:
        write_text_atomic(markdown_path, text + "\n")
    for failure in failures:
        print(failure, file=sys.stderr)
    return 1 if failures else 0


def _signed(value: float | None) -> str:
    if value is None:
        return "—"
    return f"{value:+.2f}%" if abs(value) >= 0.005 else "0.00%"


def render(result: Mapping[str, object]) -> str:
    """Markdown tables: each language's totals and deltas, then its differences."""
    lines = [
        f"### {result['corpus']['label']}",  # type: ignore[index]
        "",
        "| Language | Tool | Files | Code | Comment | Blank | Δ code | Δ comment | Δ blank |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    detail = [
        "",
        "| Language | Tool | Population differences | Files both count | Equal | "
        "Lines apart (code, comment, blank) | First divergence classes |",
        "| --- | --- | --- | ---: | ---: | --- | --- |",
    ]
    for entry in result["languages"]:  # type: ignore[attr-defined]
        fdu = entry["fdu"]
        lines.append(
            f"| {entry['language']} | fdu | {fdu['files']:,} | {fdu['code']:,} | "
            f"{fdu['comment']:,} | {fdu['blank']:,} | | | |"
        )
        for tool, t in entry["tools"].items():
            deltas = t["delta_percent"]
            marks = []
            for metric in METRIC_NAMES:
                passed = tool in entry["within_margin_of"][metric]
                marks.append(_signed(deltas[metric]) + ("" if passed else " ✗"))
            lines.append(
                f"| | {tool} | {t['files']:,} | {t['code']:,} | {t['comment']:,} | "
                f"{t['blank']:,} | {' | '.join(marks)} |"
            )
            population = ", ".join(f"{k} {v}" for k, v in sorted(t["population"].items()))
            classes = ", ".join(
                f"{k} {v}"
                for k, v in sorted(t["first_divergence_classes"].items(), key=lambda kv: -kv[1])
            )
            apart = t["lines_apart"]
            detail.append(
                f"| {entry['language']} | {tool} | {population or '—'} | "
                f"{t['matched_files']:,} | {t['equal_files']:,} | "
                f"{apart['code']:,}, {apart['comment']:,}, {apart['blank']:,} | "
                f"{classes or '—'} |"
            )
    return "\n".join(lines + detail)


# ---------------------------------------------------------------------------------------
# A differing line and a window that reproduces it


def fdu_probe(fdu: str, directory: Path) -> Counts:
    document = json.loads(run(fdu_code_argv(fdu, str(directory))))
    selected = document["reports"][0]["code"]["selected"]
    return (selected["code_lines"], selected["comment_lines"], selected["blank_lines"])


def tool_probe(kind: str, binary: str, directory: Path) -> Counts:
    document = json.loads(run(tool_argv(kind, binary, str(directory))))
    records = load_tokei(document) if kind == "tokei" else load_scc(document)
    return sums(records.values())


def line_class(after: Counts, before: Counts) -> str:
    """The class of the line that took `before` to `after`."""
    grew = [name for i, name in enumerate(METRIC_NAMES) if after[i] > before[i]]
    return "+".join(grew) or "none"


@dataclass(frozen=True)
class FirstDiff:
    line: int
    fdu_class: str
    tool_class: str
    window_start: int
    text: str
    window: str


def first_diff(
    lines: Sequence[bytes],
    counts: Callable[[Sequence[bytes]], tuple[Counts, Counts]],
) -> FirstDiff | None:
    """Find a disagreeing prefix and a short window that reproduces its line classes.

    Prefix bisection brackets agreement and disagreement. If differences cancel, the
    disagreeing line may come after an earlier one. Probe short windows in order of
    length because dropping earlier syntax can make reproduction come and go. For a
    longer window, bisect between a known reproducing start and a known failing start.
    """

    def classes(window: Sequence[bytes]) -> tuple[str, str]:
        (f1, t1), (f0, t0) = counts(window), counts(window[:-1])
        return line_class(f1, f0), line_class(t1, t0)

    full_fdu, full_tool = counts(lines)
    if full_fdu == full_tool:
        return None
    low, high = 0, len(lines)
    while high - low > 1:
        middle = (low + high) // 2
        f, t = counts(lines[:middle])
        if f == t:
            low = middle
        else:
            high = middle
    k = high
    fdu_class, tool_class = classes(lines[:k])
    target = (fdu_class, tool_class)
    # Cap the linear search because each attempted window launches both counters.
    nearby_start = max(1, k - 7)
    for start in range(k, nearby_start - 1, -1):
        if classes(lines[start - 1 : k]) == target:
            break
    else:
        good, bad = 1, nearby_start
        while bad - good > 1:
            middle = (good + bad) // 2
            if classes(lines[middle - 1 : k]) == target:
                good = middle
            else:
                bad = middle
        start = good
    text = lines[k - 1].decode("utf-8", "replace")
    window = b"\n".join(lines[start - 1 : k]).decode("utf-8", "replace")
    return FirstDiff(k, fdu_class, tool_class, start, text, window)


# Rules that name a divergence from the window: (class, languages or None for any, tools or
# None for any, predicate on the FirstDiff). The first rule that holds names it. A rule is
# a reading aid, not an oracle: each class was confirmed by reading examples and a minimal
# file, and a window no rule names is reported UNATTRIBUTED for a person to read.
Rule = tuple[str, frozenset[str] | None, frozenset[str] | None, Callable[[FirstDiff], bool]]

_TRIPLE_QUOTE = re.compile(r"""(?:^|[^\w])[rRbBuUfF]{0,2}(\"\"\"|''')""")
# A regular expression literal: a `/` where an operand may start, then its body (escapes,
# bracket classes, other characters), the closing `/`, and its flags.
_REGEX_LITERAL = re.compile(
    r"(?:^|[=(,:!&|?{};\[]|\breturn|\btypeof)\s*/(?![/*])"
    r"(?P<body>(?:\\.|\[(?:\\.|[^\]\\\n])*\]|[^/\n\\\[])+)/[dgimsuyv]*"
)


def _window_lines(diff: FirstDiff) -> list[str]:
    return diff.window.split("\n")


def _docstring(diff: FirstDiff) -> bool:
    return (
        diff.fdu_class == "code"
        and diff.tool_class in ("comment", "blank")
        and bool(_TRIPLE_QUOTE.search(_window_lines(diff)[0]))
    )


def _regex_quote(diff: FirstDiff) -> bool:
    """The window opens on a line with a regular expression literal that holds a quote."""
    return any(
        any(quote in match["body"] for quote in "'\"`")
        for match in _REGEX_LITERAL.finditer(_window_lines(diff)[0])
    )


_NESTED_TEMPLATE_QUOTE = re.compile(r"`[^`\n]*\$\{[^`\n]*`[^`\n]*['\"][^`\n]*`[^}\n]*\}[^`\n]*`")
_HEREDOC = re.compile(r"(?<!<)<<-?\s*(?P<quote>['\"]?)[A-Za-z_][A-Za-z_0-9]*(?P=quote)")


def _nested_template_quote(diff: FirstDiff) -> bool:
    return (
        diff.fdu_class == "blank"
        and diff.tool_class == "code"
        and not diff.text.strip()
        and bool(_NESTED_TEMPLATE_QUOTE.search(_window_lines(diff)[0]))
    )


def _comment_in_heredoc(diff: FirstDiff) -> bool:
    return (
        diff.fdu_class == "code"
        and diff.tool_class == "comment"
        and diff.text.lstrip().startswith("#")
        and bool(_HEREDOC.search(_window_lines(diff)[0]))
    )


def _code_after_close(diff: FirstDiff) -> bool:
    if diff.fdu_class != "code" or diff.tool_class != "comment":
        return False
    for close in ("*/", "-/"):
        _, sep, tail = diff.text.partition(close)
        if sep and tail.strip() and not tail.strip().startswith(("//", "/*", "--", "/-")):
            return True
    return False


def _blank_in_string(diff: FirstDiff) -> bool:
    return diff.fdu_class == "code" and diff.tool_class == "blank" and not diff.text.strip()


def _doc_comment_markdown(diff: FirstDiff) -> bool:
    stripped = diff.text.strip()
    return (
        diff.fdu_class == "comment"
        and diff.tool_class in ("blank", "none")
        and stripped in ("///", "//!", "/**", "*", "*/")
    )


def _form_feed(diff: FirstDiff) -> bool:
    return diff.text.strip(" \t\r") == "\f"


RULES: tuple[Rule, ...] = (
    ("form-feed", None, frozenset({"scc"}), _form_feed),
    ("docstring-as-comment", frozenset({"python"}), frozenset({"scc"}), _docstring),
    ("doc-comment-markdown", frozenset({"rust"}), frozenset({"tokei"}), _doc_comment_markdown),
    ("quote-in-regex", frozenset({"javascript", "typescript"}), None, _regex_quote),
    (
        "quote-in-nested-template",
        frozenset({"javascript", "typescript"}),
        None,
        _nested_template_quote,
    ),
    ("comment-in-heredoc", frozenset({"shell"}), None, _comment_in_heredoc),
    ("code-after-close", None, frozenset({"tokei"}), _code_after_close),
    ("blank-in-string", None, None, _blank_in_string),
)


def attribute(diff: FirstDiff, language: str, kind: str) -> str:
    for name, languages, kinds, predicate in RULES:
        applies = (languages is None or language in languages) and (kinds is None or kind in kinds)
        if applies and predicate(diff):
            return name
    return "UNATTRIBUTED"


def firstdiff(
    out: Path, corpus: Path, tool: str, languages: Sequence[str], max_files: int | None
) -> None:
    manifest = json.loads((out / "manifest.json").read_bytes())
    fdu = manifest["binaries"]["fdu"]
    binary = manifest["binaries"][tool]
    kind = tool_kind(tool)
    fdu_files, _ = load_fdu_files(out)
    tool_files = load_tool(out, tool)
    paths = sorted(
        path
        for path, record in fdu_files.items()
        if (not languages or record.language in languages)
        and path in tool_files
        and TOOL_TO_FDU.get(tool_files[path].language) == record.language
        and record.counts != tool_files[path].counts
    )
    if max_files is not None:
        paths = paths[:max_files]
    header = "path\tlanguage\tline\tfdu_class\ttool_class\twindow_start\tclass\ttext\twindow\n"
    rows: list[str] = []
    with tempfile.TemporaryDirectory(prefix="fdu-firstdiff-") as probe:
        directory = Path(probe)
        for number, path in enumerate(paths, 1):
            language = fdu_files[path].language
            probe_file = directory / Path(path).name
            lines = (corpus / path).read_bytes().split(b"\n")
            if lines and lines[-1] == b"":
                lines = lines[:-1]

            def counts(window: Sequence[bytes], target: Path = probe_file) -> tuple[Counts, Counts]:
                write_bytes_atomic(target, b"".join(line + b"\n" for line in window))
                return fdu_probe(fdu, directory), tool_probe(kind, binary, directory)

            diff = first_diff(lines, counts)
            probe_file.unlink(missing_ok=True)
            if diff is None:
                continue
            cls = attribute(diff, language, kind)
            rows.append(
                "\t".join(
                    (
                        path,
                        language,
                        str(diff.line),
                        diff.fdu_class,
                        diff.tool_class,
                        str(diff.window_start),
                        cls,
                        _cell(diff.text),
                        _cell(diff.window),
                    )
                )
                + "\n"
            )
            print(f"[{number}/{len(paths)}] {path}:{diff.line} {cls}", file=sys.stderr)
    write_text_atomic(out / f"firstdiff-{tool}.tsv", header + "".join(rows))
    summary = Counter(row.split("\t")[6] for row in rows)
    for name, count in summary.most_common():
        print(f"{name}\t{count}")


def _cell(text: str, limit: int = 400) -> str:
    """One TSV cell: tabs and newlines escaped, long windows cut."""
    escaped = text.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n")
    return escaped if len(escaped) <= limit else escaped[: limit - 1] + "…"


# ---------------------------------------------------------------------------------------
# Cached equals cold, and --analyze=all after --analyze=code


def cache_check(corpus: Path, fdu: str, cache_dir: Path, json_path: Path | None) -> int:
    """Run the code view cold, cached twice, and under --analyze=all, and compare."""
    cache_dir.mkdir(parents=True, exist_ok=True)
    if any(cache_dir.iterdir()):
        raise SystemExit(f"{cache_dir} is not empty; the check needs an empty cache")
    arms = {
        "gitignore read": ("controls", []),
        "gitignore off": ("no-controls", ["--no-gitignore"]),
    }
    failures: list[str] = []
    outcome: dict[str, list[dict[str, object]]] = {}
    for arm, (scope, extra) in arms.items():
        # Answer reuse across compatible scopes is valid. Each experiment needs its own
        # empty cache so the first cached run proves it populates one.
        scope_cache = cache_dir / scope
        base = [fdu, "--view=code", "--format=json", "--quiet", *extra]
        steps = (
            ("cold", [*base, "--analyze=code", "--cache=off"], "scanned"),
            ("cached, first", [*base, "--analyze=code", "--cache=on"], "scanned"),
            ("cached, second", [*base, "--analyze=code", "--cache=on"], "revalidated"),
            ("analyze=all after code", [*base, "--analyze=all", "--cache=on"], None),
            ("analyze=all again", [*base, "--analyze=all", "--cache=on"], "revalidated"),
        )
        cold_text: str | None = None
        rows: list[dict[str, object]] = []
        for label, argv, expected in steps:
            text = run([*argv, "--cache-dir", str(scope_cache), "."], cwd=corpus).decode()
            source = content_source_of(text)
            document = json.loads(text)
            code = document["reports"][0]["code"]
            if cold_text is None:
                cold_text = text
            cold = json.loads(cold_text)
            if label.startswith("analyze=all"):
                same = code == cold["reports"][0]["code"]
            else:
                same = answer(text) == answer(cold_text)
            ok = same and (expected is None or source == expected)
            rows.append(
                {
                    "step": label,
                    "content_source": source,
                    "expected_source": expected,
                    "answer_equals_cold": same,
                    "code_lines": code["selected"]["code_lines"],
                    "ok": ok,
                }
            )
            if not ok:
                failures.append(
                    f"{arm}: {label}: content {source} (expected {expected}), "
                    f"answer {'equals' if same else 'differs from'} cold"
                )
        outcome[arm] = rows
    for arm, rows in outcome.items():
        for row in rows:
            print(
                f"{arm:14}  {row['step']:24}  content {row['content_source']!s:12}  "
                f"code {row['code_lines']:>10,}  "
                f"{'equals cold' if row['answer_equals_cold'] else 'DIFFERS'}  "
                f"{'ok' if row['ok'] else 'FAIL'}"
            )
    if json_path:
        write_text_atomic(
            json_path, json.dumps({"schema": SCHEMA, "cache": outcome}, indent=2) + "\n"
        )
    for failure in failures:
        print(failure, file=sys.stderr)
    return 1 if failures else 0


# ---------------------------------------------------------------------------------------
# The Python surface


def python_check(corpus: Path, out: Path) -> int:
    """The Python API's per-language totals against the command line's in OUT."""
    import fdu  # type: ignore[import-not-found]

    report = fdu.report(
        corpus,
        fdu.Query(views=(fdu.View.CODE,)),
        cache=fdu.CachePolicy.OFF,
        scan=fdu.ScanOptions(read_controls=False),
    )
    section = next(s for s in report.sections if isinstance(s, fdu.CodeSection))
    from_python = {
        row.language: {
            "files": row.selected.analyzed_files,
            "code": row.selected.code_lines,
            "comment": row.selected.comment_lines,
            "blank": row.selected.blank_lines,
        }
        for row in section.code.languages
        if row.selected.analyzed_files
    }
    from_cli = fdu_language_table(out)
    failures = []
    for language in sorted(set(from_python) | set(from_cli)):
        python_row, cli_row = from_python.get(language), from_cli.get(language)
        status = "equal" if python_row == cli_row else "DIFFERS"
        print(f"{language:12} python {python_row}  cli {cli_row}  {status}")
        if python_row != cli_row:
            failures.append(language)
    print(f"fdu {fdu.__version__}: {len(from_cli)} languages, {len(failures)} differ")
    return 1 if failures else 0


# ---------------------------------------------------------------------------------------
# Self-test


def self_test() -> int:
    """Check the joins, populations, margins, bisection, and rules on built inputs."""
    tokei = load_tokei(
        {
            "Rust": {
                "reports": [
                    {
                        "name": "./a.rs",
                        "stats": {
                            "code": 1,
                            "comments": 1,
                            "blanks": 0,
                            "blobs": {
                                "Markdown": {"code": 0, "comments": 4, "blanks": 1, "blobs": {}}
                            },
                        },
                    }
                ]
            },
            "Total": {},
        }
    )
    assert tokei == {"a.rs": FileRecord("Rust", (1, 5, 1))}, tokei
    scc = load_scc(
        [
            {
                "Name": "TypeScript Typings",
                "Files": [{"Location": "t.d.ts", "Code": 3, "Comment": 1, "Blank": 0}],
            }
        ]
    )
    assert scc == {"t.d.ts": FileRecord("TypeScript Typings", (3, 1, 0))}, scc

    fdu_files = {
        "a.ts": FileRecord("typescript", (10, 2, 1), "extension"),
        "t.d.ts": FileRecord("typescript", (3, 1, 0), "extension"),
        "run": FileRecord("shell", (5, 0, 0), "shebang"),
        "x.h": FileRecord("c", (4, 0, 0), "extension"),
    }
    classified = {path: (r.language, r.source or "") for path, r in fdu_files.items()}
    classified["s.css"] = ("css", "extension")
    tool_files = {
        "a.ts": FileRecord("TypeScript", (11, 2, 0)),
        "t.d.ts": FileRecord("TypeScript Typings", (3, 1, 0)),
        "x.h": FileRecord("C++ Header", (4, 0, 0)),
        "s.css": FileRecord("CSS", (9, 0, 0)),
        "m.inl": FileRecord("C++ Header", (2, 0, 0)),
    }
    found = populations(fdu_files, classified, tool_files)
    assert sorted(found["typescript"].matched) == ["a.ts", "t.d.ts"], found["typescript"]
    assert found["shell"].differing == [("run", "shebang-script", "shell", None)]
    assert found["c"].differing == [("x.h", "tool-other-language", "c", "C++ Header")]
    assert ("m.inl", "extension-unknown-to-fdu", None, "C++ Header") in found["cpp"].differing
    assert population_class("script.inc", "rust", "modeline", None) == "modeline"
    assert "css" not in found, "a language fdu does not count is not compared"
    ts = compare_language("typescript", "tokei", found["typescript"], fdu_files, tool_files)
    assert ts.differing_files == ["a.ts"] and ts.equal_files == 1
    assert ts.lines_apart == (1, 0, 1)

    assert within(1020, 1000, "code") and not within(1021, 1000, "code")
    assert within(10, 0, "code") and not within(11, 0, "code"), "the floor applies"
    assert within(105, 100, "comment") and within(110, 100, "comment")

    # The peer reads backticks even in a regex. Fdu treats the empty line as blank.
    def toy(window: Sequence[bytes]) -> tuple[Counts, Counts]:
        fdu = [0, 0, 0]
        tool = [0, 0, 0]
        in_string = False
        for raw in window:
            fdu[2 if not raw.strip() else 0] += 1
            tool[0 if in_string or raw.strip() else 2] += 1
            if raw.count(b"`") % 2:
                in_string = not in_string
        return (fdu[0], fdu[1], fdu[2]), (tool[0], tool[1], tool[2])

    lines = [b"a", b"x = /re`/.test(s)", b"b", b"", b"c`", b""]
    diff = first_diff(lines, toy)
    assert diff is not None and diff.line == 4, diff
    assert (diff.fdu_class, diff.tool_class, diff.window_start) == ("blank", "code", 2), diff
    assert attribute(diff, "typescript", "tokei") == "quote-in-regex"
    assert first_diff([b"a", b"", b"b"], toy) is None

    # A window that starts inside the old template sees its closing backtick as an
    # opener. The nearby window that starts at the regex still reproduces on its own.
    lines = [
        b"a",
        b"const script = `",
        b"b",
        b"c",
        b"`;",
        b"x = /re`/.test(s)",
        b"d",
        b"",
    ]
    diff = first_diff(lines, toy)
    assert diff is not None and (diff.line, diff.window_start) == (8, 6), diff
    assert attribute(diff, "typescript", "scc") == "quote-in-regex"

    # The bounded nearby search also falls back to a longer reproducer.
    lines = [b"a", b"x = /re`/.test(s)", *([b"d"] * 10), b""]
    diff = first_diff(lines, toy)
    assert diff is not None and (diff.line, diff.window_start) == (13, 2), diff

    def rule(text: str, fdu_class: str, tool_class: str, window: str | None = None) -> FirstDiff:
        return FirstDiff(1, fdu_class, tool_class, 1, text, window or text)

    assert attribute(rule('    """Doc.', "code", "comment"), "python", "scc") == (
        "docstring-as-comment"
    )
    assert attribute(rule("    Body.", "code", "comment", '    """\n    Body.'), "python", "scc")
    assert attribute(rule("x -/] def y", "code", "comment"), "lean", "tokei") == (
        "code-after-close"
    )
    assert attribute(rule("//!", "comment", "none"), "rust", "tokei") == "doc-comment-markdown"
    assert attribute(rule("///", "comment", "blank"), "rust", "tokei") == "doc-comment-markdown"
    assert attribute(rule("", "code", "blank"), "typescript", "scc") == "blank-in-string"

    nested_quote = "return `x${f(`'quote'`)}y`;"
    assert attribute(rule("", "blank", "code", nested_quote), "javascript", "scc") == (
        "quote-in-nested-template"
    )
    assert attribute(
        rule("# Data.", "code", "comment", "cat <<'EOF'\n# Data."), "shell", "scc"
    ) == ("comment-in-heredoc")
    assert attribute(
        rule("# Comment", "code", "comment", "grep x <<<c\n# Comment"), "shell", "scc"
    ) == ("UNATTRIBUTED")
    assert attribute(rule("\f", "blank", "code"), "c", "scc") == "form-feed"
    assert attribute(rule("x = 1", "code", "comment"), "python", "tokei") == "UNATTRIBUTED"
    for opener in (
        """      if (/from\\s+['"]gray-matter['"]/.test(source)) {""",
        "const P = /from\\s+['\"]node:/g;",
        "text = text.replace(/`[^`]+`/g, '');",
    ):
        assert attribute(rule("", "blank", "code", opener), "typescript", "scc") == (
            "quote-in-regex"
        ), opener
    assert attribute(rule("", "blank", "code", "a = b / c; // it's"), "typescript", "scc") == (
        "UNATTRIBUTED"
    ), "division is not a regular expression"
    for name, _, _, _ in RULES:
        assert name in CLASSES, name
    print("self-test passed")
    return 0


# ---------------------------------------------------------------------------------------


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--self-test", action="store_true", help="check this script")
    commands = parser.add_subparsers(dest="command")

    p = commands.add_parser("collect")
    p.add_argument("corpus", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--fdu", required=True)
    p.add_argument("--tool", action="append", default=[], metavar="NAME=BIN")
    p.add_argument("--label", help="the corpus's name in the tables (default: its directory)")

    p = commands.add_parser("compare")
    p.add_argument("out", type=Path)
    p.add_argument("--corpus", type=Path, required=True)
    p.add_argument("--json", type=Path)
    p.add_argument("--markdown", type=Path)

    p = commands.add_parser("firstdiff")
    p.add_argument("out", type=Path)
    p.add_argument("--corpus", type=Path, required=True)
    p.add_argument("--tool", required=True)
    p.add_argument("--language", action="append", default=[])
    p.add_argument("--max-files", type=int)

    p = commands.add_parser("cache")
    p.add_argument("corpus", type=Path)
    p.add_argument("--fdu", required=True)
    p.add_argument("--cache-dir", type=Path, required=True)
    p.add_argument("--json", type=Path)

    p = commands.add_parser("python")
    p.add_argument("corpus", type=Path)
    p.add_argument("out", type=Path)

    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()
    if args.command == "collect":
        tools = dict(spec.split("=", 1) for spec in args.tool)
        label = args.label or args.corpus.resolve().name
        collect(args.corpus.resolve(), args.out.resolve(), args.fdu, tools, label)
        return 0
    if args.command == "compare":
        return compare(args.out, args.corpus, args.json, args.markdown)
    if args.command == "firstdiff":
        firstdiff(args.out, args.corpus, args.tool, args.language, args.max_files)
        return 0
    if args.command == "cache":
        return cache_check(args.corpus.resolve(), args.fdu, args.cache_dir.resolve(), args.json)
    if args.command == "python":
        return python_check(args.corpus.resolve(), args.out)
    parser.print_help()
    return 2


if __name__ == "__main__":
    os.environ.setdefault("LC_ALL", "C")
    sys.exit(main())
