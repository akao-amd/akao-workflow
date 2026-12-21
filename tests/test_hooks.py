"""The .githooks rebuild the tools after every git operation that moves HEAD to new commits.

Runs real git in scratch repositories.  The repo's post-merge, post-applypatch and
post-rewrite hooks are used as they are; post-commit is a stand-in that records the HEAD it
would build, so the checks are: the last build is the final HEAD, and nothing builds twice.
"""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DELEGATES = ["post-merge", "post-applypatch", "post-rewrite"]
STAND_IN = '#!/bin/sh\ngit rev-parse HEAD >> "$HOOK_LOG"\n'


class HookTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="akao-hooks-"))
        self.addCleanup(shutil.rmtree, self.tmp)
        self.log = self.tmp / "builds"
        self.env = {
            "PATH": os.environ["PATH"],
            "HOME": str(self.tmp),
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "t",
            "GIT_AUTHOR_EMAIL": "t@example.invalid",
            "GIT_COMMITTER_NAME": "t",
            "GIT_COMMITTER_EMAIL": "t@example.invalid",
            "HOOK_LOG": str(self.log),
        }
        self.up = self.tmp / "up"
        self.git(self.tmp, "init", "-q", "-b", "main", str(self.up))
        self.commit(self.up, "a")
        self.dn = self.tmp / "dn"
        self.git(self.tmp, "clone", "-q", str(self.up), str(self.dn))
        hooks = self.dn / ".githooks"
        hooks.mkdir()
        for name in DELEGATES:
            shutil.copy2(REPO / ".githooks" / name, hooks / name)
        (hooks / "post-commit").write_text(STAND_IN)
        (hooks / "post-commit").chmod(0o755)
        self.git(self.dn, "config", "core.hooksPath", ".githooks")

    def git(self, cwd, *args):
        return subprocess.run(
            ["git", *args], cwd=cwd, env=self.env, check=True, capture_output=True, text=True
        ).stdout.strip()

    def commit(self, repo, name):
        (repo / name).write_text(name + "\n")
        self.git(repo, "add", name)
        self.git(repo, "commit", "-q", "-m", name)

    def builds(self):
        text = self.log.read_text() if self.log.exists() else ""
        self.log.unlink(missing_ok=True)
        return text.split()

    def head(self):
        return self.git(self.dn, "rev-parse", "HEAD")

    def test_delegating_hooks_are_executable(self):
        for name in DELEGATES + ["post-commit"]:
            self.assertTrue(os.access(REPO / ".githooks" / name, os.X_OK), name)

    def test_am_builds_once_after_the_last_patch(self):
        for name in ["p1", "p2", "p3"]:
            self.commit(self.dn, name)
        patches = self.tmp / "patches"
        self.git(self.dn, "format-patch", "-q", "-3", "-o", str(patches))
        self.git(self.dn, "reset", "-q", "--hard", "HEAD~3")
        self.builds()
        self.git(self.dn, "am", "-q", *sorted(map(str, patches.iterdir())))
        self.assertEqual(self.builds(), [self.head()])

    def test_fast_forward_pulls_build(self):
        self.commit(self.up, "b")
        self.git(self.dn, "pull", "-q", "--ff-only")
        self.assertEqual(self.builds(), [self.head()])
        self.commit(self.up, "c")
        self.git(self.dn, "pull", "-q", "--rebase")
        self.assertEqual(self.builds(), [self.head()])

    def test_pull_rebase_over_local_commits_ends_on_the_new_head(self):
        self.commit(self.dn, "local")
        self.builds()
        self.commit(self.up, "b")
        self.git(self.dn, "pull", "-q", "--rebase")
        built = self.builds()
        self.assertTrue(built, "no build after pull --rebase")
        self.assertEqual(built[-1], self.head())

    def test_amend_builds_once(self):
        self.commit(self.dn, "local")
        self.builds()
        self.git(self.dn, "commit", "-q", "--amend", "-m", "local2")
        self.assertEqual(self.builds(), [self.head()])


if __name__ == "__main__":
    unittest.main()
