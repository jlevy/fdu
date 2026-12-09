"""Tests for the installed-CLI QA harness's reading of `/usr/bin/time` output and its
cache-reuse verdicts."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

from scripts import run_installed_cli_qa as qa


def parsed(text: str) -> tuple[float | None, float | None]:
    with tempfile.TemporaryDirectory() as temporary:
        path = Path(temporary) / "time.txt"
        path.write_text(text, encoding="utf-8")
        return qa.parse_time_file(path)


class TimeFileTests(unittest.TestCase):
    def test_gnu_output_after_a_non_zero_exit_reads_the_labelled_fields(self) -> None:
        # GNU time prefixes this line on any non-zero exit; its status once became the wall
        # time, so a 0.02 s usage error read as 2.000 s (fdu-6zsp).
        real, rss = parsed("Command exited with non-zero status 2\nreal 0.02\nmaxrss 6144\n")
        self.assertEqual(real, 0.02)
        self.assertEqual(rss, 6.0)

    def test_gnu_output_after_a_clean_exit(self) -> None:
        self.assertEqual(parsed("real 1.25\nmaxrss 2048\n"), (1.25, 2.0))

    def test_a_signal_line_is_not_a_time_either(self) -> None:
        text = "Command terminated by signal 9\nreal 3.50\nmaxrss 1024\n"
        self.assertEqual(parsed(text), (3.5, 1.0))

    def test_bsd_output(self) -> None:
        text = (
            "        0.02 real         0.00 user         0.00 sys\n"
            "             2097152  maximum resident set size\n"
            "                   0  average shared memory size\n"
        )
        self.assertEqual(parsed(text), (0.02, 2.0))

    def test_a_missing_or_empty_file_has_no_numbers(self) -> None:
        self.assertEqual(parsed(""), (None, None))


COLD = (1706, 0, 0.12)
WARM = (0, 1706, 0.04)


def footer(fresh: int, cached: int) -> str:
    """A footer in the shape fdu 0.7 prints, as the release stability pass recorded it."""
    if fresh:
        analysis = f"content read 41 MiB at 355 MiB/s; analysis {fresh:,} fresh at 14,642 files/s"
        return f"perf: took 124.6 ms to walk 1,706 files (100 MiB); {analysis}, {cached:,} cached; cold scan"
    analysis = f"content read 0 B; analysis {fresh:,} fresh, {cached:,} cached (96 MiB)"
    return f"perf: took 22.2 ms to walk 1,706 files (100 MiB); {analysis}; warm revalidation"


def judged(runs: dict[str, tuple[int, int, float]]) -> dict[str, qa.Row]:
    """The cache-analyze rows after judging, from each run's (fresh, cached, seconds)."""
    suite = qa.Suite(version="", fdu="", host="", started="")
    for name, (fresh, cached, seconds) in runs.items():
        suite.rows.append(
            qa.Row(
                phase="cache-analyze",
                name=name,
                argv="",
                exit=0,
                real_s=seconds,
                rss_mib=None,
                out_bytes=0,
                note="",
                footer=footer(fresh, cached),
            )
        )
    qa.judge_cache_reuse(SimpleNamespace(suite=suite))
    return {row.name: row for row in suite.rows}


class CacheReuseTests(unittest.TestCase):
    def test_a_second_run_no_faster_than_a_cold_first_warns(self) -> None:
        row = judged({"on-lines-1": COLD, "on-lines-2": (0, 1706, 0.12)})["on-lines-2"]
        self.assertEqual(row.verdict, "warn")
        self.assertIn("not materially faster", row.note)

    def test_a_faster_second_run_passes(self) -> None:
        rows = judged({"on-code-1": COLD, "on-code-2": WARM})
        self.assertEqual(rows["on-code-2"].verdict, "ok")

    def test_lines_left_warm_by_the_cold_code_run_has_no_speedup_to_judge(self) -> None:
        # Content records are cached per unit: the cold `code` run stored the lines
        # records it read, so both lines runs revalidate in the same time. That is reuse.
        rows = judged(
            {"on-code-1": COLD, "on-code-2": WARM, "on-lines-1": WARM, "on-lines-2": WARM}
        )
        self.assertEqual(rows["on-lines-2"].verdict, "ok")
        self.assertIn("first run already warm", rows["on-lines-2"].note)

    def test_a_warm_first_code_run_is_a_leak_and_still_warns(self) -> None:
        # Each phase has a fresh cache home, so nothing before it may leave code warm.
        rows = judged(
            {"on-code-1": WARM, "on-code-2": WARM, "on-lines-1": WARM, "on-lines-2": WARM}
        )
        self.assertEqual(rows["on-code-2"].verdict, "warn")
        self.assertEqual(rows["on-lines-2"].verdict, "warn")


class CacheEnvironmentTests(unittest.TestCase):
    def test_an_inherited_cache_directory_cannot_share_a_cache_across_phases(self) -> None:
        env = qa.cache_env({"FDU_CACHE_DIR": "/elsewhere", "HOME": "/h"}, Path("/phase"))
        self.assertEqual(env, {"HOME": "/h", "XDG_CACHE_HOME": "/phase"})


if __name__ == "__main__":
    unittest.main()
