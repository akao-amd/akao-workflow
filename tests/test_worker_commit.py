"""Pre-commit exhaustion must fail; settling rewrites preserve the original commit."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / 'skills/worker/scripts/commit_safely.sh'
GIT = shutil.which('git')
HOOK = '''#!/usr/bin/env python3
import os,pathlib,sys
if sys.argv[1:2] != ['run']: sys.exit(0)
p=pathlib.Path(os.environ['PASS_COUNT'])
n=int(p.read_text())+1 if p.exists() else 1
p.write_text(str(n))
mode=os.environ['HOOK_MODE']
if mode=='always' or (mode=='settle' and n<=2):
    f=pathlib.Path('source.py');f.write_text(f.read_text()+'# rewrite '+str(n)+'\\n');sys.exit(1)
sys.exit(1 if mode=='lint' else 0)
'''


class WorkerCommitTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='worker-commit-test-')
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.repo = self.root / 'repo'
        self.repo.mkdir()
        self.git('init', '-q')
        self.git('config', 'user.name', 'Test Author')
        self.git('config', 'user.email', 'test@example.invalid')
        self.source = self.repo / 'source.py'
        self.source.write_text('base\n')
        self.git('add', 'source.py')
        self.git('-c', 'core.hooksPath=/dev/null', 'commit', '-qm', 'base')
        self.git('update-ref', 'refs/remotes/origin/main', self.git('rev-parse', 'HEAD').strip())
        self.source.write_text('topic\n')
        self.git('add', 'source.py')
        self.git('-c', 'core.hooksPath=/dev/null', 'commit', '-qm', 'topic')
        self.start = self.git('rev-parse', 'HEAD').strip()
        bindir = self.root / 'bin'
        bindir.mkdir()
        (bindir / 'pre-commit').write_text(HOOK)
        (bindir / 'pre-commit').chmod(0o755)
        (bindir / 'python').write_text('#!/bin/sh\nexit 0\n')
        (bindir / 'python').chmod(0o755)
        self.count = self.root / 'count'
        self.env = {**os.environ, 'PATH': str(bindir)+':'+os.environ['PATH'],
                    'WT': str(self.repo), 'PASS_COUNT': str(self.count)}

    def git(self, *args):
        return subprocess.check_output([GIT, *args], cwd=self.repo, text=True,
                                       stderr=subprocess.STDOUT)

    def run_script(self, mode):
        return subprocess.run(['bash', str(SCRIPT)], capture_output=True, text=True,
                              env={**self.env, 'HOOK_MODE': mode}, timeout=20)

    def test_four_rewriting_passes_fail_even_when_the_amended_tree_is_clean(self):
        p = self.run_script('always')
        self.assertEqual(p.returncode, 4, p.stdout + p.stderr)
        self.assertEqual(self.count.read_text(), '4')
        self.assertEqual(self.git('status', '--porcelain').strip(), '')
        self.assertNotEqual(self.git('rev-parse', 'HEAD').strip(), self.start)
        self.assertIn('without a clean pass', p.stdout)

    def test_rewrites_that_settle_reach_a_clean_pass_without_a_new_commit_message(self):
        p = self.run_script('settle')
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        self.assertEqual(self.count.read_text(), '3')
        self.assertEqual(self.git('log', '-1', '--format=%s').strip(), 'topic')
        self.assertEqual(self.git('log', '-1', '--format=%ae').strip(), 'test@example.invalid')
        self.assertEqual(self.git('status', '--porcelain').strip(), '')

    def test_lint_failure_without_rewrites_still_fails_immediately(self):
        p = self.run_script('lint')
        self.assertEqual(p.returncode, 4, p.stdout + p.stderr)
        self.assertEqual(self.count.read_text(), '1')
        self.assertEqual(self.git('rev-parse', 'HEAD').strip(), self.start)
