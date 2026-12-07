"""Release-candidate workflow contract.

`release-rc.yml` publishes a GitHub prerelease for every push to `develop`.
It duplicates the build jobs of `release.yml` on purpose (the stable release
flow stays untouched), so these tests keep the two in step and keep the RC path
away from everything that only a stable release may do.
"""

import os
import re
import shutil
import subprocess
import tempfile
import tomllib
import unittest
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / '.github/workflows'
NEXT_RC_TAG = ROOT / 'scripts/release/next-rc-tag.sh'


def load(name):
    return yaml.safe_load((WORKFLOWS / name).read_text(encoding='utf-8'))


def triggers(workflow):
    # PyYAML reads the bare key `on` as the boolean True.
    return workflow.get('on', workflow.get(True))


def step(job, name):
    return next(s for s in job['steps'] if s.get('name') == name)


def without_checkout(job):
    return [s for s in job['steps'] if not str(s.get('uses', '')).startswith('actions/checkout@')]


def find_bash():
    if os.name != 'nt':
        return shutil.which('bash')
    git = shutil.which('git')
    candidates = []
    if git:
        root = Path(git).resolve().parents[1]
        candidates += [root / 'bin' / 'bash.exe', root / 'usr' / 'bin' / 'bash.exe']
    candidates.append(Path(os.environ.get('ProgramFiles', 'C:/Program Files')) / 'Git/bin/bash.exe')
    return next((str(c) for c in candidates if c.exists()), None)


class RcWorkflowTriggerTest(unittest.TestCase):
    def setUp(self):
        self.rc = load('release-rc.yml')
        self.release = load('release.yml')

    def test_runs_on_develop_pushes_only(self):
        on = triggers(self.rc)
        self.assertEqual(on['push']['branches'], ['develop'])
        self.assertNotIn('paths', on['push'])
        self.assertNotIn('tags', on['push'])
        self.assertLessEqual(set(on), {'push', 'workflow_dispatch'})
        # A manual run from another branch must not publish an RC.
        self.assertIn("github.ref == 'refs/heads/develop'", self.rc['jobs']['prepare']['if'])

    def test_stable_release_triggers_are_untouched(self):
        on = triggers(self.release)
        self.assertEqual(on['push']['branches'], ['main'])
        self.assertEqual(set(on), {'push', 'workflow_dispatch'})

    def test_is_a_separate_workflow_from_release(self):
        # published-install.yml runs after the workflow named `Release`; an RC
        # must not start it.
        self.assertEqual(self.release['name'], 'Release')
        self.assertNotEqual(self.rc['name'], 'Release')
        published = triggers(load('published-install.yml'))
        self.assertNotIn(self.rc['name'], published['workflow_run']['workflows'])

    def test_runs_are_serialized_and_never_cancelled_mid_publish(self):
        concurrency = self.rc['concurrency']
        self.assertTrue(concurrency['group'])
        self.assertIs(concurrency['cancel-in-progress'], False)

    def test_only_the_publish_job_can_write(self):
        self.assertEqual(self.rc['permissions'], {'contents': 'read'})
        writers = [name for name, job in self.rc['jobs'].items()
                   if job.get('permissions', {}).get('contents') == 'write']
        self.assertEqual(writers, ['publish'])


class RcWorkflowParityTest(unittest.TestCase):
    """The RC builds exactly what the stable release builds."""

    def setUp(self):
        self.rc = load('release-rc.yml')['jobs']
        self.release = load('release.yml')['jobs']

    def test_build_jobs_match_release(self):
        for job in ('build', 'build-lsp'):
            with self.subTest(job=job):
                self.assertEqual(self.rc[job]['strategy'], self.release[job]['strategy'])
                self.assertEqual(self.rc[job]['runs-on'], self.release[job]['runs-on'])
                self.assertEqual(without_checkout(self.rc[job]), without_checkout(self.release[job]))

    def test_asset_staging_matches_release(self):
        for name in ('Generate managed binary manifests', 'Stage release assets and SHA256SUMS'):
            with self.subTest(step=name):
                self.assertEqual(step(self.rc['publish'], name)['run'],
                                 step(self.release['upload-release'], name)['run'])

    def test_every_job_builds_the_pushed_commit(self):
        for name, job in self.rc.items():
            for s in job['steps']:
                if str(s.get('uses', '')).startswith('actions/checkout@'):
                    with self.subTest(job=name):
                        self.assertEqual(s.get('with', {}).get('ref', '${{ github.sha }}'),
                                         '${{ github.sha }}')

    def test_skill_contract_lint_gates_the_rc(self):
        runs = '\n'.join(s.get('run', '') for s in self.rc['prepare']['steps'])
        self.assertIn('skills lint --severity error', runs)
        for job in ('build', 'build-lsp'):
            self.assertIn('prepare', self.rc[job]['needs'])


