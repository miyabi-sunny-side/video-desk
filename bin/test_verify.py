#!/usr/bin/env python3
"""Tests of bin/verify: which stages a run takes and when they begin, what a stage reads, and
when the files it read count as the same."""
import importlib.machinery
import importlib.util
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
        self.assertEqual(left_out, {"chrome", "integration", "browser", "e2e"})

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


class Asked(unittest.TestCase):
    def test_the_environment_the_tests_of_a_stage_read_is_part_of_what_it_is_asked(self):
        self.assertNotEqual(verify.asked("integration", {"DESK_TEMPO": "1"}), verify.asked("integration", {}))

    def test_the_rest_of_the_environment_is_not(self):
        self.assertEqual(verify.asked("integration", {"HOME": "/elsewhere"}), verify.asked("integration", {}))
        self.assertEqual(verify.asked("unit-rust", {"DESK_TEMPO": "1"}), verify.asked("unit-rust", {}))


class Workers(unittest.TestCase):
    def test_the_browsers_run_side_by_side_as_far_as_the_free_memory_lets_them(self):
        for free, count in ((0, 1), (3.29, 1), (3.3, 2), (3.99, 2), (4, 4), (60, 4)):
            with self.subTest(free=free):
                self.assertEqual(verify.workers(free), count)

    def test_four_run_while_the_machine_makes_a_video_with_6_to_8_gib_to_spare(self):
        for free in (6, 7.9):
            with self.subTest(free=free):
                self.assertEqual(verify.workers(free), 4)


class Available(unittest.TestCase):
    MEMINFO = "MemTotal:       65536000 kB\nMemFree:         1000000 kB\nMemAvailable:    8388608 kB\n"

    def test_the_free_memory_is_read_in_gib(self):
        self.assertEqual(verify.available(self.MEMINFO), 8.0)

    def test_a_system_that_does_not_tell_it_has_none_to_spare(self):
        self.assertEqual(verify.available("MemTotal:       65536000 kB\n"), 0.0)


class Environment(unittest.TestCase):
    MEMINFO = "MemAvailable:    8388608 kB\n"

    def test_the_browser_tests_are_given_as_many_workers_as_the_memory_lets_them(self):
        self.assertEqual(
            verify.environment("e2e", {"HOME": "/h"}, self.MEMINFO),
            {"HOME": "/h", "NODE_OPTIONS": "--max-semi-space-size=2", "E2E_WORKERS": "4"},
        )

    def test_a_count_that_is_asked_for_is_kept(self):
        self.assertEqual(
            verify.environment("e2e", {"E2E_WORKERS": "1"}, self.MEMINFO),
            {"E2E_WORKERS": "1", "NODE_OPTIONS": "--max-semi-space-size=2"},
        )

    def test_node_options_that_are_set_are_kept_and_the_young_generation_is_added_after_them(self):
        env = verify.environment("e2e", {"NODE_OPTIONS": "--trace-warnings"}, self.MEMINFO)
        self.assertEqual(env["NODE_OPTIONS"], "--trace-warnings --max-semi-space-size=2")

    def test_a_young_generation_that_is_asked_for_is_kept(self):
        for asked in ("--max-semi-space-size=16", "--trace-warnings --max_semi_space_size=16"):
            with self.subTest(asked=asked):
                self.assertEqual(verify.environment("e2e", {"NODE_OPTIONS": asked}, self.MEMINFO)["NODE_OPTIONS"], asked)

    def test_the_other_stages_run_in_the_environment_as_it_is(self):
        for name in ("integration", "unit-client", "check"):
            with self.subTest(name=name):
                self.assertEqual(verify.environment(name, {"HOME": "/h"}, self.MEMINFO), {"HOME": "/h"})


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
        "client/playwright.config.ts": "",
        "client/src/lib/view.ts": "",
        "client/src/pages/page.order.test.ts": "",
        "client/src/testing/desk.ts": "",
        "client/src/testing/samples/info.json": "",
        "client/e2e/desk.spec.ts": "",
        "client/e2e/serve.sh": "",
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
        client = {"format", "check", "unit-client", "build", "integration", "e2e"}
        rust = {"fmt", "clippy", "unit-rust", "integration", "e2e"}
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
            "client/e2e/desk.spec.ts": {"e2e"},
            "client/e2e/serve.sh": {"e2e"},
            "client/playwright.config.ts": {"format", "check", "e2e"},
            "client/package-lock.json": client | {"deps", "design", "browser"},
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


if __name__ == "__main__":
    unittest.main()
