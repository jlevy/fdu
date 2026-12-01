"""Tests for the stability-pass driver: arguments, prerequisites, redaction, the report,
and the steps' verdicts, against a host that answers instead of building or running fdu."""

from __future__ import annotations

import hashlib
import io
import json
import os
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from collections.abc import Callable, Mapping, Sequence
from contextlib import redirect_stderr, redirect_stdout
from dataclasses import replace
from pathlib import Path
from typing import Any
from unittest import mock

from scripts.release import semver_check
from scripts.release import stability_pass as sp

ROOT = Path(__file__).resolve().parents[2]
SHA = "e808f96042b9b92b722f03bd4fce8d8e2fca7efe"
TREE = "df899f7da7fd2fabd908b1ec6e893f392233e273"
VERSION = "fdu 0.3.0-dev+ge808f9604"
ALL_TOOLS = {"git", "make", "cargo", "du", "setpriv", *sp.PEERS}
CROSS_TARGETS = sp.cross_targets(ROOT)
# What `make cross-lint` prints for each target it lints.
CROSS_LINT = "\n".join(f"== clippy: {target}\n    Finished" for target in CROSS_TARGETS)
PERMISSION_BITS = "FDU_TEST_ALLOW_NO_PERMISSION_BITS"
# What a maintainer's shell holds for the pass, exported as the release guide says, and
# what make exports to the recipe that runs this suite (`make check`, `make release-test`).
# None of it may decide a test, so `Scratch` sets all of it aside.
MAINTAINER_EXPORTS = {
    "COMMIT": "0123456789abcdef0123456789abcdef01234567",
    "RELEASE": "/maintainer/release",
    "FDU": "/maintainer/fdu",
    "FDU_BIN": "/maintainer/fdu",
    "UV_PYTHON": "3.12",
    "FDU_TEST_ALLOW_NO_NATIVE_WATCH": "1",
    **{variable: f"/maintainer/{name}" for name, variable in sp.TREE_VARIABLES.items()},
    sp.PEER_TREES_VARIABLE: os.pathsep.join(["/maintainer/p1", "/maintainer/p2"]),
    "MAKEFLAGS": " -- ARGS=--target-dir\\ /maintainer/target",
    "MFLAGS": "-s",
    "GNUMAKEFLAGS": "--no-print-directory",
    "MAKELEVEL": "1",
    "MAKEOVERRIDES": "${-*-command-variables-*-}",
    "MAKEFILES": "/maintainer/extra.mk",
    "MAKE_TERMOUT": "/dev/ttys001",
    "MAKE_TERMERR": "/dev/ttys001",
    "ARGS": "--target-dir /maintainer/target --min-free-gb 5",
}

Script = Callable[[list[str], Mapping[str, str]], tuple[int, str]]


class FakeHost(sp.Host):
    """A host with every prerequisite, unless a test takes one away."""

    platform = "linux"

    def __init__(
        self,
        *,
        tools: set[str] | None = None,
        answers: dict[tuple[str, ...], tuple[int, str]] | None = None,
        euid: int = 1000,
        accounts: dict[str, tuple[int, int]] | None = None,
        free: int = 100 * sp.GB,
        script: Script | None = None,
        checkout: str | None = None,
        tooling: str = SHA,
        dirty: bool = False,
        tags: str = "",
    ) -> None:
        self.tools = ALL_TOOLS if tools is None else tools
        pinned = semver_check.pinned_tool_version(ROOT)
        self.answers = {
            ("uv", "--version"): (0, "uv 0.12.1 (x86_64-unknown-linux-gnu)"),
            ("cargo", "semver-checks", "--version"): (0, f"cargo-semver-checks {pinned}\n"),
            ("rustup", "target", "list", "--installed"): (0, "\n".join(CROSS_TARGETS) + "\n"),
            (sp.GNU_TIME, "--version"): (0, "time (GNU Time) UNKNOWN\n"),
            ("du", "--version"): (0, "du (GNU coreutils) 9.4\n"),
            **(answers or {}),
        }
        self._euid = euid
        self.accounts = {"nobody": (65534, 65534)} if accounts is None else accounts
        self.free = free
        self.script = script
        # The checkout the work directory is inside, the tooling checkout's HEAD, and
        # whether its tracked files are modified.
        self.checkout = checkout
        self.tooling = tooling
        self.dirty = dirty
        self.tags = tags
        self.executed: list[tuple[list[str], dict[str, str]]] = []

    def which(self, name: str) -> str | None:
        return f"/usr/bin/{name}" if name in self.tools else None

    def capture(
        self,
        argv: Sequence[str | Path],
        cwd: Path | None = None,
        env: Mapping[str, str] | None = None,
    ) -> tuple[int, str]:
        args = tuple(str(arg) for arg in argv)
        for prefix, answer in self.answers.items():
            if args[: len(prefix)] == prefix:
                return answer
        if args[0] == "git":
            command = args[3:]
            if command == ("rev-parse", "--show-toplevel"):
                return (
                    (0, self.checkout + "\n") if self.checkout else (128, "fatal: not a git repo")
                )
            if command == ("rev-parse", "HEAD") and args[2] == str(ROOT):
                return 0, self.tooling + "\n"
            if command[:2] == ("status", "--porcelain") and args[2] == str(ROOT):
                return 0, " M scripts/x.py\n" if self.dirty else ""
            if command[:2] == ("tag", "--points-at"):
                return 0, self.tags
            if command[:2] == ("worktree", "add"):
                Path(command[3]).mkdir(parents=True)
                return 0, ""
            if command[:2] == ("rev-parse", "--verify") or command == ("rev-parse", "HEAD"):
                return 0, SHA + "\n"
            if command[:1] == ("rev-parse",) and command[-1].endswith("^{tree}"):
                return 0, TREE + "\n"
            if command[:1] == ("show",):
                return 0, '[package]\nname = "fdu"\nversion = "0.3.0"\n'
            return 0, ""
        if args[0].endswith("/fdu") and args[1:] == ("--version",):
            return 0, VERSION + "\n"
        return 127, f"{args[0]}: not found"

    def euid(self) -> int:
        return self._euid

    def account(self, name: str) -> tuple[int, int] | None:
        return self.accounts.get(name)

    def free_bytes(self, path: Path) -> int:
        return self.free

    def execute(
        self,
        argv: Sequence[str | Path],
        *,
        cwd: Path,
        env: Mapping[str, str],
        log: Path,
        header: Sequence[str],
        timeout: float | None = None,
    ) -> int:
        args = [str(arg) for arg in argv]
        self.executed.append((args, dict(env)))
        status, output = self.script(args, env) if self.script else (0, "")
        log.parent.mkdir(parents=True, exist_ok=True)
        log.write_text(
            "\n".join(
                [*header, "== start: now", output, "== end: now", f"== exit status: {status}"]
            )
            + "\n",
            encoding="utf-8",
        )
        return status


def quietly(function: Callable[[], int]) -> int:
    with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
        return function()


class Scratch(unittest.TestCase):
    """A temporary directory with a tree for every role."""

    def setUp(self) -> None:
        self.scratch = tempfile.TemporaryDirectory()
        self.base = Path(self.scratch.name)
        for name in ("small", "medium", "large", "slow", "analyze", "peer-a", "peer-b"):
            (self.base / name).mkdir()

        # Whether the host declares its permission bits is a test's own choice, not the
        # environment's the tests happen to run in; so are the pass's identity, its trees,
        # and whatever make exported, which a maintainer's shell holds (fdu-ztwr).
        patch = mock.patch.dict(os.environ, {PERMISSION_BITS: "1"})
        patch.start()
        self.addCleanup(patch.stop)
        for name in [name for name in os.environ if name in MAINTAINER_EXPORTS]:
            del os.environ[name]
        for name in [name for name in os.environ if name.startswith("FDU_QA_")]:
            del os.environ[name]

    def tearDown(self) -> None:
        self.scratch.cleanup()

    def assert_builds_in(self, env: Mapping[str, str], target: Path) -> None:
        """A build's units go where its output does, whatever the caller's Cargo config says."""
        self.assertEqual(env["CARGO_TARGET_DIR"], str(target))
        self.assertEqual(env["CARGO_BUILD_BUILD_DIR"], str(target))

    def trees(self, **changes: Any) -> sp.Trees:
        trees = sp.Trees(
            small=self.base / "small",
            medium=self.base / "medium",
            large=self.base / "large",
            progress=self.base / "slow",
            progress_analyze=self.base / "analyze",
            peers=(self.base / "peer-a", self.base / "peer-b"),
        )
        return replace(trees, **changes)

    def config(self, steps: Sequence[str] = sp.STEPS, **changes: Any) -> sp.Config:
        trees = changes.pop("trees", None) or self.trees()
        work = changes.pop("work", self.base / "work")
        return sp.Config(commit=SHA, work=work, trees=trees, steps=tuple(steps), **changes)


class StepSelectionTests(unittest.TestCase):
    def test_no_selection_runs_every_step_in_order(self) -> None:
        self.assertEqual(sp.select_steps([]), sp.STEPS)
        self.assertEqual(sp.STEPS[:5], (*sp.GATES, "candidate"))

    def test_stages_aliases_and_steps_combine_in_pass_order(self) -> None:
        self.assertEqual(sp.select_steps(["gates"]), sp.GATES)
        self.assertEqual(
            sp.select_steps(["served,peers", "candidate"]),
            ("candidate", "peer-self-test", "peer-trees", "served"),
        )
        self.assertEqual(sp.select_steps(["breaks"]), ("break-no-snapshot", "break-partial-stored"))

    def test_report_alone_selects_no_step(self) -> None:
        self.assertEqual(sp.select_steps(["report"]), ())

    def test_an_unknown_name_is_a_usage_error_that_lists_the_names(self) -> None:
        with self.assertRaisesRegex(sp.UsageError, "--only bogus: .*gates, candidate, qa"):
            sp.select_steps(["gates,bogus"])