class RcWorkflowPublishTest(unittest.TestCase):
    def setUp(self):
        self.text = (WORKFLOWS / 'release-rc.yml').read_text(encoding='utf-8')
        self.rc = load('release-rc.yml')['jobs']

    def test_publishes_a_prerelease_that_is_never_latest(self):
        create = step(self.rc['publish'], 'Publish GitHub prerelease')['run']
        self.assertIn('gh release create', create)
        self.assertIn('--prerelease', create)
        self.assertIn('--latest=false', create)
        self.assertIn('--verify-tag', create)
        self.assertIn('release-assets/*', create)

    def test_tag_is_pushed_only_after_every_build_succeeded(self):
        self.assertEqual(set(self.rc['publish']['needs']), {'prepare', 'build', 'build-lsp'})
        for name, job in self.rc.items():
            if name == 'publish':
                continue
            runs = '\n'.join(s.get('run', '') for s in job['steps'])
            self.assertNotIn('git push', runs, name)
            self.assertNotIn('gh release', runs, name)

    def test_tag_comes_from_cargo_version_and_the_numbering_script(self):
        runs = '\n'.join(s.get('run', '') for s in self.rc['prepare']['steps'])
        self.assertIn("grep '^version' Cargo.toml", runs)
        self.assertIn('scripts/release/next-rc-tag.sh', runs)

    def test_never_touches_stable_distribution_channels(self):
        for forbidden in ('cargo publish', 'CARGO_REGISTRY_TOKEN', 'HOMEBREW_TAP_TOKEN',
                          'WINGET_TOKEN', 'winget-releaser', 'homebrew-tap',
                          'softprops/action-gh-release'):
            self.assertNotIn(forbidden, self.text)


class StableReleaseIgnoresRcTagsTest(unittest.TestCase):
    """RC tags sit on develop history, so stable tooling must skip them."""

    def test_git_cliff_ignores_rc_tags(self):
        cliff = tomllib.loads((ROOT / 'cliff.toml').read_text(encoding='utf-8'))
        # `ignore_tags` does not move the `--latest` range in git-cliff 2.12;
        # `tag_pattern` (a regex) does, so the stable release notes need it.
        self.assertIn('tag_pattern', cliff['git'], 'cliff.toml must set [git] tag_pattern')
        pattern = re.compile(cliff['git']['tag_pattern'])
        self.assertTrue(pattern.search('v0.20.0'))
        self.assertTrue(pattern.search('v10.2.33'))
        self.assertFalse(pattern.search('v0.20.0-rc.1'))
        self.assertFalse(pattern.search('v1.2.3-rc.12'))

    def test_release_command_previous_tag_skips_rc_tags(self):
        text = (ROOT / '.claude/commands/release.md').read_text(encoding='utf-8')
        line = next(l for l in text.splitlines() if l.startswith('PREV_TAG=$('))
        self.assertIn("grep -v -- '-rc\\.'", line)


class NextRcTagTest(unittest.TestCase):
    def setUp(self):
        self.bash = find_bash()
        self.assertIsNotNone(self.bash, 'bash is required')
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.repo = self.tmp.name
        self.git('init', '-q')
        self.git('-c', 'user.name=t', '-c', 'user.email=t@example.invalid',
                 'commit', '-q', '--allow-empty', '-m', 'init')

    def git(self, *args):
        subprocess.run(['git', *args], cwd=self.repo, check=True, capture_output=True)

    def next_tag(self, version):
        return subprocess.run([self.bash, NEXT_RC_TAG.as_posix(), version], cwd=self.repo,
                              capture_output=True, text=True)

    def test_first_candidate_is_rc_1(self):
        self.git('tag', 'v0.20.0')
        self.git('tag', 'v0.19.0-rc.4')
        run = self.next_tag('0.20.0')
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(run.stdout.strip(), 'v0.20.0-rc.1')

    def test_number_follows_the_highest_existing_candidate_numerically(self):
        for tag in ('v0.20.0-rc.1', 'v0.20.0-rc.2', 'v0.20.0-rc.10', 'v0.20.0-rc.9',
                    'v0.20.0-rc.x', 'v0.20.0-rc.3-hotfix', 'v0.20.00-rc.50', 'v10.20.0-rc.70'):
            self.git('tag', tag)
        run = self.next_tag('0.20.0')
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(run.stdout.strip(), 'v0.20.0-rc.11')

    def test_gaps_are_not_reused(self):
        self.git('tag', 'v1.0.0-rc.5')
        self.assertEqual(self.next_tag('1.0.0').stdout.strip(), 'v1.0.0-rc.6')

    def test_rejects_a_version_that_is_not_plain_semver(self):
        for version in ('', 'v0.20.0', '0.20', '0.20.0-rc.1', '0.20.*'):
            with self.subTest(version=version):
                run = self.next_tag(version)
                self.assertNotEqual(run.returncode, 0)
                self.assertEqual(run.stdout, '')


if __name__ == '__main__':
    unittest.main()
