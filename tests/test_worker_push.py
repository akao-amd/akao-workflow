"""Worker fork pushes: real scratch Git state, stand-in gh and remote operations."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / 'skills/worker/scripts/safe_push.sh'
GIT = shutil.which('git')
KEY = 'synthetic$credential/with+symbols='

FAKE_GIT = r'''#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys
a=sys.argv[1:]
with open(os.environ['CALL_LOG'], 'a') as f: f.write(json.dumps(a)+'\n')
git=os.environ['REAL_GIT']; pushed=pathlib.Path(os.environ['PUSHED'])
if a[0]=='fetch':
    if os.environ.get('FAIL_FETCH'):
        print('fetch failed '+os.environ['GH_TOKEN'],file=sys.stderr); sys.exit(19)
    if os.environ.get('ROOT_RANGE'): sys.exit(0)
    remote=a[2]
    sys.exit(subprocess.run([git,'update-ref','refs/remotes/'+remote+'/main',os.environ['BASE']]).returncode)
if a[0]=='ls-remote':
    sha=pushed.read_text() if pushed.exists() else os.environ.get('REMOTE_SHA','')
    if sha: print(sha+'\t'+a[-1])
    sys.exit(0)
if a[0]=='push':
    if os.environ.get('FAIL_PUSH'):
        print('remote failure '+os.environ['GH_TOKEN'],file=sys.stderr); sys.exit(17)
    if os.environ.get('RACE'):
        assert '--force-with-lease=refs/heads/topic:' in a
        print('branch appeared after preflight',file=sys.stderr); sys.exit(18)
    sha=subprocess.check_output([git,'rev-parse','topic'],text=True).strip()
    pushed.write_text(sha)
    print('remote diagnostic '+os.environ['GH_TOKEN']); sys.exit(0)
os.execv(git,[git,*a])
'''


class WorkerPushTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='worker-push-test-')
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.repo = self.root / 'repo'
        self.repo.mkdir()
        self.git('init', '-q')
        self.git('config', 'user.name', 'Test Author')
        self.git('config', 'user.email', 'test@example.invalid')
        (self.repo / 'source.txt').write_text('base\n')
        self.git('add', 'source.txt')
        self.git('-c', 'core.hooksPath=/dev/null', 'commit', '-qm', 'base')
        self.base = self.git('rev-parse', 'HEAD').strip()
        self.git('checkout', '-qb', 'topic')
        (self.repo / 'source.txt').write_text('topic\n')
        self.git('add', 'source.txt')
        self.git('-c', 'core.hooksPath=/dev/null', 'commit', '-qm', 'topic')
        self.sha = self.git('rev-parse', 'HEAD').strip()
        bindir = self.root / 'bin'
        bindir.mkdir()
        (bindir / 'git').write_text(FAKE_GIT)
        (bindir / 'git').chmod(0o755)
        (bindir / 'gh').write_text('#!/bin/sh\n[ "$*" = "auth setup-git" ] || exit 2\nprintf "gh noise %s\\n" "$GH_TOKEN"\n')
        (bindir / 'gh').chmod(0o755)
        self.log = self.root / 'calls.jsonl'
        self.env = {**os.environ, 'PATH': str(bindir) + ':' + os.environ['PATH'],
                    'HOME': str(self.root), 'WT': str(self.repo), 'BRANCH': 'topic',
                    'FORK': 'owner/repo', 'MODE': 'new', 'REMOTE': 'test-push',
                    'GH_TOKEN': KEY, 'REAL_GIT': GIT, 'BASE': self.base,
                    'CALL_LOG': str(self.log), 'PUSHED': str(self.root / 'pushed')}

    def git(self, *args):
        return subprocess.check_output([GIT, *args], cwd=self.repo, text=True,
                                       stderr=subprocess.STDOUT)

    def run_script(self, **env):
        p = subprocess.run(['bash', str(SCRIPT)], env={**self.env, **env},
                           capture_output=True, text=True, timeout=20)
        self.assertNotIn(KEY, p.stdout + p.stderr)
        self.assertNotIn(KEY, (self.repo / '.git/config').read_text())
        if self.log.exists():
            self.assertNotIn(KEY, self.log.read_text())
        return p

    def calls(self, command):
        if not self.log.exists(): return []
        return [a for a in map(json.loads, self.log.read_text().splitlines()) if a[0] == command]

    def test_new_push_uses_token_free_remote_masks_output_and_cleans_up(self):
        p = self.run_script()
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        self.assertIn('<masked>', p.stdout)
        self.assertIn('push confirmed: topic ' + self.sha, p.stdout)
        self.assertIn(['remote', 'add', 'test-push', 'https://github.com/owner/repo.git'], self.calls('remote'))
        self.assertEqual(self.git('remote').strip(), '')
        self.assertIn('--force-with-lease=refs/heads/topic:', self.calls('push')[0])

    def test_amend_pins_the_supplied_lease(self):
        p = self.run_script(MODE='amend', LEASE=self.base, REMOTE_SHA=self.base)
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        self.assertIn('--force-with-lease=refs/heads/topic:' + self.base, self.calls('push')[0])

    def test_moved_lease_refuses_push_and_removes_its_remote(self):
        p = self.run_script(MODE='amend', LEASE=self.base, REMOTE_SHA=self.sha)
        self.assertEqual(p.returncode, 3, p.stdout + p.stderr)
        self.assertEqual(self.calls('push'), [])
        self.assertEqual(self.git('remote').strip(), '')

    def test_push_failure_keeps_its_exit_status_and_masks_stderr(self):
        p = self.run_script(FAIL_PUSH='1')
        self.assertEqual(p.returncode, 17, p.stdout + p.stderr)
        self.assertIn('<masked>', p.stdout)
        self.assertEqual(self.git('remote').strip(), '')

    def test_existing_remote_is_preserved_and_invalid_mode_never_pushes(self):
        self.git('remote', 'add', 'test-push', 'https://example.invalid/original.git')
        p = self.run_script()
        self.assertEqual(p.returncode, 2, p.stdout + p.stderr)
        self.assertEqual(self.git('remote', 'get-url', 'test-push').strip(), 'https://example.invalid/original.git')
        p = self.run_script(MODE='typo')
        self.assertEqual(p.returncode, 2)
        self.assertEqual(self.calls('push'), [])

    def test_creation_race_is_guarded_by_an_empty_lease(self):
        p = self.run_script(RACE='1')
        self.assertEqual(p.returncode, 18, p.stdout + p.stderr)
        self.assertEqual(self.git('remote').strip(), '')

    def test_existing_branch_and_unbounded_hook_range_refuse_before_push(self):
        p = self.run_script(REMOTE_SHA=self.base)
        self.assertEqual(p.returncode, 3, p.stdout + p.stderr)
        p = self.run_script(ROOT_RANGE='1')
        self.assertEqual(p.returncode, 5, p.stdout + p.stderr)
        self.assertEqual(self.calls('push'), [])

    def test_fetch_failure_is_masked_and_cleans_the_remote(self):
        p = self.run_script(FAIL_FETCH='1')
        self.assertEqual(p.returncode, 19, p.stdout + p.stderr)
        self.assertIn('<masked>', p.stdout)
        self.assertEqual(self.git('remote').strip(), '')