class ConfigureTests(Scratch):
    def configure(self, argv: Sequence[str], environ: Mapping[str, str]) -> sp.Config:
        return sp.configure(sp.parser().parse_args(list(argv)), environ)

    def test_the_release_identity_comes_from_the_checklist_variables(self) -> None:
        config = self.configure([], {"COMMIT": SHA, "RELEASE": str(self.base / "0.3.0")})
        self.assertEqual(config.commit, SHA)
        self.assertEqual(config.work, self.base / "0.3.0" / "stability")
        self.assertEqual(config.steps, sp.STEPS)

    def test_arguments_outrank_the_environment(self) -> None:
        config = self.configure(
            ["--commit", "abc", "--work-dir", str(self.base / "w"), "--small", str(self.base)],
            {"COMMIT": SHA, "RELEASE": "/elsewhere", "FDU_QA_SMALL": "/other"},
        )
        self.assertEqual((config.commit, config.work), ("abc", self.base / "w"))
        self.assertEqual(config.trees.small, self.base)

    def test_without_a_commit_or_a_work_directory_nothing_runs(self) -> None:
        with self.assertRaisesRegex(sp.UsageError, "set COMMIT"):
            self.configure([], {"RELEASE": "/r"})
        with self.assertRaisesRegex(sp.UsageError, "set RELEASE"):
            self.configure([], {"COMMIT": SHA})

    def test_trees_come_from_the_playbook_variables(self) -> None:
        environ = {
            "COMMIT": SHA,
            "RELEASE": "/r",
            "FDU_QA_SMALL": "/s",
            "FDU_QA_MEDIUM": "/m",
            "FDU_QA_MEDIUM_ANALYZE": "/m/docs",
            "FDU_QA_LARGE": "/l",
            "FDU_QA_PEER_TREES": os.pathsep.join(["/p1", "", "/p2"]),
        }
        trees = self.configure([], environ).trees
        self.assertEqual(trees.small, Path("/s"))
        self.assertEqual(trees.large, Path("/l"))
        self.assertEqual(trees.peers, (Path("/p1"), Path("/p2")))
        # The pty probe falls back on the medium tree and its analyze subtree.
        self.assertEqual((trees.progress, trees.progress_analyze), (Path("/m"), Path("/m/docs")))

    def test_the_probe_trees_can_be_named_on_their_own(self) -> None:
        environ = {
            "COMMIT": SHA,
            "RELEASE": "/r",
            "FDU_QA_MEDIUM": "/m",
            "FDU_QA_PROGRESS_TREE": "/home",
            "FDU_QA_PROGRESS_ANALYZE": "/src/drivers",
        }
        trees = self.configure([], environ).trees
        self.assertEqual(
            (trees.progress, trees.progress_analyze), (Path("/home"), Path("/src/drivers"))
        )
        without = self.configure([], {"COMMIT": SHA, "RELEASE": "/r", "FDU_QA_MEDIUM": "/m"}).trees
        self.assertEqual(without.progress_analyze, Path("/m"))

    def test_repeated_peer_trees_labels_and_a_wrapper(self) -> None:
        config = self.configure(
            [
                *("--peer-tree", "/a", "--peer-tree", "/b", "--label", "/a=tree a"),
                *("--wrap", "flock -s /lock", "--only", "qa"),
            ],
            {"COMMIT": SHA, "RELEASE": "/r", "FDU_QA_PEER_TREES": "/ignored"},
        )
        self.assertEqual(config.trees.peers, (Path("/a"), Path("/b")))
        self.assertEqual(config.labels, (("/a", "tree a"),))
        self.assertEqual(config.wrap, ("flock", "-s", "/lock"))
        self.assertEqual(config.steps, sp.STAGES["qa"])
        with self.assertRaisesRegex(sp.UsageError, "PATH=LABEL"):
            self.configure(["--label", "nolabel"], {"COMMIT": SHA, "RELEASE": "/r"})

    def test_a_command_has_six_hours_unless_told_otherwise(self) -> None:
        environ = {"COMMIT": SHA, "RELEASE": "/r"}
        self.assertEqual(self.configure([], environ).timeout, 6 * 3600)
        self.assertEqual(self.configure(["--timeout-minutes", "1.5"], environ).timeout, 90)
        self.assertIsNone(self.configure(["--timeout-minutes", "0"], environ).timeout)


class PrerequisiteTests(Scratch):
    def test_a_host_with_everything_needs_nothing(self) -> None:
        self.assertEqual(sp.prerequisites(self.config(), FakeHost()), ([], {}))

    def test_each_missing_prerequisite_is_one_clear_message(self) -> None:
        pinned = semver_check.pinned_tool_version(ROOT)
        cases = [
            ({(sp.GNU_TIME, "--version"): (127, "")}, "GNU time is not at /usr/bin/time"),
            ({(sp.GNU_TIME, "--version"): (0, "BSD time")}, "GNU time is not at /usr/bin/time"),
            ({("uv", "--version"): (127, "")}, "uv is not installed: install the reviewed"),
            ({("uv", "--version"): (0, "uv 0.11.9")}, "uv 0.11.9 is older than the reviewed"),
            (
                {("cargo", "semver-checks", "--version"): (0, "cargo-semver-checks 0.1.0")},
                f"is 0.1.0, not the reviewed {pinned} that make semver-check needs: "
                f"cargo install --locked cargo-semver-checks --version {pinned}",
            ),
            (
                {("cargo", "semver-checks", "--version"): (101, "no such command")},
                "cargo-semver-checks is not installed",
            ),
        ]
        for answers, message in cases:
            with self.subTest(message=message):
                problems, _ = sp.prerequisites(self.config(), FakeHost(answers=answers))
                self.assertEqual(len(problems), 1, problems)
                self.assertIn(message, problems[0])

    def test_cross_lint_needs_every_target_it_would_otherwise_skip(self) -> None:
        installed = "x86_64-apple-darwin\nx86_64-pc-windows-msvc\n"
        host = FakeHost(answers={("rustup", "target", "list", "--installed"): (0, installed)})
        problems, skips = sp.prerequisites(self.config(), host)
        self.assertEqual((len(problems), skips), (1, {}), problems)
        self.assertIn("3 of its 5 are missing: rustup target add i686-unknown-linux-gnu "
                      "x86_64-unknown-linux-musl aarch64-unknown-linux-gnu", problems[0])  # fmt: skip
        # Without rustup none is installed, and only cross-lint asks.
        bare = FakeHost(answers={("rustup", "target", "list", "--installed"): (127, "")})
        self.assertIn("5 of its 5 are missing", sp.prerequisites(self.config(), bare)[0][0])
        self.assertEqual(sp.prerequisites(self.config(["check"]), bare), ([], {}))

    def test_the_makefile_names_the_cross_targets_across_continued_lines(self) -> None:
        self.assertEqual(len(CROSS_TARGETS), 5)
        self.assertIn("aarch64-unknown-linux-gnu", CROSS_TARGETS)
        (self.base / "Makefile").write_text("CROSS_TARGETS := a \\\n\tb\nNEXT := c\n")
        self.assertEqual(sp.cross_targets(self.base), ("a", "b"))
        (self.base / "Makefile").write_text("all:\n")
        for read in (sp.cross_targets, sp.uv_floor):
            with self.assertRaises(sp.UsageError):
                read(self.base)

    def test_as_root_make_check_needs_the_host_declared(self) -> None:
        with mock.patch.dict(os.environ):
            del os.environ[PERMISSION_BITS]
            problems, _ = sp.prerequisites(self.config(["check"]), FakeHost(euid=0))
            self.assertEqual(len(problems), 1, problems)
            self.assertIn(f"declare the host unable with {PERMISSION_BITS}=1", problems[0])
            # Only make check runs the permission fixtures, and only root escapes them.
            self.assertEqual(sp.prerequisites(self.config(["check"]), FakeHost()), ([], {}))
            self.assertEqual(
                sp.prerequisites(self.config(["semver-check"]), FakeHost(euid=0)), ([], {})
            )

    def test_an_unset_harness_tree_is_announced_before_the_pass_runs(self) -> None:
        self.assertEqual(sp.notices(self.config()), [])
        said = sp.notices(self.config(trees=self.trees(medium=None, large=None)))
        self.assertEqual(len(said), 2)
        self.assertIn("FDU_QA_MEDIUM is not set, so the harness skips its `medium` phase", said[0])
        self.assertIn("exit 3", said[1])
        self.assertEqual(sp.notices(self.config(["served"], trees=self.trees(large=None))), [])

    def test_too_little_space_for_the_builds(self) -> None:
        problems, _ = sp.prerequisites(self.config(), FakeHost(free=3 * sp.GB))
        self.assertEqual(len(problems), 1)
        self.assertIn("3.0 GB free", problems[0])
        self.assertIn("--min-free-gb", problems[0])

    def test_only_the_selected_steps_prerequisites_are_checked(self) -> None:
        bare = FakeHost(
            tools={"git", "du", *sp.PEERS},
            answers={("uv", "--version"): (127, ""), (sp.GNU_TIME, "--version"): (127, "")},
            free=0,
        )
        self.assertEqual(sp.prerequisites(self.config(["served", "cross-warm"]), bare), ([], {}))
        # One gate needs only its own tools: the reviewed semver tool is semver-check's,
        # and the rustup targets are cross-lint's.
        lean = FakeHost(
            answers={
                ("cargo", "semver-checks", "--version"): (101, "no such command"),
                ("rustup", "target", "list", "--installed"): (0, ""),
            }
        )
        self.assertEqual(sp.prerequisites(self.config(["release-rehearse"]), lean), ([], {}))
        self.assertEqual(len(sp.prerequisites(self.config(["semver-check"]), lean)[0]), 1)
        without_make = FakeHost(tools=ALL_TOOLS - {"make"})
        self.assertIn(
            "make is not on PATH",
            sp.prerequisites(self.config(["release-rehearse"]), without_make)[0][0],
        )
        # Installing from given wheels builds nothing, so it needs no cargo or space.
        wheels = self.config(["candidate"], wheels=self.base / "small")
        problems, _ = sp.prerequisites(wheels, FakeHost(tools={"git"}, free=0))
        self.assertEqual(problems, [])

    def test_the_harness_needs_a_small_tree_and_every_tree_must_be_a_directory(self) -> None:
        (self.base / "file").write_text("x", encoding="utf-8")
        trees = self.trees(small=None, medium=self.base / "file", peers=(self.base / "gone",))
        problems, _ = sp.prerequisites(self.config(trees=trees), FakeHost())
        self.assertEqual(len(problems), 3, problems)
        self.assertIn("FDU_QA_SMALL (--small) is not set", problems[0])
        self.assertIn(
            f"FDU_QA_MEDIUM names {self.base / 'file'}, which is not a directory", problems[1]
        )
        self.assertIn("FDU_QA_PEER_TREES names", problems[2])

    def test_a_missing_peer_skips_peer_agreement_and_names_it(self) -> None:
        host = FakeHost(tools=ALL_TOOLS - {"dua", "diskus"})
        problems, skips = sp.prerequisites(self.config(), host)
        self.assertEqual(problems, [])
        self.assertEqual(set(skips), {"peer-self-test", "peer-trees"})
        self.assertIn("not installed: dua, diskus", skips["peer-self-test"])

    def test_without_gnu_du_peer_agreement_is_skipped(self) -> None:
        host = FakeHost(answers={("du", "--version"): (1, "usage: du")})
        _, skips = sp.prerequisites(self.config(), host)
        self.assertIn("GNU du, the reference, is not installed", skips["peer-trees"])
        # macOS's coreutils name counts, as it does for the peer script.
        host = FakeHost(
            tools=ALL_TOOLS | {"gdu"},
            answers={("du", "--version"): (1, ""), ("gdu", "--version"): (0, "(GNU coreutils)")},
        )
        self.assertEqual(sp.prerequisites(self.config(), host)[1], {})

    def test_unset_trees_skip_only_the_steps_that_need_them(self) -> None:
        trees = self.trees(peers=(), progress=None, progress_analyze=None)
        _, skips = sp.prerequisites(self.config(trees=trees), FakeHost())
        self.assertEqual(set(skips), {"peer-trees", "pty-probe"})
        self.assertIn("FDU_QA_PEER_TREES is not set", skips["peer-trees"])

    def test_as_root_without_setpriv_or_nobody_the_refusal_steps_are_skipped(self) -> None:
        for host, reason in (
            (FakeHost(euid=0, tools=ALL_TOOLS - {"setpriv"}), "without setpriv"),
            (FakeHost(euid=0, accounts={}), "no nobody account"),
        ):
            with self.subTest(reason=reason):
                problems, skips = sp.prerequisites(self.config(), host)
                self.assertEqual(problems, [])
                self.assertEqual(set(skips), set(sp.AS_NOBODY))
                self.assertIn(reason, skips["refusals"])

    def test_as_root_nobody_must_reach_the_work_directory(self) -> None:
        private = self.base / "private"
        private.mkdir(mode=0o700)
        config = self.config(work=private / "work")
        with mock.patch.dict(os.environ, {"TMPDIR": str(private)}):
            problems, skips = sp.prerequisites(config, FakeHost(euid=0))
        self.assertEqual(skips, {})
        self.assertTrue(
            any(f"the temporary directory, {private}" in problem for problem in problems)
        )
        # The checkout's own reachability depends on where the test runs; the work
        # directory's does not.
        self.assertTrue(all("is not reachable by nobody" in problem for problem in problems))
        self.assertTrue(any(f"the work directory, {private}" in problem for problem in problems))

    def test_an_unprivileged_run_needs_no_nobody(self) -> None:
        private = self.base / "private"
        private.mkdir(mode=0o700)
        host = FakeHost(tools=ALL_TOOLS - {"setpriv"}, accounts={})
        self.assertEqual(sp.prerequisites(self.config(work=private), host), ([], {}))


