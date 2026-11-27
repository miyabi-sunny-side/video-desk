#!/usr/bin/env python3
"""Tests of bin/verify: which stages a run takes and when they begin, what a stage reads, and
when the files it read count as the same."""
import importlib.machinery
import importlib.util
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

LOADER = importlib.machinery.SourceFileLoader("verify", str(Path(__file__).resolve().parent / "verify"))
verify = importlib.util.module_from_spec(importlib.util.spec_from_loader("verify", LOADER))
LOADER.exec_module(verify)

CARGO_TOML = """[package]
name = "video-desk"
version = "{own}"
edition = "2024"
rust-version = "{rust}"

[dependencies]
axum = {{ version = "{dep}" }}

[dependencies.extra]
version = "{dep}"
"""

CARGO_LOCK = """[[package]]
name = "axum"
version = "{dep}"

[[package]]
name = "video-desk"
version = "{own}"
dependencies = [
 "axum",
]
"""


def toml(own="0.1.28", rust="1.96", dep="0.8.9"):
    return CARGO_TOML.format(own=own, rust=rust, dep=dep)


def lock(own="0.1.28", dep="0.8.9"):
    return CARGO_LOCK.format(own=own, dep=dep)


class Chosen(unittest.TestCase):
    def test_quick_leaves_out_what_needs_the_binary_or_a_browser(self):
        left_out = set(verify.STAGES) - set(verify.chosen(verify.STAGES, quick=True))
        self.assertEqual(left_out, {"chrome", "integration"})

    def test_the_whole_run_takes_every_stage_in_the_order_listed(self):
        self.assertEqual(verify.chosen(verify.STAGES, quick=False), list(verify.STAGES))


class Ready(unittest.TestCase):
    STAGES = {
        "first": (["a"], [], [], True),
        "second": (["b"], ["first"], [], True),
        "last": (["c"], ["first", "second"], [], True),
    }
    ALL = ["first", "second", "last"]

    def test_a_stage_begins_once_what_it_waits_for_has_passed(self):
        self.assertEqual(verify.ready(self.STAGES, self.ALL, set(), set()), ["first"])
        self.assertEqual(verify.ready(self.STAGES, self.ALL, {"first"}, {"first"}), ["second"])
        self.assertEqual(verify.ready(self.STAGES, self.ALL, {"first", "second"}, {"first", "second"}), ["last"])

    def test_a_begun_stage_is_not_begun_again(self):
        self.assertEqual(verify.ready(self.STAGES, self.ALL, set(), {"first"}), [])

    def test_a_stage_that_waits_for_a_failed_one_does_not_begin(self):
        # "second" ended without passing: it has begun, and is not among those that passed
        self.assertEqual(verify.ready(self.STAGES, self.ALL, {"first"}, {"first", "second"}), [])

    def test_a_stage_the_run_does_not_take_is_not_waited_for(self):
        self.assertEqual(verify.ready(self.STAGES, ["second", "last"], set(), set()), ["second"])

    def test_the_rust_tests_wait_for_the_browser_the_page_tests_drive(self):
        names = verify.chosen(verify.STAGES, quick=False)
        compiled = {"deps", "build", "compile"}
        self.assertNotIn("integration", verify.ready(verify.STAGES, names, compiled, compiled))
        fetched = compiled | {"chrome"}
        self.assertIn("integration", verify.ready(verify.STAGES, names, fetched, fetched))


class Command(unittest.TestCase):
    def test_compile_builds_the_tests_when_a_stage_that_runs_them_is_due(self):
        for due in ("clippy", "unit-rust", "integration"):
            with self.subTest(due=due):
                self.assertEqual(verify.command("compile", lambda name: name == due), verify.STAGES["compile"][0])

    def test_compile_checks_only_the_lock_file_when_none_of_them_is_due(self):
        self.assertEqual(verify.command("compile", lambda name: False), verify.LIGHT["compile"])

    def test_another_stage_runs_its_command_whatever_is_due(self):
        self.assertEqual(verify.command("integration", lambda name: False), verify.STAGES["integration"][0])


class Asked(unittest.TestCase):
    def test_the_environment_the_tests_of_a_stage_read_is_part_of_what_it_is_asked(self):
        self.assertNotEqual(verify.asked("integration", {"DESK_TEMPO": "1"}), verify.asked("integration", {}))

    def test_the_rest_of_the_environment_is_not(self):
        self.assertEqual(verify.asked("integration", {"HOME": "/elsewhere"}), verify.asked("integration", {}))
        self.assertEqual(verify.asked("unit-rust", {"DESK_TEMPO": "1"}), verify.asked("unit-rust", {}))


