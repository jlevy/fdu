"""The shared atomic writer: whole files or none, with the call it replaces' behaviour."""

from __future__ import annotations

import errno
import gzip
import io
import os
import stat
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from scripts import atomic_write
from scripts.atomic_write import (
    complete_lines,
    open_atomic,
    open_private_atomic_at,
    write_bytes_atomic,
    write_text_atomic,
)


def leftovers(directory: Path) -> list[str]:
    return sorted(entry.name for entry in directory.iterdir() if ".tmp." in entry.name)


class AtomicWriteTests(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.addCleanup(self._remove, self.directory)

    @staticmethod
    def _remove(directory: Path) -> None:
        for entry in sorted(directory.rglob("*"), reverse=True):
            if entry.is_dir() and not entry.is_symlink():
                entry.rmdir()
            else:
                entry.unlink()
        directory.rmdir()

    def test_writes_text_and_bytes_like_pathlib(self) -> None:
        text = self.directory / "notes.md"
        write_text_atomic(text, "one\ntwo\n", encoding="utf-8")
        plain = self.directory / "plain.md"
        plain.write_text("one\ntwo\n", encoding="utf-8")
        self.assertEqual(text.read_bytes(), plain.read_bytes())

        blob = self.directory / "blob.bin"
        write_bytes_atomic(blob, b"\x00\x01")
        self.assertEqual(blob.read_bytes(), b"\x00\x01")
        self.assertEqual(leftovers(self.directory), [])

    def test_replaces_an_existing_file_whole(self) -> None:
        target = self.directory / "state.json"
        target.write_text("old", encoding="utf-8")
        write_text_atomic(target, "new", encoding="utf-8")
        self.assertEqual(target.read_text(encoding="utf-8"), "new")
        self.assertEqual(leftovers(self.directory), [])

    def test_a_failure_mid_write_leaves_the_old_file_and_no_temporary(self) -> None:
        target = self.directory / "state.json"
        target.write_text("old", encoding="utf-8")
        with self.assertRaisesRegex(RuntimeError, "interrupted"), open_atomic(target) as output:
            output.write("half of the new")
            raise RuntimeError("interrupted")
        self.assertEqual(target.read_text(encoding="utf-8"), "old")
        self.assertEqual(leftovers(self.directory), [])

    def test_the_target_is_untouched_until_the_block_completes(self) -> None:
        target = self.directory / "report.md"
        target.write_text("old", encoding="utf-8")
        with open_atomic(target, encoding="utf-8") as output:
            output.write("new")
            output.flush()
            self.assertEqual(target.read_text(encoding="utf-8"), "old")
            self.assertEqual(len(leftovers(self.directory)), 1)
        self.assertEqual(target.read_text(encoding="utf-8"), "new")

    def test_an_unencodable_text_fails_before_the_target_changes(self) -> None:
        target = self.directory / "ascii.txt"
        target.write_text("old", encoding="ascii")
        with self.assertRaises(UnicodeEncodeError):
            write_text_atomic(target, "café", encoding="ascii")
        self.assertEqual(target.read_text(encoding="ascii"), "old")
        self.assertEqual(leftovers(self.directory), [])

    def test_exclusive_mode_refuses_an_existing_target(self) -> None:
        target = self.directory / "run.json"
        with open_atomic(target, "x", encoding="utf-8") as output:
            output.write("first")
        with self.assertRaises(FileExistsError), open_atomic(target, "x") as output:
            output.write("second")
        self.assertEqual(target.read_text(encoding="utf-8"), "first")
        self.assertEqual(leftovers(self.directory), [])

    def test_exclusive_mode_loses_a_race_without_clobbering(self) -> None:
        target = self.directory / "run.json"
        with self.assertRaises(FileExistsError), open_atomic(target, "xb") as output:
            target.write_bytes(b"the other writer")
            output.write(b"ours")
        self.assertEqual(target.read_bytes(), b"the other writer")
        self.assertEqual(leftovers(self.directory), [])

    def test_exclusive_mode_publishes_where_the_filesystem_has_no_hard_links(self) -> None:
        for code in sorted({errno.EPERM, errno.ENOTSUP, errno.EOPNOTSUPP, errno.EXDEV}):
            target = self.directory / f"run-{code}.json"
            with (
                self.subTest(errno=errno.errorcode[code]),
                mock.patch.object(atomic_write.os, "link", side_effect=OSError(code, "no")),
            ):
                with open_atomic(target, "x", encoding="utf-8") as output:
                    output.write("first")
                self.assertEqual(target.read_text(encoding="utf-8"), "first")
                with self.assertRaises(FileExistsError), open_atomic(target, "x") as output:
                    output.write("second")
                self.assertEqual(target.read_text(encoding="utf-8"), "first")
        self.assertEqual(leftovers(self.directory), [])

    def test_exclusive_mode_without_hard_links_loses_a_race_without_clobbering(self) -> None:
        target = self.directory / "run.json"
        no_links = OSError(errno.EPERM, "Operation not permitted")
        with (
            mock.patch.object(atomic_write.os, "link", side_effect=no_links),
            self.assertRaises(FileExistsError),
            open_atomic(target, "xb") as output,
        ):
            target.write_bytes(b"the other writer")
            output.write(b"ours")
        self.assertEqual(target.read_bytes(), b"the other writer")
        self.assertEqual(leftovers(self.directory), [])

    def test_exclusive_mode_without_hard_links_removes_its_reservation_on_failure(self) -> None:
        target = self.directory / "run.json"
        no_links = OSError(errno.ENOTSUP, "Operation not supported")
        with (
            mock.patch.object(atomic_write.os, "link", side_effect=no_links),
            mock.patch.object(atomic_write.os, "replace", side_effect=OSError(errno.EIO, "io")),
            self.assertRaises(OSError),
            open_atomic(target, "x") as output,
        ):
            output.write("ours")
        self.assertFalse(target.exists())
        self.assertEqual(leftovers(self.directory), [])

    def test_exclusive_mode_reports_any_other_link_failure(self) -> None:
        target = self.directory / "run.json"
        denied = OSError(errno.EACCES, "Permission denied")
        with (
            mock.patch.object(atomic_write.os, "link", side_effect=denied),
            self.assertRaises(PermissionError),
            open_atomic(target, "x") as output,
        ):
            output.write("ours")
        self.assertFalse(target.exists())
        self.assertEqual(leftovers(self.directory), [])

    def test_a_child_process_can_write_through_the_handle(self) -> None:
        target = self.directory / "stdout.txt"
        with open_atomic(target, "wb") as output:
            os.write(output.fileno(), b"from a descriptor\n")
        self.assertEqual(target.read_bytes(), b"from a descriptor\n")

    def test_deterministic_gzip_through_the_handle(self) -> None:
        target = self.directory / "run.json.gz"
        payload = b'{"runs": []}\n'
        with (
            open_atomic(target, "wb") as raw,
            gzip.GzipFile(filename="", mode="wb", fileobj=raw, compresslevel=9, mtime=0) as out,
        ):
            out.write(payload)
        buffer = io.BytesIO()
        with gzip.GzipFile(filename="", mode="wb", fileobj=buffer, compresslevel=9, mtime=0) as out:
            out.write(payload)
        self.assertEqual(target.read_bytes(), buffer.getvalue())

    @unittest.skipUnless(os.name == "posix", "permission bits are POSIX")
    def test_permissions_match_what_open_would_give(self) -> None:
        fresh = self.directory / "fresh.txt"
        write_text_atomic(fresh, "x")
        plain = self.directory / "plain.txt"
        plain.write_text("x")
        self.assertEqual(stat.S_IMODE(fresh.stat().st_mode), stat.S_IMODE(plain.stat().st_mode))

        script = self.directory / "run.sh"
        script.write_text("#!/bin/sh\n")
        script.chmod(0o750)
        write_text_atomic(script, "#!/bin/sh\necho\n")
        self.assertEqual(stat.S_IMODE(script.stat().st_mode), 0o750)

    @unittest.skipUnless(hasattr(os, "symlink") and os.name == "posix", "needs symlinks")
    def test_a_symbolic_link_is_written_through(self) -> None:
        real = self.directory / "real.txt"
        real.write_text("old", encoding="utf-8")
        link = self.directory / "link.txt"
        link.symlink_to(real.name)
        write_text_atomic(link, "new", encoding="utf-8")
        self.assertTrue(link.is_symlink())
        self.assertEqual(real.read_text(encoding="utf-8"), "new")

    def test_complete_lines_drops_only_a_torn_last_record(self) -> None:
        log = self.directory / "runs.jsonl"
        log.write_text('{"a": 1}\n{"b": 2}\n', encoding="utf-8")
        self.assertEqual(complete_lines(log, encoding="utf-8"), ['{"a": 1}', '{"b": 2}'])
        with log.open("a", encoding="utf-8") as output:
            output.write('{"c": ')
        self.assertEqual(complete_lines(log, encoding="utf-8"), ['{"a": 1}', '{"b": 2}'])
        log.write_text("", encoding="utf-8")
        self.assertEqual(complete_lines(log, encoding="utf-8"), [])

    def test_refuses_modes_that_are_not_a_whole_write(self) -> None:
        for mode in ("a", "r+", "w+"):
            with self.subTest(mode=mode), self.assertRaises(ValueError):
                open_atomic(self.directory / "log.txt", mode).__enter__()
        self.assertEqual(leftovers(self.directory), [])

    @unittest.skipUnless(
        {os.open, os.link, os.stat, os.unlink} <= os.supports_dir_fd
        and {os.link, os.stat} <= os.supports_follow_symlinks
        and hasattr(os, "O_DIRECTORY"),
        "private anchored publication needs dir_fd and link follow_symlinks=False",
    )
    def test_open_private_atomic_at_passes_follow_symlinks_false(self) -> None:
        directory_fd = os.open(self.directory, os.O_RDONLY | os.O_DIRECTORY)
        self.addCleanup(os.close, directory_fd)

        real_link = os.link
        with mock.patch.object(atomic_write.os, "link", wraps=real_link) as patched_link:
            with open_private_atomic_at(directory_fd, "secret.bin") as output:
                output.write(b"private")
            self.assertEqual(patched_link.call_count, 1)
            self.assertIs(patched_link.call_args.kwargs.get("follow_symlinks"), False)
        published = self.directory / "secret.bin"
        self.assertEqual(published.read_bytes(), b"private")
        self.assertEqual(stat.S_IMODE(published.stat().st_mode), 0o600)

        # Publication stays exclusive when another writer wins the final name.
        with (
            self.assertRaises(FileExistsError),
            open_private_atomic_at(directory_fd, "winner.bin") as output,
        ):
            output.write(b"second")
            with open_private_atomic_at(directory_fd, "winner.bin") as winner:
                winner.write(b"first")
        self.assertEqual((self.directory / "winner.bin").read_bytes(), b"first")
        self.assertEqual(leftovers(self.directory), [])

    @unittest.skipUnless(
        {os.open, os.link, os.stat, os.unlink} <= os.supports_dir_fd
        and {os.link, os.stat} <= os.supports_follow_symlinks
        and hasattr(os, "O_DIRECTORY"),
        "private anchored publication needs dir_fd and link follow_symlinks=False",
    )
    def test_private_writer_refuses_staging_and_publication_tampering_on_disk(self) -> None:
        # (a) Replacing the staging temporary with a symlink during yield refuses
        # publication, keeps the symlink target link count at 1, and preserves the
        # planted symlink rather than unlinking it in cleanup.
        with self.subTest("symlink_replacement"):
            subdir = self.directory / "symlink_replacement"
            subdir.mkdir()
            directory_fd = os.open(subdir, os.O_RDONLY | os.O_DIRECTORY)
            self.addCleanup(os.close, directory_fd)
            target = subdir / "target.txt"
            target.write_bytes(b"target-body")
            planted: Path | None = None
            with (
                self.assertRaises(OSError) as ctx,
                open_private_atomic_at(directory_fd, "swapped.bin") as output,
            ):
                output.write(b"temp-body")
                (temporary_name,) = leftovers(subdir)
                planted = subdir / temporary_name
                planted.unlink()
                planted.symlink_to(target.name)
            self.assertEqual(ctx.exception.errno, errno.EIO)
            self.assertIn("private staging file changed", str(ctx.exception))
            swapped = subdir / "swapped.bin"
            self.assertFalse(swapped.exists() or swapped.is_symlink())
            self.assertEqual(target.stat().st_nlink, 1)
            self.assertEqual(target.read_bytes(), b"target-body")
            assert planted is not None
            self.assertTrue(planted.is_symlink())
            self.assertEqual(os.readlink(planted), target.name)

        # (b) Replacing the staging temporary with a different regular file during
        # yield refuses publication and preserves the foreign file untouched.
        with self.subTest("regular_file_replacement"):
            subdir = self.directory / "regular_file_replacement"
            subdir.mkdir()
            directory_fd = os.open(subdir, os.O_RDONLY | os.O_DIRECTORY)
            self.addCleanup(os.close, directory_fd)
            planted = None
            with (
                self.assertRaises(OSError) as ctx,
                open_private_atomic_at(directory_fd, "replaced.bin") as output,
            ):
                output.write(b"ours")
                (temporary_name,) = leftovers(subdir)
                planted = subdir / temporary_name
                planted.unlink()
                planted.write_bytes(b"foreign")
                planted.chmod(0o600)
            self.assertEqual(ctx.exception.errno, errno.EIO)
            self.assertIn("private staging file changed", str(ctx.exception))
            self.assertFalse((subdir / "replaced.bin").exists())
            assert planted is not None
            self.assertTrue(planted.exists() and not planted.is_symlink())
            self.assertEqual(planted.read_bytes(), b"foreign")

        # (c) Unlinking the staging temporary during yield fails closed without
        # publishing the final name.
        with self.subTest("unlinked_staging"):
            subdir = self.directory / "unlinked_staging"
            subdir.mkdir()
            directory_fd = os.open(subdir, os.O_RDONLY | os.O_DIRECTORY)
            self.addCleanup(os.close, directory_fd)
            with (
                self.assertRaises(OSError) as ctx,
                open_private_atomic_at(directory_fd, "unlinked.bin") as output,
            ):
                output.write(b"ours")
                (temporary_name,) = leftovers(subdir)
                (subdir / temporary_name).unlink()
            self.assertEqual(ctx.exception.errno, errno.EIO)
            self.assertIn("private staging file changed", str(ctx.exception))
            self.assertFalse((subdir / "unlinked.bin").exists())
            self.assertEqual(leftovers(subdir), [])

        # (d) Post-link swap race: another writer replaces the final name right after
        # os.link; publication fails closed, the replacement survives, and our own
        # staging temporary is cleaned up.
        with self.subTest("post_link_swap_race"):
            subdir = self.directory / "post_link_swap_race"
            subdir.mkdir()
            directory_fd = os.open(subdir, os.O_RDONLY | os.O_DIRECTORY)
            self.addCleanup(os.close, directory_fd)
            replacement = subdir / "replacement.bin"
            replacement.write_bytes(b"concurrent-winner")
            replacement.chmod(0o600)
            real_link = os.link

            def link_then_swap(src: str, dst: str, **kwargs: object) -> None:
                real_link(src, dst, **kwargs)
                os.replace(replacement, subdir / dst)

            with (
                mock.patch.object(atomic_write.os, "link", side_effect=link_then_swap),
                self.assertRaises(OSError) as ctx,
                open_private_atomic_at(directory_fd, "after.bin") as output,
            ):
                output.write(b"ours")
            self.assertEqual(ctx.exception.errno, errno.EIO)
            self.assertIn("private publication changed", str(ctx.exception))
            published = subdir / "after.bin"
            self.assertTrue(published.exists() and not published.is_symlink())
            self.assertEqual(published.read_bytes(), b"concurrent-winner")
            self.assertEqual(leftovers(subdir), [])

        # (e) Widened permissions or an extra hard link planted during yield are
        # refused fail-closed before publication, while our own staging name is removed.
        with self.subTest("widened_permissions"):
            subdir = self.directory / "widened_permissions"
            subdir.mkdir()
            directory_fd = os.open(subdir, os.O_RDONLY | os.O_DIRECTORY)
            self.addCleanup(os.close, directory_fd)
            with (
                self.assertRaises(OSError) as ctx,
                open_private_atomic_at(directory_fd, "chmod.bin") as output,
            ):
                output.write(b"secret")
                (temporary_name,) = leftovers(subdir)
                (subdir / temporary_name).chmod(0o644)
            self.assertEqual(ctx.exception.errno, errno.EIO)
            self.assertIn("private staging file changed", str(ctx.exception))
            self.assertFalse((subdir / "chmod.bin").exists())
            self.assertEqual(leftovers(subdir), [])

        with self.subTest("extra_hard_link"):
            subdir = self.directory / "extra_hard_link"
            subdir.mkdir()
            directory_fd = os.open(subdir, os.O_RDONLY | os.O_DIRECTORY)
            self.addCleanup(os.close, directory_fd)
            extra = subdir / "extra.bin"
            with (
                self.assertRaises(OSError) as ctx,
                open_private_atomic_at(directory_fd, "linked.bin") as output,
            ):
                output.write(b"secret")
                (temporary_name,) = leftovers(subdir)
                os.link(subdir / temporary_name, extra)
            self.assertEqual(ctx.exception.errno, errno.EIO)
            self.assertIn("private staging file changed", str(ctx.exception))
            self.assertFalse((subdir / "linked.bin").exists())
            self.assertTrue(extra.exists())
            self.assertEqual(leftovers(subdir), [])

        # Pre-yield fdopen failure after closing the descriptor propagates the real
        # error instead of a masking EBADF, removing our temporary only if unchanged.
        with self.subTest("fdopen_closes_descriptor_before_failing"):
            subdir = self.directory / "fdopen_cleanup"
            subdir.mkdir()
            directory_fd = os.open(subdir, os.O_RDONLY | os.O_DIRECTORY)
            self.addCleanup(os.close, directory_fd)

            def fail_after_closing(fd: int, *_args: object, **_kwargs: object) -> object:
                os.close(fd)
                raise RuntimeError("fdopen failed")

            with (
                mock.patch.object(atomic_write.os, "fdopen", side_effect=fail_after_closing),
                self.assertRaisesRegex(RuntimeError, "fdopen failed"),
                open_private_atomic_at(directory_fd, "setup.bin"),
            ):
                pass
            self.assertEqual(leftovers(subdir), [])

        with self.subTest("fdopen_failure_preserves_replaced_temporary"):
            subdir = self.directory / "fdopen_replaced"
            subdir.mkdir()
            directory_fd = os.open(subdir, os.O_RDONLY | os.O_DIRECTORY)
            self.addCleanup(os.close, directory_fd)
            planted = None

            def replace_then_fail(fd: int, *_args: object, **_kwargs: object) -> object:
                nonlocal planted
                (temporary_name,) = leftovers(subdir)
                planted = subdir / temporary_name
                os.close(fd)
                planted.unlink()
                planted.write_bytes(b"foreign-setup")
                raise RuntimeError("fdopen failed after swap")

            with (
                mock.patch.object(atomic_write.os, "fdopen", side_effect=replace_then_fail),
                self.assertRaisesRegex(RuntimeError, "fdopen failed after swap"),
                open_private_atomic_at(directory_fd, "setup-swapped.bin"),
            ):
                pass
            assert planted is not None
            self.assertTrue(planted.exists())
            self.assertEqual(planted.read_bytes(), b"foreign-setup")

        with self.subTest("fdopen_failure_preserves_atomically_replaced_temporary"):
            subdir = self.directory / "fdopen_atomic_replaced"
            subdir.mkdir()
            directory_fd = os.open(subdir, os.O_RDONLY | os.O_DIRECTORY)
            self.addCleanup(os.close, directory_fd)
            planted = None

            def atomic_replace_then_fail(fd: int, *_args: object, **_kwargs: object) -> object:
                nonlocal planted
                (temporary_name,) = leftovers(subdir)
                planted = subdir / temporary_name
                replacement = subdir / "replacement.bin"
                replacement.write_bytes(b"atomic-foreign")
                replacement.replace(planted)
                os.close(fd)
                raise RuntimeError("fdopen failed after atomic swap")

            with (
                mock.patch.object(atomic_write.os, "fdopen", side_effect=atomic_replace_then_fail),
                self.assertRaisesRegex(RuntimeError, "fdopen failed after atomic swap"),
                open_private_atomic_at(directory_fd, "setup-atomic-swapped.bin"),
            ):
                pass
            assert planted is not None
            self.assertTrue(planted.exists())
            self.assertEqual(planted.read_bytes(), b"atomic-foreign")

        # Failure in os.fstat before staged is set must remove the temporary before
        # closing descriptor, leaving no leaked temp file behind.
        with self.subTest("fstat_failure_cleans_up_temporary_before_closing_descriptor"):
            subdir = self.directory / "fstat_cleanup"
            subdir.mkdir()
            directory_fd = os.open(subdir, os.O_RDONLY | os.O_DIRECTORY)
            self.addCleanup(os.close, directory_fd)
            events: list[str] = []
            real_unlink = os.unlink
            real_close = os.close

            def record_unlink(path: str, **kwargs: object) -> None:
                events.append("unlink")
                real_unlink(path, **kwargs)

            def record_close(fd: int) -> None:
                events.append("close")
                real_close(fd)

            with (
                mock.patch.object(
                    atomic_write.os, "fstat", side_effect=OSError(errno.EIO, "fstat failed")
                ),
                mock.patch.object(atomic_write.os, "unlink", side_effect=record_unlink),
                mock.patch.object(atomic_write.os, "close", side_effect=record_close),
                self.assertRaises(OSError) as ctx,
                open_private_atomic_at(directory_fd, "fstat-fail.bin"),
            ):
                pass
            self.assertEqual(ctx.exception.errno, errno.EIO)
            self.assertEqual(events, ["unlink", "close"])
            self.assertEqual(leftovers(subdir), [])
            self.assertFalse((subdir / "fstat-fail.bin").exists())


if __name__ == "__main__":
    unittest.main()