class VersionTests(unittest.TestCase):
    IDENTITY = sp.Identity(SHA, TREE, "0.3.0", tagged=False)

    def test_the_version_must_name_the_commit_and_be_clean(self) -> None:
        self.assertTrue(sp.version_names_commit(VERSION, self.IDENTITY, bare_ok=False))
        self.assertFalse(sp.version_names_commit(VERSION + ".dirty", self.IDENTITY, bare_ok=False))
        other = "fdu 0.3.0-dev+g123456789"
        self.assertFalse(sp.version_names_commit(other, self.IDENTITY, bare_ok=True))

    def test_a_bare_version_is_the_commit_only_with_other_proof_of_it(self) -> None:
        self.assertFalse(sp.version_names_commit("fdu 0.3.0", self.IDENTITY, bare_ok=False))
        self.assertTrue(sp.version_names_commit("fdu 0.3.0", self.IDENTITY, bare_ok=True))
        # The tag is the caller's proof to weigh: it says nothing of a wheel from elsewhere.
        tagged = replace(self.IDENTITY, tagged=True)
        self.assertFalse(sp.version_names_commit("fdu 0.3.0", tagged, bare_ok=False))
        self.assertFalse(sp.version_names_commit("fdu 0.2.9", tagged, bare_ok=True))


class RedactionTests(unittest.TestCase):
    def test_default_labels(self) -> None:
        home = "/home/alice"
        self.assertEqual(sp.default_label("/", home), "/")
        self.assertEqual(sp.default_label("/usr", home), "/usr")
        self.assertEqual(sp.default_label("/Applications/", home), "/Applications")
        self.assertEqual(sp.default_label("/home/alice/.rustup", home), "~/.rustup")
        self.assertEqual(sp.default_label("/home/alice", home), "~")
        # Another home directory's name is a user's name.
        self.assertEqual(sp.default_label("/home/bob", home), "<home>")
        self.assertEqual(sp.default_label("/root", home), "<home>")
        self.assertEqual(sp.default_label("/home/bob/subjects/linux-v6.12", home), "linux-v6.12")
        self.assertEqual(sp.default_label("/tmp/fdu/tree", home), "tree")

    def test_known_paths_become_their_labels_longest_first(self) -> None:
        state = {
            "paths": {
                "trees": {"small": "/data/w/worktree", "medium": "/srv/src/linux"},
                "work": "/data/w",
                "worktree": "/data/w/worktree",
                "root": "/data/checkout",
                "tmp": "/tmp",
                "labels": [["/srv/src/linux", "linux tree"]],
            },
            "trees_base": "/tmp/fdu-trees-abc",
        }
        pairs = sp.label_pairs(state, "/home/alice")
        text = (
            "/data/w/worktree/crates /data/w/logs/x.log `/srv/src/linux` /srv/src/linux2 "
            "/tmp/fdu-trees-abc/served /tmp/other /data/checkout/scripts"
        )
        self.assertEqual(
            sp.redact(text, pairs, "/home/alice"),
            "<fdu checkout>/crates <work>/logs/x.log `linux tree` /srv/src/linux2 "
            "<trees>/served <tmp>/other <fdu checkout>/scripts",
        )

    def test_a_known_path_is_replaced_only_where_it_starts_a_path(self) -> None:
        state = {
            "paths": {
                "trees": {"small": "/home/alice/tmp/fixture", "medium": "/tests"},
                "root": "/src",
                "tmp": "/tmp",
            },
            "trees_base": "/tmp/fdu-trees-abc",
        }
        pairs = sp.label_pairs(state, "/home/alice")
        text = (
            "~/tmp/fixture src/tmp/x /tmp/fdu-trees-abc/tmp/y crates/fdu-core/src/lib.rs "
            "[playbook](../../../tests/qa/x.md) FDU_BIN=/src/bin/fdu `/tests` /tmp/z"
        )
        self.assertEqual(
            sp.redact(text, pairs, "/home/alice"),
            "~/tmp/fixture src/tmp/x <trees>/tmp/y crates/fdu-core/src/lib.rs "
            "[playbook](../../../tests/qa/x.md) FDU_BIN=<fdu checkout>/bin/fdu `tests` <tmp>/z",
        )

    def test_anything_left_that_names_a_home_is_replaced(self) -> None:
        text = (
            "### `/tmp/x/fdu-peer-agreement-k3j2_x/probe root`\n"
            "⠴ /home/alice/src  Scanning\n/Users/bob/Library /root/.cache /rootless"
        )
        self.assertEqual(
            sp.redact(text, [], "/home/alice"),
            "### `<scratch>/probe root`\n⠴ ~/src  Scanning\n<home>/Library <home>/.cache /rootless",
        )


PEER_OUTPUT = """## Peer agreement (fdu 0.3.0-dev+ge808f9604, 2026-09-30)

### `{root}`

fdu read 44.0 KiB allocated.

| Tool | Metric | Total | Δ vs fdu | Expected Δ | Made of | Verdict | Errors | Time |
| --- | --- | ---: | ---: | ---: | --- | --- | --- | ---: |
| GNU du -l | allocated | 68.0 KiB | +24.0 KiB | +24.0 KiB | directories | agrees exactly | none | 0.0 s |
| dust | apparent | 1.0 GiB | +21.0 KiB | +21.0 KiB | directories | agrees exactly | none | 0.0 s |

Top-level directories whose allocated size does not agree with GNU du -l exactly: 0 of 4.

Every reading is explained."""

REFUSALS = """case                     cold   warm   only  warm source      only source  fresh   verdict
--------------------------------------------------------------------------------------------------------
default                     2      2      1  cold_scan        -            -       withheld
summary                     2      2      1  cold_scan        -            -       withheld

answer mismatches: 0
mechanism failures (cache did not serve): 0
stale reference instants: 0
cases the snapshot served: 0 of 2"""

SERVED = REFUSALS.replace("2      2      1  cold_scan        -            -       withheld",
                          "0      0      0  cold_scan        cache_only   stale   ok").replace(
    "served: 0 of 2", "served: 2 of 2")  # fmt: skip

NO_SNAPSHOT = REFUSALS.replace("withheld", "NO-SNAPSHOT(rc=1)").replace(
    "mechanism failures (cache did not serve): 0", "mechanism failures (cache did not serve): 2"
)

PARTIAL_STORED = REFUSALS.replace("withheld", "PARTIAL-STORED")

CROSS = """warmer   ask                   rc  analysis.analyze           verdict
----------------------------------------------------------------------------------
W_none   a_lines                0  ['lines']                  ok
W_lines  a_lines                0  ['lines']                  {verdict}
W_lines  a_lines_documents      0  ['lines']                  {second}

pairs held to serving: 2
cross-warm violations: {violations}"""