class Digest(unittest.TestCase):
    FILES = [("a.ts", "1111"), ("b.ts", "2222")]

    def test_the_order_of_the_files_does_not_change_it(self):
        self.assertEqual(verify.digest(["npm", "test"], self.FILES), verify.digest(["npm", "test"], self.FILES[::-1]))

    def test_the_content_of_a_file_changes_it(self):
        changed = [("a.ts", "1111"), ("b.ts", "3333")]
        self.assertNotEqual(verify.digest(["npm", "test"], self.FILES), verify.digest(["npm", "test"], changed))

    def test_the_name_of_a_file_changes_it(self):
        moved = [("a.ts", "1111"), ("c.ts", "2222")]
        self.assertNotEqual(verify.digest(["npm", "test"], self.FILES), verify.digest(["npm", "test"], moved))

    def test_the_command_changes_it(self):
        self.assertNotEqual(verify.digest(["npm", "test"], self.FILES), verify.digest(["npm", "run", "check"], self.FILES))
        self.assertNotEqual(verify.digest(["a", "bc"], self.FILES), verify.digest(["ab", "c"], self.FILES))


class Unversioned(unittest.TestCase):
    def test_the_version_of_the_package_itself_is_left_out_of_cargo_toml(self):
        self.assertEqual(
            verify.unversioned("Cargo.toml", toml(own="0.1.28")),
            verify.unversioned("Cargo.toml", toml(own="0.1.29")),
        )

    def test_other_versions_in_cargo_toml_are_kept(self):
        for other in ({"dep": "0.9.0"}, {"rust": "1.97"}):
            with self.subTest(other=other):
                self.assertNotEqual(
                    verify.unversioned("Cargo.toml", toml()), verify.unversioned("Cargo.toml", toml(**other))
                )

    def test_the_version_of_the_package_itself_is_left_out_of_cargo_lock(self):
        self.assertEqual(
            verify.unversioned("Cargo.lock", lock(own="0.1.28")),
            verify.unversioned("Cargo.lock", lock(own="0.1.29")),
        )

    def test_the_versions_of_dependencies_in_cargo_lock_are_kept(self):
        self.assertNotEqual(verify.unversioned("Cargo.lock", lock()), verify.unversioned("Cargo.lock", lock(dep="0.9.0")))

    def test_another_file_is_kept_whole(self):
        self.assertEqual(verify.unversioned("client/package.json", toml()), toml())


class Read(unittest.TestCase):
    """What each stage reads, in a repository laid out like this one."""

    FILES = {
        ".gitignore": "/target/\n/client/node_modules/\n/client/dist/\n/client/.svelte-check/\n",
        "README.md": "",
        "DESIGN.md": "",
        "Cargo.toml": toml(),
        "Cargo.lock": lock(),
        "build.rs": "",
        "clippy.toml": "",
        "rust-toolchain.toml": "",
        "bin/verify": "",
        "bin/browser": "",
        "bin/test_browser.py": "",
        "src/job.rs": "",
        "tests/desk.rs": "",
        "tests/support/fakes.py": "",
        "tests/support/page.js": "",
        "client/package.json": "",
        "client/package-lock.json": "",
        "client/tsconfig.json": "",
        "client/vitest.config.ts": "",
        "client/src/lib/view.ts": "",
        "client/src/pages/page.order.test.ts": "",
        "client/src/testing/desk.ts": "",
        "client/src/testing/samples/info.json": "",
        "client/.svelte-check/cache": "",
        "client/dist/index.html": "",
        "target/verify/build.ok": "",
    }

    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        for path, text in self.FILES.items():
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            (self.root / path).write_text(text)

    def readers(self, path):
        return {
            name
            for name, (_, _, specs, _) in verify.STAGES.items()
            if specs is not None and path in dict(verify.read(specs, root=self.root))
        }

    def test_each_file_is_read_by_the_stages_that_depend_on_it(self):
        client = {"format", "check", "unit-client", "build", "integration"}
        rust = {"fmt", "clippy", "unit-rust", "integration"}
        expected = {
            "README.md": set(),
            "DESIGN.md": {"design"},
            "bin/verify": {"self"},
            # the version of the browser the page tests (integration) drive
            "bin/browser": {"self", "chrome", "integration"},
            "bin/test_browser.py": {"self"},
            "client/src/lib/view.ts": client,
            # the page's tests and the stand-in for the desk they run on
            "client/src/pages/page.order.test.ts": client,
            "client/src/testing/desk.ts": client,
            # a sample of the desk's answers: the page's tests answer with it, and the Rust
            # tests (integration) compare the desk with it
            "client/src/testing/samples/info.json": client,
            "client/tsconfig.json": client,
            # the settings of the page's tools: the formatter and the type check read them too
            "client/vitest.config.ts": client,
            "client/package-lock.json": client | {"deps", "design"},
            "src/job.rs": rust,
            "tests/desk.rs": rust,
            "tests/support/fakes.py": rust,
            "tests/support/page.js": rust,
            "build.rs": rust,
            "Cargo.lock": rust,
            "Cargo.toml": client | rust,
            "client/.svelte-check/cache": set(),
            "client/dist/index.html": set(),
            "target/verify/build.ok": set(),
        }
        for path, stages in expected.items():
            with self.subTest(path=path):
                self.assertEqual(self.readers(path), stages)

    def test_a_tracked_file_that_was_removed_is_read_as_gone(self):
        subprocess.run(["git", "add", "src/job.rs"], cwd=self.root, check=True)
        (self.root / "src/job.rs").unlink()
        self.assertEqual(dict(verify.read(["src"], root=self.root))["src/job.rs"], "gone")

    def test_a_change_of_the_own_version_is_read_only_where_it_is_versioned(self):
        before = (verify.read(["Cargo.toml", "Cargo.lock"], True, self.root), verify.read(["Cargo.toml", "Cargo.lock"], False, self.root))
        (self.root / "Cargo.toml").write_text(toml(own="0.1.29"))
        (self.root / "Cargo.lock").write_text(lock(own="0.1.29"))
        self.assertNotEqual(verify.read(["Cargo.toml", "Cargo.lock"], True, self.root), before[0])
        self.assertEqual(verify.read(["Cargo.toml", "Cargo.lock"], False, self.root), before[1])