class SummaryTests(unittest.TestCase):
    def test_warm_cold_tables_are_counted(self) -> None:
        self.assertEqual(
            sp.warm_cold_summary(REFUSALS, refusals=True),
            "2 of 2 cases partial and withheld; 0 answer mismatches, 0 mechanism failures, "
            "0 stale reference instants",
        )
        self.assertTrue(
            sp.warm_cold_summary(SERVED, refusals=False).startswith(
                "2 of 2 served `cache_only` and labelled `stale`; 0 answer mismatches"
            )
        )

    def test_cross_warm_and_peer_outputs_are_counted(self) -> None:
        cross = CROSS.format(verdict="ok", second="ok", violations=0)
        self.assertEqual(
            sp.cross_warm_summary(cross), "3 of 3 pairs matched the cold answer; 0 violations"
        )
        self.assertEqual(
            sp.peer_summary(PEER_OUTPUT.format(root="/t"), 0),
            "2 of 2 readings on 1 trees agree exactly, 0 `UNEXPLAINED`; Every reading is "
            "explained; exit status 0",
        )

    def test_a_log_body_drops_only_the_pass_header_and_footer(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            log = Path(temporary) / "x.log"
            log.write_text(
                "== commit: x\n== start: y\nline one\n== inside\nlast\n== exit status: 0\n"
            )
            self.assertEqual(sp.body(log), "line one\n== inside\nlast")
            self.assertEqual(sp.body(Path(temporary) / "missing.log"), "")
            # Output that opens and closes with its own `==` lines keeps them.
            log.write_text(
                "== commit: x\n== start: y\n== clippy: a\nwarning\n== skipping b\n"
                "== end: z\n== exit status: 0\n"
            )
            self.assertEqual(sp.body(log), "== clippy: a\nwarning\n== skipping b")
            log.write_text("== start: y\n== end: z\n== could not start: no\n== exit status: 127\n")
            self.assertEqual(sp.body(log), "")

    def test_a_break_must_catch_every_case_it_holds_to_serving(self) -> None:
        self.assertEqual(
            sp.no_snapshot_caught(NO_SNAPSHOT),
            (True, "2 of 2 cases caught (2 `NO-SNAPSHOT`, 0 `NOT-WARM`)"),
        )
        mixed = NO_SNAPSHOT.replace("NO-SNAPSHOT(rc=1)", "NOT-WARM(scanned)", 1)
        self.assertEqual(
            sp.no_snapshot_caught(mixed),
            (True, "2 of 2 cases caught (1 `NO-SNAPSHOT`, 1 `NOT-WARM`)"),
        )
        # Seventeen of twenty-three once printed `ok` against a cache that never served.
        blind = NO_SNAPSHOT.replace("NO-SNAPSHOT(rc=1)", "ok", 1)
        self.assertEqual(sp.no_snapshot_caught(blind)[0], False)
        self.assertEqual(sp.no_snapshot_caught("no table")[0], False)
        both = CROSS.format(verdict="NOT-WARM(scanned)", second="NOT-WARM(scanned)", violations=2)
        self.assertEqual(sp.not_warm_caught(both), (True, "2 of 2 same-analyzer pairs `NOT-WARM`"))
        one = CROSS.format(verdict="NOT-WARM(scanned)", second="ok", violations=1)
        self.assertEqual(sp.not_warm_caught(one), (False, "1 of 2 same-analyzer pairs `NOT-WARM`"))
        uncounted = both.replace("pairs held to serving: 2\n", "")
        self.assertEqual(sp.not_warm_caught(uncounted)[0], False)


def correctness_script(broken_exit: int = 1, caught: int = 2) -> Script:
    """Canned output for each command the correctness steps run; a break's wrapper makes
    its script catch `caught` of the two cases it must."""

    def answer(args: list[str], env: Mapping[str, str]) -> tuple[int, str]:
        script = Path(next((arg for arg in args if arg.endswith(".py")), "")).name
        wrapper = Path(env.get("FDU_BIN", "")).name
        marks = ["NOT-WARM(scanned)"] * caught + ["ok"] * (2 - caught)
        if script == "build_tree.py":
            return 0, "running as uid 1000\n\nkinds present: 15, absent: 1\nabsent: chardev"
        if wrapper == "break_no_snapshot.py":
            if script == "cross_warm.py":
                return broken_exit, CROSS.format(verdict=marks[0], second=marks[1], violations=1)
            return broken_exit, NO_SNAPSHOT.replace("NO-SNAPSHOT(rc=1)", "ok", 2 - caught)
        if wrapper == "break_partial_stored.py":
            return broken_exit, PARTIAL_STORED.replace("PARTIAL-STORED", "withheld", 2 - caught)
        if script == "cross_warm.py":
            return 0, CROSS.format(verdict="ok", second="ok", violations=0)
        if script == "warm_cold.py":
            return 0, REFUSALS if "--refusals-only" in args else SERVED
        return 0, ""

    return answer


def harness_script(rows: Sequence[tuple[str, str]], stopped: str = "", status: int = 0) -> Script:
    """A harness that writes these (phase, verdict) rows as its results and exits."""

    def answer(args: list[str], env: Mapping[str, str]) -> tuple[int, str]:
        out = Path(env["FDU_QA_OUT"])
        out.mkdir(parents=True, exist_ok=True)
        results = {
            "stopped_reason": stopped,
            "rows": [
                {"phase": p, "name": f"{p}-{i}", "verdict": v} for i, (p, v) in enumerate(rows)
            ],
        }
        (out / "results.json").write_text(json.dumps(results), encoding="utf-8")
        return status, "verdicts"

    return answer


class RunTests(Scratch):
    """The steps' verdicts, the state, the exit status, and the report, end to end."""

    def install(self, work: Path, done: Sequence[str] = ("candidate",), **steps: str) -> None:
        """A work directory a previous run left: a verified candidate, the `done` steps
        passed, and any others with the status named."""
        work.mkdir(parents=True, exist_ok=True)
        (work / "bin").mkdir()
        run = {"logs": [], "tooling": SHA[:9], "user": "unprivileged"}
        recorded = {step: {"status": "passed", "detail": "installed", **run} for step in done}
        for step, status in steps.items():
            recorded[step.replace("_", "-")] = {"status": status, "detail": "earlier", **run}
        state = {
            "commit": SHA,
            "tree": TREE,
            "version": "0.3.0",
            "steps": recorded,
            "candidate": {"fdu": str(work / "bin" / "fdu"), "version": VERSION, "wheels": []},
        }
        (work / "state.json").write_text(json.dumps(state), encoding="utf-8")

    def all_but(self, *running: str) -> list[str]:
        """Every step but those a test is about to run, so its run completes the pass."""
        chosen = set(sp.select_steps(running)) if running else set()
        return [step for step in sp.STEPS if step not in chosen]

    def run_pass(
        self, host: FakeHost, *only: str, more: Sequence[str | Path] = ()
    ) -> tuple[int, Any]:
        work = self.base / "work"
        argv = ["--commit", SHA, "--work-dir", str(work), "--date", "2026-10-01", *map(str, more)]
        for item in only:
            argv += ["--only", item]
        stdout = io.StringIO()
        with redirect_stdout(stdout), redirect_stderr(io.StringIO()):
            status = sp.main(argv, host)
        self.said = stdout.getvalue()
        return status, json.loads((work / "state.json").read_text(encoding="utf-8"))

    def test_correctness_trees_use_the_configured_tmpdir(self) -> None:
        parent = self.base / "external-scratch"
        parent.mkdir()
        self.install(self.base / "work", self.all_but("served"))
        allocate = tempfile.mkdtemp

        def in_scratch(*, prefix: str, dir: str | Path | None = None) -> str:
            # Reject an internal-disk allocation even while reproducing the old bug.
            self.assertEqual(Path(dir) if dir is not None else None, parent)
            return allocate(prefix=prefix, dir=dir)

        with (
            mock.patch.dict(os.environ, {"TMPDIR": str(parent)}),
            mock.patch.object(sp.tempfile, "mkdtemp", side_effect=in_scratch),
        ):
            status, state = self.run_pass(FakeHost(script=correctness_script()), "served")
        self.assertEqual(status, 0, state["steps"]["served"])
        base = Path(state["trees_base"])
        self.assertEqual(base.parent, parent)
        self.assertFalse(base.exists())

    def test_an_unusable_configured_tmpdir_fails_without_falling_back(self) -> None:
        parent = self.base / "missing-scratch"
        self.install(self.base / "work", self.all_but("served"))
        host = FakeHost(script=correctness_script())
        with (
            mock.patch.dict(os.environ, {"TMPDIR": str(parent)}),
            mock.patch.object(sp.tempfile, "mkdtemp", side_effect=FileNotFoundError(str(parent))),
        ):
            status, state = self.run_pass(host, "served")
        self.assertEqual(status, sp.EXIT_FAILED)
        self.assertIn(f"temporary directory {parent}", state["steps"]["served"]["detail"])
        self.assertIn("TMPDIR", state["steps"]["served"]["detail"])
        self.assertNotIn("trees_base", state)
        self.assertEqual(host.executed, [])

    def test_the_correctness_stage_and_both_breaks_pass(self) -> None:
        self.install(self.base / "work", self.all_but("correctness"))
        host = FakeHost(script=correctness_script())
        status, state = self.run_pass(host, "correctness")
        self.assertEqual(status, 0, state["steps"])
        for step in sp.STAGES["correctness"]:
            self.assertEqual(state["steps"][step]["status"], "passed", step)
        self.assertEqual(
            state["steps"]["break-no-snapshot"]["detail"],
            "`warm_cold.py` exited 1, 2 of 2 cases caught (2 `NO-SNAPSHOT`, 0 `NOT-WARM`); "
            "`cross_warm.py` exited 1, 2 of 2 same-analyzer pairs `NOT-WARM`",
        )
        self.assertEqual(state["kinds"]["tree"], "15 kinds present, 1 absent (chardev)")
        # Each tree is built once, and removed once the pass is done with it.
        builds = [args for args, _ in host.executed if args[1].endswith("build_tree.py")]
        self.assertEqual(len(builds), 2)
        self.assertFalse(Path(state["trees_base"]).exists())

    def test_a_break_that_does_not_fail_its_script_fails_the_pass(self) -> None:
        self.install(self.base / "work")
        status, state = self.run_pass(FakeHost(script=correctness_script(broken_exit=0)), "breaks")
        self.assertEqual(status, sp.EXIT_FAILED)
        self.assertEqual(state["steps"]["break-no-snapshot"]["status"], "failed")
        self.assertEqual(state["steps"]["break-partial-stored"]["status"], "failed")

    def test_a_break_that_catches_only_some_cases_fails_the_pass(self) -> None:
        # Each script exits 1 when any one case fails, so the exit status says nothing
        # about the cases a blinded check would have called ok.
        self.install(self.base / "work", self.all_but("breaks"))
        status, state = self.run_pass(FakeHost(script=correctness_script(caught=1)), "breaks")
        self.assertEqual(status, sp.EXIT_FAILED)
        no_snapshot, partial = (state["steps"][step] for step in sp.ALIASES["breaks"])
        self.assertEqual(no_snapshot["status"], "failed")
        self.assertIn("`warm_cold.py` exited 1, 1 of 2 cases caught", no_snapshot["detail"])
        self.assertIn("1 of 2 same-analyzer pairs `NOT-WARM`", no_snapshot["detail"])
        self.assertEqual(partial["status"], "failed")
        self.assertIn("1 of 2 cases `PARTIAL-STORED`", partial["detail"])

    def test_the_refusal_steps_run_as_nobody_when_running_as_root(self) -> None:
        self.install(self.base / "work", self.all_but("refusals"))
        host = FakeHost(euid=0, answers={("setpriv",): (0, "")}, script=correctness_script())
        # Whether nobody can reach these paths is the prerequisite tests' question.
        with mock.patch.object(sp, "traversable", return_value=True):
            status, state = self.run_pass(host, "refusals")
        self.assertEqual(status, 0)
        (refusal,) = [args for args, _ in host.executed if "--refusals-only" in args]
        self.assertEqual(
            refusal[:4], ["setpriv", "--reuid=65534", "--regid=65534", "--clear-groups"]
        )
        self.assertEqual(state["steps"]["refusals"]["user"], "root")

    def test_a_skipped_step_leaves_the_pass_incomplete(self) -> None:
        self.install(self.base / "work", self.all_but("refusals,served"))
        host = FakeHost(euid=0, tools=ALL_TOOLS - {"setpriv"}, script=correctness_script())
        status, state = self.run_pass(host, "refusals,served")
        self.assertEqual(status, sp.EXIT_INCOMPLETE)
        self.assertEqual(state["steps"]["refusals"]["status"], "skipped")
        self.assertEqual(state["steps"]["served"]["status"], "passed")

    def test_a_rerun_exits_with_the_whole_records_status(self) -> None:
        # One stage rerun after a host failure must not read as the pass.
        cases = [
            ({"check": "failed", "peer_trees": "skipped"}, sp.EXIT_FAILED),
            ({"peer_trees": "skipped"}, sp.EXIT_INCOMPLETE),
            ({}, 0),
        ]
        for index, (earlier, expected) in enumerate(cases):
            for only in ("served", "report"):
                with self.subTest(earlier=earlier, only=only):
                    work = self.base / f"work-{index}-{only}"
                    self.install(work, self.all_but(), **earlier)
                    stdout = io.StringIO()
                    argv = ["--commit", SHA, "--work-dir", str(work), "--only", only]
                    with redirect_stdout(stdout), redirect_stderr(io.StringIO()):
                        status = sp.main(argv, FakeHost(script=correctness_script()))
                    self.assertEqual(status, expected)
                    said = stdout.getvalue()
                    if only == "served":
                        self.assertIn("this run: 1 passed", said)
                    if expected == sp.EXIT_FAILED:
                        self.assertIn("the pass: failed. Failed: check. Skipped: peer-trees.", said)
                    if expected == 0:
                        self.assertIn("the pass: every step has passed.", said)

    def test_an_interrupted_rerun_leaves_its_step_not_run(self) -> None:
        # The rerun has already overwritten the logs its old verdict was read from.
        work = self.base / "work"
        self.install(work, self.all_but())

        class Interrupted(FakeHost):
            def execute(self, argv: Any, **kwargs: Any) -> int:
                raise KeyboardInterrupt

        argv = ["--commit", SHA, "--work-dir", str(work), "--only", "served"]
        with self.assertRaises(KeyboardInterrupt):
            quietly(lambda: sp.main(argv, Interrupted()))
        state = json.loads((work / "state.json").read_text(encoding="utf-8"))
        self.assertNotIn("served", state["steps"])
        status, _ = self.run_pass(FakeHost(), "report")
        self.assertEqual(status, sp.EXIT_INCOMPLETE)

    def test_steps_that_have_not_run_leave_the_pass_incomplete(self) -> None:
        self.install(self.base / "work")
        stdout = io.StringIO()
        argv = ["--commit", SHA, "--work-dir", str(self.base / "work"), "--only", "served"]
        with redirect_stdout(stdout), redirect_stderr(io.StringIO()):
            status = sp.main(argv, FakeHost(script=correctness_script()))
        self.assertEqual(status, sp.EXIT_INCOMPLETE)
        self.assertIn(
            "nothing has failed, but it is incomplete. Not run: check,", stdout.getvalue()
        )

    def test_a_missing_prerequisite_runs_nothing(self) -> None:
        self.install(self.base / "work")
        host = FakeHost(answers={(sp.GNU_TIME, "--version"): (127, "")})
        status, state = self.run_pass(host, "harness")
        self.assertEqual(status, sp.EXIT_USAGE)
        self.assertNotIn("harness", state["steps"])
        self.assertEqual(host.executed, [])

    def test_a_makefile_without_its_pins_is_one_message_not_a_traceback(self) -> None:
        stderr = io.StringIO()
        argv = ["--commit", SHA, "--work-dir", str(self.base / "work"), "--only", "gates"]
        error = sp.UsageError("the Makefile pins no UV_MIN_VERSION")
        with (
            mock.patch.object(sp, "uv_floor", side_effect=error),
            redirect_stdout(io.StringIO()),
            redirect_stderr(stderr),
        ):
            status = sp.main(argv, FakeHost())
        self.assertEqual(status, sp.EXIT_USAGE)
        self.assertEqual(stderr.getvalue(), "error: the Makefile pins no UV_MIN_VERSION\n")

    def test_a_work_directory_inside_a_checkout_is_refused(self) -> None:
        stderr = io.StringIO()
        work = self.base / "work"
        with redirect_stdout(io.StringIO()), redirect_stderr(stderr):
            status = sp.main(
                ["--commit", SHA, "--work-dir", str(work)], FakeHost(checkout="/src/fdu")
            )
        self.assertEqual(status, sp.EXIT_USAGE)
        self.assertIn(f"{work} is inside the checkout /src/fdu", stderr.getvalue())
        self.assertFalse(work.exists())

    def test_a_qa_step_without_a_candidate_installs_one_first(self) -> None:
        def build(args: list[str], env: Mapping[str, str]) -> tuple[int, str]:
            if args[:3] == ["uv", "tool", "install"]:
                bin_dir = Path(env["UV_TOOL_BIN_DIR"])
                (bin_dir / "fdu").write_text("", encoding="utf-8")
            return 0, ""

        wheels = self.base / "wheels"
        wheels.mkdir()
        host = FakeHost(script=build)
        work = self.base / "work"
        argv = ["--commit", SHA, "--work-dir", str(work), "--wheels", str(wheels)]
        status = quietly(lambda: sp.main([*argv, "--only", "terminal"], host))
        state = json.loads((work / "state.json").read_text(encoding="utf-8"))
        # Both steps passed; the rest of the pass has not run.
        self.assertEqual(status, sp.EXIT_INCOMPLETE, state["steps"])
        self.assertEqual(
            {step: record["status"] for step, record in state["steps"].items()},
            {"candidate": "passed", "terminal": "passed"},
        )
        self.assertEqual(state["candidate"]["version"], VERSION)
        install = next(args for args, _ in host.executed if args[:2] == ["uv", "tool"])
        # A wheel or nothing: a source distribution among the files is never built.
        self.assertIn("--no-index", install)
        self.assertIn("--no-build", install)
        self.assertEqual(install[-1], "fdu")

    def test_a_candidate_that_names_another_commit_fails_and_nothing_runs_on_it(self) -> None:
        work = self.base / "work"
        wheels = self.base / "wheels"
        wheels.mkdir()
        other = {(str(work / "bin" / "fdu"), "--version"): (0, "fdu 0.3.0-dev+g123456789\n")}
        host = FakeHost(answers=other, script=correctness_script())
        status, state = self.run_pass(host, "candidate,terminal,served", more=["--wheels", wheels])
        self.assertEqual(status, sp.EXIT_FAILED)
        self.assertEqual(state["steps"]["candidate"]["status"], "failed")
        self.assertIn("does not name e808f9604", state["steps"]["candidate"]["detail"])
        for step in ("terminal", "served"):
            self.assertEqual(state["steps"][step]["status"], "skipped")
            self.assertEqual(state["steps"][step]["detail"], "the candidate step did not pass")
        self.assertEqual([args[:3] for args, _ in host.executed], [["uv", "tool", "install"]])

    def test_a_probe_whose_trees_cannot_support_it_fails_and_says_so(self) -> None:
        self.install(self.base / "work", self.all_but("pty-probe"))
        host = FakeHost(script=lambda args, env: (2, "error: --tree took 0.10 s"))
        status, state = self.run_pass(
            host, "pty-probe", more=["--small", self.base / "small", "--medium", self.base / "slow"]
        )
        self.assertEqual(status, sp.EXIT_FAILED)
        self.assertEqual(
            state["steps"]["pty-probe"]["detail"],
            "the trees cannot support the probe; its log says why",
        )

    def run_harness(
        self, script: Script, host: FakeHost | None = None, **trees: Path
    ) -> dict[str, Any]:
        self.install(self.base / "work", self.all_but("harness"))
        named = {"small": self.base / "small", "medium": self.base / "medium", **trees}
        more = [part for name, path in named.items() for part in (f"--{name}", path)]
        status, state = self.run_pass(host or FakeHost(script=script), "harness", more=more)
        return {"exit": status, **state["steps"]["harness"]}

    def test_a_harness_that_ran_every_phase_passes(self) -> None:
        rows = [("sanity", "ok"), ("views", "warn"), ("medium", "ok"), ("large", "ok")]
        step = self.run_harness(harness_script(rows), large=self.base / "large")
        self.assertEqual((step["exit"], step["status"]), (0, "passed"))
        self.assertEqual(step["detail"], "4 checks: 3 ok, 1 warn, 0 fail")

    def test_a_harness_that_exits_0_after_leaving_a_phase_out_is_skipped(self) -> None:
        # Without FDU_QA_LARGE the harness skips Phase 5 and still exits 0.
        step = self.run_harness(harness_script([("sanity", "ok"), ("medium", "ok")]))
        self.assertEqual((step["exit"], step["status"]), (sp.EXIT_INCOMPLETE, "skipped"))
        self.assertIn("note: FDU_QA_LARGE is not set, so the harness skips", self.said)
        self.assertEqual(
            step["detail"],
            "2 checks: 2 ok, 0 warn, 0 fail; its `large` phase did not run, which needs "
            "FDU_QA_LARGE",
        )

    def test_a_harness_that_stopped_at_its_memory_limit_is_skipped(self) -> None:
        # The check that hit the limit keeps its own `ok`, and the rest of the phase is
        # never written: on an exit of 0, only the reason says anything was left out.
        rows = [("sanity", "ok"), ("medium", "ok"), ("large", "ok")]
        script = harness_script(rows, stopped="large-2: RSS limit")
        step = self.run_harness(script, large=self.base / "large")
        self.assertEqual((step["exit"], step["status"]), (sp.EXIT_INCOMPLETE, "skipped"))
        self.assertEqual(
            step["detail"], "3 checks: 3 ok, 0 warn, 0 fail; it stopped early (large-2: RSS limit)"
        )
        # After a SIGKILL the later checks are `skip` rows, and are counted.
        harness_script([("large", "fail"), ("large", "skip")], "x: SIGKILL")(
            [], {"FDU_QA_OUT": str(self.base / "out")}
        )
        self.assertEqual(
            sp.harness_gaps(self.base / "out" / "results.json"),
            [
                "it stopped early (x: SIGKILL)",
                "1 checks did not run",
                "its `medium` phase did not run, which needs FDU_QA_MEDIUM",
            ],
        )

    def test_a_harness_that_fails_is_failed_whatever_it_left_out(self) -> None:
        step = self.run_harness(harness_script([("sanity", "fail")], status=1))
        self.assertEqual((step["exit"], step["status"]), (sp.EXIT_FAILED, "failed"))

    def run_gates(
        self,
        check_status: int = 0,
        cross_lint: str = CROSS_LINT,
        more: Sequence[str | Path] = (),
        only: str = "gates",
    ) -> tuple[int, dict[str, Any], FakeHost, Path]:
        def make(args: list[str], env: Mapping[str, str]) -> tuple[int, str]:
            if args[-1] == "semver-check":
                return 0, "fdu 0.3.0: starts a new compatibility series; nothing to check"
            if args[-1] == "cross-lint":
                return 0, cross_lint
            return (check_status if args[-1] == "check" else 0), "OK"

        work = self.base / "work"
        host = FakeHost(script=make)
        argv = ["--commit", SHA, "--work-dir", str(work), "--only", only, *map(str, more)]
        status = quietly(lambda: sp.main([*argv, "--wrap", "flock -s /lock"], host))
        state = json.loads((work / "state.json").read_text(encoding="utf-8"))
        return status, state, host, work

    def test_the_gates_never_see_the_make_that_started_the_pass(self) -> None:
        # `make release-stability ARGS="--target-dir ..."` exports ARGS and MAKEFLAGS to
        # the pass; passed on, they made the gates' own make read the pass's options as
        # theirs: "semver_check.py: error: unrecognized arguments" (fdu-44cd).
        made = {name: MAINTAINER_EXPORTS[name] for name in sp.MAKE_VARIABLES}
        with mock.patch.dict(os.environ, {**made, "KEPT": "yes"}):
            _, state, host, work = self.run_gates()
        self.assertEqual({state["steps"][gate]["status"] for gate in sp.GATES}, {"passed"})
        self.assertEqual(len(host.executed), len(sp.GATES))
        for args, env in host.executed:
            self.assertEqual(set(env) & set(sp.MAKE_VARIABLES), set(), args)
            self.assertEqual(env["KEPT"], "yes")
            self.assert_builds_in(env, work / "target")

    def test_the_harness_never_sees_the_make_that_started_the_pass(self) -> None:
        made = {name: MAINTAINER_EXPORTS[name] for name in sp.MAKE_VARIABLES}
        host = FakeHost(script=harness_script([("sanity", "ok"), ("large", "ok")]))
        with mock.patch.dict(os.environ, made):
            self.run_harness(host.script, large=self.base / "large", host=host)
        ((args, env),) = host.executed
        self.assertEqual(set(env) & set(sp.MAKE_VARIABLES), set(), args)
        self.assertEqual(env["FDU_QA_LARGE"], str(self.base / "large"))

    def test_the_gates_run_in_the_worktree_with_their_own_target(self) -> None:
        status, state, host, work = self.run_gates()
        # Every gate passed; the candidate, QA, and correctness have not run.
        self.assertEqual(status, sp.EXIT_INCOMPLETE, state["steps"])
        self.assertEqual({state["steps"][gate]["status"] for gate in sp.GATES}, {"passed"})
        self.assertEqual([args for args, _ in host.executed], [
            ["flock", "-s", "/lock", "make", gate] for gate in sp.GATES
        ])  # fmt: skip
        for _, env in host.executed:
            self.assert_builds_in(env, work / "target")
        self.assertEqual(
            state["steps"]["semver-check"]["detail"],
            "`make semver-check` exited 0: fdu 0.3.0: starts a new compatibility series; "
            "nothing to check",
        )
        self.assertEqual(
            state["steps"]["cross-lint"]["detail"],
            f"`make cross-lint` exited 0: linted {', '.join(CROSS_TARGETS)}",
        )
        # Nothing failed, so the worktree and target the pass made are gone; the records stay.
        self.assertFalse((work / "worktree").exists())
        self.assertFalse((work / "target").exists())
        self.assertEqual(state["created"], {})
        self.assertEqual(len(list(work.glob("report-*-release-0.3.0-stability-pass.md"))), 1)
        self.assertTrue((work / "summary-tables.md").exists())
        log = (work / "logs" / "gate-check.log").read_text(encoding="utf-8")
        self.assertIn(f"== commit: {SHA} tree: {TREE}", log)
        self.assertIn("== gate: make check", log)

    def test_a_failed_gate_keeps_the_worktree_and_the_other_gates_still_run(self) -> None:
        status, state, host, work = self.run_gates(check_status=2)
        self.assertEqual(status, sp.EXIT_FAILED)
        self.assertEqual(state["steps"]["check"]["status"], "failed")
        self.assertEqual(state["steps"]["check"]["exits"], [2])
        self.assertEqual(len(host.executed), len(sp.GATES))
        self.assertTrue((work / "worktree").exists())
        self.assertTrue((work / "target").exists())
        self.assertEqual(state["created"], {"worktree": True, "target": True})
        # A later run that passes does not remove what the failed gate was built in.
        status, state, _, _ = self.run_gates(only="semver-check")
        self.assertEqual(status, sp.EXIT_FAILED)
        self.assertEqual(state["steps"]["semver-check"]["status"], "passed")
        self.assertTrue((work / "worktree").exists())
        self.assertTrue((work / "target").exists())
        # Once the gate passes, nothing in the record has failed, and they go.
        status, state, _, _ = self.run_gates(only="check")
        self.assertEqual(status, sp.EXIT_INCOMPLETE)
        self.assertFalse((work / "worktree").exists())
        self.assertFalse((work / "target").exists())

    def test_a_cross_lint_that_skipped_a_target_has_not_passed(self) -> None:
        linted, missing = CROSS_TARGETS[:2], CROSS_TARGETS[2:]
        output = "\n".join(
            [f"== clippy: {target}" for target in linted]
            + [f"== skipping {target} (rustup target add {target})" for target in missing]
        )
        status, state, _, _ = self.run_gates(cross_lint=output)
        self.assertEqual(status, sp.EXIT_INCOMPLETE)
        step = state["steps"]["cross-lint"]
        self.assertEqual(step["status"], "skipped")
        self.assertEqual(
            step["detail"],
            f"`make cross-lint` exited 0: linted {', '.join(linted)}; skipped "
            f"{', '.join(missing)}, not installed (rustup target add {' '.join(missing)})",
        )
        # A cross-lint that names no target it linted has shown nothing either.
        _, state, _, _ = self.run_gates(cross_lint="OK")
        self.assertEqual(state["steps"]["cross-lint"]["status"], "skipped")
        self.assertIn("linted no target", state["steps"]["cross-lint"]["detail"])

    def test_cleanup_removes_only_what_the_pass_made(self) -> None:
        work = self.base / "work"
        # A reused work directory's worktree and target, and the caller's own target.
        for directory in (work / "worktree", work / "target", self.base / "shared"):
            directory.mkdir(parents=True)
            (directory / "kept").write_text("x", encoding="utf-8")
        status, state, host, _ = self.run_gates()
        self.assertEqual(status, sp.EXIT_INCOMPLETE, state["steps"])
        self.assertTrue((work / "worktree" / "kept").exists())
        self.assertTrue((work / "target" / "kept").exists())
        status, state, host, _ = self.run_gates(more=["--target-dir", self.base / "shared"])
        self.assertEqual({state["steps"][gate]["status"] for gate in sp.GATES}, {"passed"})
        for _, env in host.executed:
            self.assert_builds_in(env, self.base / "shared")
        self.assertTrue((self.base / "shared" / "kept").exists())
        self.assertTrue((work / "target" / "kept").exists())

    def test_what_cleanup_could_not_remove_stays_the_passes_to_remove(self) -> None:
        with mock.patch.object(sp.shutil, "rmtree"):
            status, state, _, work = self.run_gates()
        self.assertEqual(status, sp.EXIT_INCOMPLETE)
        self.assertEqual(state["created"], {"worktree": True, "target": True})
        # The next run that passes removes them.
        _, state, _, _ = self.run_gates(only="semver-check")
        self.assertEqual(state["created"], {})
        self.assertFalse((work / "worktree").exists())

    def test_writing_the_report_again_removes_nothing(self) -> None:
        _, state, _, work = self.run_gates(more=["--keep"])
        self.assertEqual(state["created"], {"worktree": True, "target": True})
        status, state = self.run_pass(FakeHost(), "report")
        self.assertEqual(status, sp.EXIT_INCOMPLETE)
        self.assertTrue((work / "worktree").exists())
        self.assertTrue((work / "target").exists())

    def test_the_wheel_build_runs_the_target_guard_first(self) -> None:
        def build(args: list[str], env: Mapping[str, str]) -> tuple[int, str]:
            if "maturin" in args:
                wheel = (
                    Path(args[args.index("--out") + 1]) / "fdu-0.3.0-cp312-abi3-linux_x86_64.whl"
                )
                wheel.write_text("wheel", encoding="utf-8")
            return 0, ""

        host = FakeHost(script=build)
        _, state = self.run_pass(host, "candidate")
        work = self.base / "work"
        self.assertEqual(state["steps"]["candidate"]["status"], "passed", state["steps"])
        commands = [args for args, _ in host.executed]
        self.assertEqual(commands[0], ["make", "target-owner"])
        self.assertEqual(
            commands[1][:6], ["uv", "run", "--frozen", "--only-group", "dev", "maturin"]
        )
        for _, env in host.executed[:2]:
            self.assert_builds_in(env, work / "target")
        self.assertEqual(
            state["steps"]["candidate"]["detail"],
            f"`fdu --version` printed `{VERSION}`, from `fdu-0.3.0-cp312-abi3-linux_x86_64.whl`",
        )
        self.assertEqual(state["candidate"]["wheel"], "fdu-0.3.0-cp312-abi3-linux_x86_64.whl")

    def test_steps_record_the_tooling_and_the_user_of_their_own_run(self) -> None:
        self.install(self.base / "work")
        self.run_pass(FakeHost(script=correctness_script()), "served")
        later = FakeHost(script=correctness_script(), tooling="f" * 40, dirty=True)
        _, state = self.run_pass(later, "cross-warm")
        self.assertEqual(state["steps"]["served"]["tooling"], "e808f9604")
        self.assertEqual(state["steps"]["cross-warm"]["tooling"], "fffffffff+dirty")
        self.assertEqual(state["steps"]["served"]["user"], "unprivileged")
        work = self.base / "work"
        report = next(work.glob("report-*.md")).read_text(encoding="utf-8")
        self.assertIn(
            "- **Tooling.** The runs used more than one revision of the scripts: `e808f9604` "
            "for candidate, served; `fffffffff` with uncommitted changes for cross-warm.",
            report,
        )
        # Writing the report again is not a run, and describes none.
        regime = state["regime"]
        _, state = self.run_pass(FakeHost(tooling="0" * 40, euid=0), "report")
        self.assertEqual(state["regime"], regime)

    def test_a_work_directory_belongs_to_one_commit(self) -> None:
        work = self.base / "work"
        work.mkdir()
        (work / "state.json").write_text(json.dumps({"commit": "0" * 40}), encoding="utf-8")
        stderr = io.StringIO()
        with redirect_stdout(io.StringIO()), redirect_stderr(stderr):
            status = sp.main(["--commit", SHA, "--work-dir", str(work)], FakeHost())
        self.assertEqual(status, sp.EXIT_USAGE)
        self.assertIn("holds the pass for commit 000000000", stderr.getvalue())


class GivenWheelTests(Scratch):
    """With `--wheels`, the rehearsal's record is what ties a release-stamped wheel to the commit."""

    WHEEL = "fdu-0.3.0-cp312-abi3-manylinux_2_34_x86_64.whl"

    def release(self, commit: str = SHA, listed: bool = True) -> Path:
        """A release directory as the checklist leaves it, and its rehearsal's files."""
        files = self.base / "release" / "rehearsal" / "files"
        files.mkdir(parents=True)
        (files / self.WHEEL).write_bytes(b"the wheel")
        (files / "fdu-0.3.0.tar.gz").write_bytes(b"the source distribution")
        digest = hashlib.sha256(b"the wheel" if listed else b"another").hexdigest()
        evidence = files.parent / "evidence"
        evidence.mkdir()
        (evidence / "SHA256SUMS").write_text(f"{digest}  {self.WHEEL}\n", encoding="utf-8")
        state = {"version": "0.3.0", "commit": commit}
        (self.base / "release" / "state.json").write_text(json.dumps(state), encoding="utf-8")
        return files

    def install(self, wheels: Path, version: str = "fdu 0.3.0", tags: str = "") -> dict[str, Any]:
        work = Path(tempfile.mkdtemp(dir=self.base))
        answers = {(str(work / "bin" / "fdu"), "--version"): (0, version + "\n")}
        host = FakeHost(answers=answers, tags=tags)
        argv = ["--commit", SHA, "--work-dir", str(work), "--wheels", str(wheels)]
        quietly(lambda: sp.main([*argv, "--only", "candidate"], host))
        state = json.loads((work / "state.json").read_text(encoding="utf-8"))
        return {**state["steps"]["candidate"], "candidate": state["candidate"]}

    def test_the_rehearsals_wheel_of_the_commit_passes_and_is_named(self) -> None:
        step = self.install(self.release())
        self.assertEqual(step["status"], "passed", step["detail"])
        self.assertEqual(
            step["detail"], f"`fdu --version` printed `fdu 0.3.0`, from `{self.WHEEL}`"
        )
        self.assertEqual(step["candidate"]["wheel"], self.WHEEL)
        self.assertIn("SHA256SUMS lists", step["candidate"]["proof"])

    def test_a_rehearsal_of_another_commit_is_not_the_candidate(self) -> None:
        step = self.install(self.release(commit="1" * 40))
        self.assertEqual(step["status"], "failed")
        self.assertIn("which does not name e808f9604, and the release directory", step["detail"])
        self.assertIn("records commit 111111111", step["detail"])

    def test_a_wheel_the_checksums_do_not_list_is_not_the_candidate(self) -> None:
        step = self.install(self.release(listed=False))
        self.assertEqual(step["status"], "failed")
        self.assertIn(f"SHA256SUMS does not list `{self.WHEEL}` with its digest", step["detail"])

    def test_a_bare_version_from_wheels_with_no_record_is_not_the_candidate(self) -> None:
        loose = self.base / "loose"
        loose.mkdir()
        (loose / self.WHEEL).write_bytes(b"the wheel")
        step = self.install(loose)
        self.assertEqual(step["status"], "failed")
        self.assertIn("is not in a release directory's rehearsal/files", step["detail"])
        # A tag on the commit says nothing of a wheel from elsewhere: a pass rerun after
        # the tag still needs the rehearsal's record.
        self.assertEqual(self.install(loose, tags="v0.3.0\n")["status"], "failed")
        # A wheel that names the commit itself needs no record.
        self.assertEqual(self.install(loose, version=VERSION)["status"], "passed")

    def test_the_installed_wheel_is_the_one_whose_tags_the_metadata_repeats(self) -> None:
        self.assertEqual(
            sp.wheel_tags("fdu-0.3.0-cp312-abi3-manylinux_2_17_x86_64.manylinux2014_x86_64.whl"),
            {"cp312-abi3-manylinux_2_17_x86_64", "cp312-abi3-manylinux2014_x86_64"},
        )
        self.assertIsNone(sp.wheel_tags("fdu.whl"))
        source = self.base / "files"
        source.mkdir()
        names = [self.WHEEL, "fdu-0.3.0-cp312-abi3-macosx_11_0_arm64.whl"]
        for name in names:
            (source / name).write_bytes(b"x")
        tools = self.base / "tools"
        # Two wheels and nothing installed: no telling which.
        self.assertIsNone(sp.installed_wheel(tools, source))
        info = tools / "fdu" / "lib" / "python3.12" / "site-packages" / "fdu-0.3.0.dist-info"
        info.mkdir(parents=True)
        (info / "WHEEL").write_text(
            "Wheel-Version: 1.0\nTag: cp312-abi3-macosx_11_0_arm64\n", encoding="utf-8"
        )
        self.assertEqual(sp.installed_wheel(tools, source), source / names[1])


class MakeStateTests(Scratch):
    """
    No command the pass starts sees the make that started the pass: whatever a step's
    environment was built from, the real host leaves out what make exports to a recipe.
    """

    # Prints which of make's variables the command was given, as a JSON list.
    SHOW = "import json, os, sys; print(json.dumps(sorted(set(os.environ) & set(sys.argv[1:]))))"

    def test_make_s_exported_state_is_left_out_and_nothing_else(self) -> None:
        given = {**MAINTAINER_EXPORTS, "PATH": "/bin", "CARGO_TARGET_DIR": "/t"}
        kept = sp.step_environment(given)
        self.assertEqual(set(kept) & set(sp.MAKE_VARIABLES), set())
        self.assertEqual(set(given) - set(kept), set(sp.MAKE_VARIABLES))
        self.assertEqual(kept["PATH"], "/bin")
        self.assertEqual(kept["FDU_QA_LARGE"], MAINTAINER_EXPORTS["FDU_QA_LARGE"])

    def test_the_real_host_leaves_it_out_of_every_command(self) -> None:
        made = {name: MAINTAINER_EXPORTS[name] for name in sp.MAKE_VARIABLES}
        argv = [sys.executable, "-c", self.SHOW, *sp.MAKE_VARIABLES]
        log = self.base / "step.log"
        status = sp.Host().execute(
            argv, cwd=self.base, env={**os.environ, **made}, log=log, header=[]
        )
        self.assertEqual((status, sp.body(log)), (0, "[]"))
        # A command started with the pass's own environment, as `capture` does by default.
        with mock.patch.dict(os.environ, made):
            status, output = sp.Host().capture(argv, cwd=self.base)
        self.assertEqual((status, output.strip()), (0, "[]"))


class AmbientEnvironmentTests(unittest.TestCase):
    """
    The release guide tells a maintainer to export the pass's identity and trees, and
    `make check` runs this suite under make: neither may change a verdict here. With
    `FDU_QA_LARGE` exported, a harness test once failed `make check`'s release tests, and
    so the stability pass's own `make check` and `make release-rehearse` gates (fdu-ztwr).
    """

    def test_the_driver_s_tests_pass_whatever_a_maintainer_exported(self) -> None:
        loader = unittest.defaultTestLoader
        cases = (ConfigureTests, PrerequisiteTests, RunTests, GivenWheelTests, ReportTests)
        suite = unittest.TestSuite(loader.loadTestsFromTestCase(case) for case in cases)
        result = unittest.TestResult()
        with mock.patch.dict(os.environ, MAINTAINER_EXPORTS):
            with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
                suite.run(result)
            # Each test sets the exports aside and puts them back.
            self.assertEqual(os.environ["FDU_QA_LARGE"], MAINTAINER_EXPORTS["FDU_QA_LARGE"])
        failed = [str(test) for test, _ in [*result.failures, *result.errors]]
        self.assertEqual(failed, [])
        self.assertGreater(result.testsRun, 50)


class TimeoutTests(Scratch):
    """A command that outlives its time is stopped with everything it started."""

    def test_a_hung_command_is_stopped_and_fails_its_step(self) -> None:
        log = self.base / "hung.log"
        started = time.monotonic()
        with self.assertRaises(sp.StepError) as raised:
            sp.Host().execute(
                ["sh", "-c", "trap 'echo cleaned > marker' TERM; echo begun; sleep 60 & sleep 60"],
                cwd=self.base,
                env=dict(os.environ),
                log=log,
                header=["== gate: hung"],
                timeout=0.5,
            )
        # The background sleep held the pipe open: only stopping the group ends the read.
        self.assertLess(time.monotonic() - started, 30)
        self.assertIn("was still running after", str(raised.exception))
        self.assertEqual(raised.exception.logs, [log])
        text = log.read_text(encoding="utf-8")
        self.assertRegex(text, r"== end: \S+ \(stopped after ")
        self.assertEqual(sp.body(log).splitlines()[0], "begun")
        # It was asked to stop before it was made to: its own cleanup ran.
        self.assertEqual((self.base / "marker").read_text(encoding="utf-8"), "cleaned\n")

    def test_a_descendant_outside_the_group_cannot_hold_the_pass_by_the_pipe(self) -> None:
        stray = (
            "import os, time\n"
            "if os.fork() == 0:\n"
            "    os.setsid()\n"
            "    time.sleep(40)\n"
            "    os._exit(0)\n"
            "time.sleep(60)\n"
        )
        started = time.monotonic()
        with self.assertRaises(sp.StepError):
            sp.Host().execute(
                [sys.executable, "-c", stray],
                cwd=self.base,
                env=dict(os.environ),
                log=self.base / "stray.log",
                header=[],
                timeout=0.5,
            )
        self.assertLess(time.monotonic() - started, 30)

    def test_a_termination_signal_to_the_driver_stops_the_running_step_too(self) -> None:
        # The step is in a process group of its own, which the signal does not reach.
        pidfile = self.base / "step.pid"
        driver = (
            "import os, sys\n"
            f"sys.path.insert(0, {str(ROOT)!r})\n"
            "from pathlib import Path\n"
            "from scripts.release import stability_pass as sp\n"
            "sp.TERMINATION.install()\n"
            "sp.Host().execute(['sh', '-c', 'echo $$ > step.pid; sleep 60'], cwd=Path.cwd(),\n"
            "                  env=dict(os.environ), log=Path('driver.log'), header=[])\n"
        )
        process = subprocess.Popen([sys.executable, "-c", driver], cwd=self.base)
        try:
            deadline = time.monotonic() + 30
            while not (pidfile.exists() and pidfile.read_text().strip()):
                self.assertLess(time.monotonic(), deadline, "the step never started")
                time.sleep(0.05)
            step = int(pidfile.read_text())
            process.send_signal(signal.SIGTERM)
            self.assertEqual(process.wait(timeout=30), 128 + signal.SIGTERM)
        finally:
            process.kill()
            process.wait()
        with self.assertRaises(ProcessLookupError):
            os.kill(step, 0)

    def test_a_signal_while_a_step_starts_waits_until_the_step_can_be_stopped(self) -> None:
        termination = sp.Termination()
        termination.hold()
        termination.handle(signal.SIGTERM, None)
        self.assertEqual(termination.pending, signal.SIGTERM)
        with self.assertRaises(SystemExit) as raised:
            termination.release()
        self.assertEqual(raised.exception.code, 128 + signal.SIGTERM)
        # Once released, a signal is raised where it lands; Ctrl-C stays Ctrl-C.
        with self.assertRaises(KeyboardInterrupt):
            termination.handle(signal.SIGINT, None)
        termination.release()

    def test_a_command_inside_its_time_runs_to_its_own_status(self) -> None:
        log = self.base / "quick.log"
        status = sp.Host().execute(
            [sys.executable, "-c", "print('done'); raise SystemExit(3)"],
            cwd=self.base,
            env=dict(os.environ),
            log=log,
            header=[],
            timeout=60,
        )
        self.assertEqual((status, sp.body(log)), (3, "done"))

    def test_a_stopped_step_is_recorded_failed_with_its_log(self) -> None:
        log = self.base / "work" / "logs" / "gate-check.log"

        class Hung(FakeHost):
            def execute(self, argv: Any, **kwargs: Any) -> int:
                if list(map(str, argv))[-1] == "check":
                    raise sp.StepError("`make check` was still running after 360 minutes", [log])
                return super().execute(argv, **kwargs)

        argv = ["--commit", SHA, "--work-dir", str(self.base / "work"), "--only", "gates"]
        status = quietly(lambda: sp.main(argv, Hung(script=lambda args, env: (0, CROSS_LINT))))
        state = json.loads((self.base / "work" / "state.json").read_text(encoding="utf-8"))
        self.assertEqual(status, sp.EXIT_FAILED)
        self.assertEqual(state["steps"]["check"]["status"], "failed")
        self.assertEqual(state["steps"]["check"]["logs"], [str(log)])
        # The gates after it still ran.
        self.assertEqual(state["steps"]["release-rehearse"]["status"], "passed")


class ReportTests(Scratch):
    """The dated report and the summary tables, in the 0.3.0 record's shapes."""

    def write_pass(self, failed: str | None = None, skipped: str | None = None) -> Path:
        work = self.base / "work"
        logs = work / "logs"
        logs.mkdir(parents=True)
        private = str(self.base / "small")
        outputs = {
            "gate-check": ("check", "OK"),
            "gate-semver-check": ("semver-check", "fdu 0.3.0: starts a new compatibility series"),
            "peer-self-test": (
                "peer-self-test",
                PEER_OUTPUT.format(root=f"{work}/scratch/fdu-peer-agreement-ab12/probe root"),
            ),
            "peer-trees": ("peer-trees", PEER_OUTPUT.format(root=private)),
            "pty-probe": ("pty-probe", f"ok   a frame\n     sample frame: ⠴ {private}  Scanning"),
            "correctness-refusals": ("refusals", REFUSALS),
        }
        steps: dict[str, Any] = {}
        for log, (step, output) in outputs.items():
            path = logs / f"{log}.log"
            path.write_text(f"== commit: {SHA}\n{output}\n== exit status: 0\n", encoding="utf-8")
            steps[step] = {"status": "passed", "detail": f"{step} detail", "logs": [str(path)]}
        for step in sp.STEPS:
            steps.setdefault(step, {"status": "passed", "detail": f"{step} detail", "logs": []})
        if failed:
            steps[failed] = {"status": "failed", "detail": "it broke", "logs": []}
        if skipped:
            steps[skipped] = {"status": "skipped", "detail": "not installed: dua", "logs": []}
        rows = [
            {"phase": "sanity", "name": "help", "verdict": "ok"},
            {"phase": "views", "name": "documents-no-analyze", "verdict": "warn"},
            {"phase": "cache-analyze", "name": "on-code-2", "verdict": "ok"},
            {"phase": "large", "name": "large-summary-depth1", "verdict": "ok"},
        ]
        (work / "qa").mkdir()
        (work / "qa" / "results.json").write_text(json.dumps({"rows": rows}), encoding="utf-8")
        (work / "qa" / "results.md").write_text(
            "| Phase | Name |\n| --- | --- |\n| sanity | help |\n", encoding="utf-8"
        )
        state: dict[str, Any] = {
            "commit": SHA,
            "tree": TREE,
            "version": "0.3.0",
            "steps": steps,
            "candidate": {"fdu": f"{work}/bin/fdu", "version": VERSION, "wheels": ["fdu.whl"]},
            "paths": {"trees": {"small": private}, "work": str(work), "tmp": "/tmp"},
            "labels": {"small": "small"},
            "variables": {"FDU_QA_SMALL": "small"},
            "regime": {"system": "Linux x86_64", "user": "root", "peers": {"GNU du": "du 9.4"}},
        }
        (work / "state.json").write_text(json.dumps(state), encoding="utf-8")
        return work

    def written(self, work: Path) -> tuple[str, str]:
        state = json.loads((work / "state.json").read_text(encoding="utf-8"))
        report, tables = sp.write_report(work, state, "2026-10-01", "/home/nobody-here")
        self.assertEqual(report.name, "report-2026-10-01-release-0.3.0-stability-pass.md")
        return report.read_text(encoding="utf-8"), tables.read_text(encoding="utf-8")

    def test_the_report_has_the_records_sections_and_no_private_path(self) -> None:
        report, tables = self.written(self.write_pass())
        self.assertTrue(report.startswith("# 0.3.0 Stability Pass — 2026-10-01\n"))
        for heading in ("## Verdict", "## Regime", "## Reproduce", "## Full Tables"):
            self.assertIn(f"\n{heading}\n", report)
        self.assertIn(f"The pass tested commit `{SHA}`, tree `{TREE}`.", report)
        self.assertIn("Nothing failed, and nothing was skipped.", report)
        self.assertIn("| `make check` | Passed: check detail |", report)
        self.assertIn("| Correctness, refusal tree as `nobody` | Passed: refusals detail |", report)
        self.assertIn("#### `<scratch>/probe root`", report)
        self.assertIn("#### `small`", report)
        self.assertIn("sample frame: ⠴ small  Scanning", report)
        self.assertIn("```\ncase ", report)
        self.assertIn("export FDU_QA_SMALL=small", report)
        self.assertTrue(report.endswith("-->\n"))
        for text in (report, tables):
            self.assertNotIn(str(self.base), text)

    def test_a_private_path_in_a_detail_a_declared_value_or_the_user_is_not_printed(self) -> None:
        work = self.write_pass()
        state = json.loads((work / "state.json").read_text(encoding="utf-8"))
        # A failure's detail names paths: a worktree, a log, an interpreter's last error.
        state["steps"]["check"] = {
            "status": "failed",
            "detail": f"/home/alice/releases/0.3.0/stability/worktree is not a clean checkout; "
            f"see {work}/logs/gate-check.log",
            "logs": [],
        }
        state["steps"]["refusals"]["detail"] = (
            "nobody cannot read the correctness scripts (PermissionError: [Errno 13] "
            "Permission denied: '/Users/bob/src/fdu/tests/correctness/warm_cold.py')"
        )
        state["steps"]["break-partial-stored"]["detail"] = "internal error: OSError('/root/x')"
        # An older record held the login name, and a declared value can be a path.
        state["regime"]["user"] = "alice"
        state["regime"]["declared"] = {"UV_PYTHON": "/home/alice/.pyenv/versions/3.12/bin/python"}
        (work / "state.json").write_text(json.dumps(state), encoding="utf-8")
        report, tables = self.written(work)
        for text in (report, tables):
            for private in ("alice", "bob", "/root", str(self.base)):
                self.assertNotIn(private, text)
        self.assertIn(
            "| `make check` | Failed: <home>/releases/0.3.0/stability/worktree is", report
        )
        self.assertIn("see <work>/logs/gate-check.log |", report)
        self.assertIn("Permission denied: '<home>/src/fdu/tests/correctness/warm_cold.py'", tables)
        self.assertIn("`UV_PYTHON=<home>/.pyenv/versions/3.12/bin/python`", report)
        self.assertIn("running as an unprivileged user.", report)

    def test_the_refusal_rows_name_who_ran_those_steps_not_the_last_run(self) -> None:
        work = self.write_pass()
        state = json.loads((work / "state.json").read_text(encoding="utf-8"))
        # Root ran the pass; an unprivileged user wrote the report again later.
        for step in state["steps"].values():
            step["user"] = "root"
        state["steps"]["served"]["user"] = "unprivileged"
        state["regime"]["user"] = "unprivileged"
        (work / "state.json").write_text(json.dumps(state), encoding="utf-8")
        report, tables = self.written(work)
        self.assertIn("| Correctness, refusal tree as `nobody` |", report)
        self.assertIn("| `--refusals-only`, refusal tree, as `nobody` |", tables)
        self.assertIn("and as an unprivileged user for served.", report)

    def test_a_phase_the_harness_stopped_in_is_blocked_and_shows_its_skips(self) -> None:
        work = self.write_pass()
        # A memory-limit stop as the harness writes it: the check that hit the limit
        # keeps `ok`, and nothing after it is written.
        rows = [
            {"phase": "sanity", "name": "help", "verdict": "ok"},
            {"phase": "medium", "name": "medium-default", "verdict": "ok"},
            {"phase": "large", "name": "large-summary", "verdict": "ok"},
        ]
        results = {"stopped_reason": "large-summary: RSS limit", "rows": rows}
        (work / "qa" / "results.json").write_text(json.dumps(results), encoding="utf-8")
        _, tables = self.written(work)
        self.assertIn("| Phase 2: Small-tree views | ✅ Passed | 1 checks: 1 ok |", tables)
        self.assertIn("| Phase 4: Medium tree | ✅ Passed | 1 checks: 1 ok |", tables)
        self.assertIn(
            "| Phase 5: Bounded large tree | ⏸️ Blocked | 1 checks: 1 ok; the harness "
            "stopped at large-summary: RSS limit |",
            tables,
        )
        # A stop in an earlier phase cuts every later one, rows or none; a SIGKILL's
        # later checks are `skip` rows.
        rows = [
            {"phase": "sanity", "name": "help", "verdict": "ok"},
            {"phase": "medium", "name": "medium-default", "verdict": "fail"},
            {"phase": "medium", "name": "medium-tree", "verdict": "skip"},
        ]
        results = {"stopped_reason": "medium-default: SIGKILL", "rows": rows}
        (work / "qa" / "results.json").write_text(json.dumps(results), encoding="utf-8")
        _, tables = self.written(work)
        self.assertIn("| Phase 2: Small-tree views | ✅ Passed | 1 checks: 1 ok |", tables)
        self.assertIn("| Phase 4: Medium tree | ❌ Failed | 2 checks: 1 fail, 1 skip", tables)
        self.assertIn(
            "| Phase 5: Bounded large tree | ⏸️ Blocked | No rows; the harness stopped at "
            "medium-default: SIGKILL |",
            tables,
        )

    def test_a_given_wheel_is_named_with_what_ties_it_to_the_commit(self) -> None:
        work = self.write_pass()
        state = json.loads((work / "state.json").read_text(encoding="utf-8"))
        self.assertIn(
            "- **Candidate.** The `fdu.whl` wheel built from the commit,", self.written(work)[0]
        )
        state["candidate"] = {
            "fdu": f"{work}/bin/fdu",
            "version": "fdu 0.3.0",
            "wheel": "fdu-0.3.0-cp312-abi3-manylinux_2_34_x86_64.whl",
            "built": False,
            "proof": "which the rehearsal's SHA256SUMS lists",
        }
        (work / "state.json").write_text(json.dumps(state), encoding="utf-8")
        self.assertIn(
            "- **Candidate.** The given `fdu-0.3.0-cp312-abi3-manylinux_2_34_x86_64.whl` wheel, "
            "which the rehearsal's SHA256SUMS lists, installed with",
            self.written(work)[0],
        )

    def test_the_summary_tables_take_the_playbook_and_runbook_shapes(self) -> None:
        _, tables = self.written(self.write_pass())
        self.assertTrue(tables.startswith("# 0.3.0 Stability Pass: Summary Tables\n"))
        self.assertIn("| Phase | Status | Notes |", tables)
        self.assertIn("| Phase 1: Setup | ✅ Passed | candidate detail |", tables)
        self.assertIn(
            "| Phase 2: Small-tree views | ✅ Passed | 2 checks: 1 ok, 1 warn "
            "(`documents-no-analyze`) |",
            tables,
        )
        self.assertIn("| Phase 4: Medium tree | ⏸️ Blocked | No rows; the harness skipped", tables)
        self.assertIn("| Phase 6: Terminal Progress | ⏳ Pending |", tables)
        self.assertIn("| Phase 7: Peer agreement | ✅ Passed | du 9.4.", tables)
        self.assertIn("| Pass | Result |", tables)
        self.assertIn("| `cross_warm.py`, complete tree | cross-warm detail |", tables)
        self.assertIn("- **Partial answer stored.**", tables)

    def test_failures_skips_and_steps_not_run_are_named(self) -> None:
        work = self.write_pass(failed="check", skipped="peer-trees")
        state = json.loads((work / "state.json").read_text(encoding="utf-8"))
        del state["steps"]["served"]
        (work / "state.json").write_text(json.dumps(state), encoding="utf-8")
        report, tables = self.written(work)
        self.assertIn("Failed: check. Skipped: peer-trees. Not run: served.", report)
        self.assertIn("| `make check` | Failed: it broke |", report)
        self.assertIn("| Correctness, served tree | Not run |", report)
        self.assertIn("| Phase 7: Peer agreement | ⏸️ Blocked |", tables)


if __name__ == "__main__":
    unittest.main()