class Remembered(unittest.TestCase):
    """Where a pass is remembered: two checkouts (worktrees) of one repository."""

    def setUp(self):
        top = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.first, self.second = top / "first", top / "second"
        files = {"Cargo.toml": toml(), "src/job.rs": "fn job() {}\n", "client/src/lib/view.ts": "", "client/package-lock.json": ""}
        for path, text in files.items():
            (self.first / path).parent.mkdir(parents=True, exist_ok=True)
            (self.first / path).write_text(text)
        git = ["git", "-c", "user.name=t", "-c", "user.email=t@t"]
        subprocess.run(["git", "init", "-q"], cwd=self.first, check=True)
        subprocess.run(["git", "add", "."], cwd=self.first, check=True)
        subprocess.run(git + ["commit", "-q", "-m", "files"], cwd=self.first, check=True)
        subprocess.run(["git", "worktree", "add", "-q", "--detach", str(self.second)], cwd=self.first, check=True)

    def now(self, name, root):
        return verify.digest(verify.asked(name, {}), verify.read(verify.STAGES[name][2], name in verify.VERSIONED, root))

    def test_a_pass_in_one_checkout_counts_in_another_on_the_same_files(self):
        verify.remember("fmt", self.now("fmt", self.first), self.first)
        self.assertTrue(verify.remembered("fmt", self.now("fmt", self.second), self.second))

    def test_it_does_not_count_where_a_file_differs_by_one_byte(self):
        verify.remember("fmt", self.now("fmt", self.first), self.first)
        (self.second / "src/job.rs").write_text("fn job() {}\n\n")
        self.assertFalse(verify.remembered("fmt", self.now("fmt", self.second), self.second))

    def test_a_stage_that_makes_something_in_the_checkout_counts_only_where_it_passed(self):
        for name, made in verify.MAKES.items():
            with self.subTest(name=name):
                for root in (self.first, self.second):
                    (root / made).parent.mkdir(parents=True, exist_ok=True)
                    (root / made).write_text("")
                verify.remember(name, self.now(name, self.first), self.first)
                self.assertTrue(verify.remembered(name, self.now(name, self.first), self.first))
                self.assertFalse(verify.remembered(name, self.now(name, self.second), self.second))
                # and only while what it made is there
                (self.first / made).unlink()
                self.assertFalse(verify.remembered(name, self.now(name, self.first), self.first))

    def test_a_pass_forgotten_in_one_checkout_no_longer_counts_in_the_other(self):
        verify.remember("fmt", self.now("fmt", self.first), self.first)
        verify.forget("fmt", self.now("fmt", self.second), self.second)
        self.assertFalse(verify.remembered("fmt", self.now("fmt", self.first), self.first))

    def test_the_oldest_passes_beyond_those_kept_are_let_go(self):
        passes = [f"{n:064x}" for n in range(verify.KEEP + 1)]
        for n, now in enumerate(passes):
            verify.remember("fmt", now, self.first)
            os.utime(verify.shared(self.first) / "fmt" / now, (n, n))
        self.assertFalse(verify.remembered("fmt", passes[0], self.second))
        self.assertTrue(all(verify.remembered("fmt", now, self.second) for now in passes[1:]))


if __name__ == "__main__":
    unittest.main()
