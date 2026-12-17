"""Release-candidate workflow contract.

`release-rc.yml` publishes a GitHub prerelease for every push to `develop`.
It duplicates the build jobs of `release.yml` on purpose, so these tests
keep the two in step and keep the RC path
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
CREATE_RC_TAG = ROOT / 'scripts/release/create-rc-tag.sh'
BRIDGE_PACKAGE = 'UnityCliBridge/Packages/unity-cli-bridge/package.json'
BUILD_VERSION_ENV = 'UNITY_CLI_BUILD_VERSION'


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

    def test_only_stable_tag_pushes_publish_releases(self):
        on = triggers(self.release)
        self.assertEqual(on, {'push': {'tags': ['v*', '!v*-rc.*']}})
        runs = '\n'.join(s.get('run', '') for job in self.release['jobs'].values()
                         for s in job['steps'])
        self.assertNotIn('git tag ', runs)
        self.assertNotRegex(runs, r'git push [^\n]*(?:refs/tags|TAG|--tags)')
        self.assertIn('--check-tag', runs)

    def test_version_dispatch_gates_push_and_syncs_main(self):
        workflow = load('version-release.yml')
        self.assertEqual(set(triggers(workflow)), {'workflow_dispatch'})
        inputs = triggers(workflow)['workflow_dispatch']['inputs']
        self.assertEqual(inputs['bump']['options'], ['patch', 'minor', 'major'])
        self.assertEqual(inputs['bump']['type'], 'choice')
        self.assertIs(inputs['perf_gate']['required'], True)
        self.assertEqual(workflow['concurrency'], {'group': 'version-release', 'cancel-in-progress': False})
        jobs = workflow['jobs']
        runs = '\n'.join(s.get('run', '') for s in jobs['version']['steps'])
        self.assertLess(runs.index('PERF_GATE'), runs.index('update-versions.mjs'))
        self.assertLess(runs.index('update-versions.mjs'), runs.index('git push --atomic'))
        self.assertIn('HEAD:refs/heads/develop', runs)
        self.assertEqual(jobs['sync-main']['needs'], 'version')
        sync = '\n'.join(s.get('run', '') for s in jobs['sync-main']['steps'])
        self.assertIn('--base main --head develop', sync)
        self.assertIn('--auto --merge', sync)

    def test_performance_gate_must_contain_non_whitespace(self):
        version = load('version-release.yml')['jobs']['version']
        check = step(version, 'Require performance gate attestation')
        for text, passes in [('', False), ('  \t', False), ('PASS (matrix)', True)]:
            with self.subTest(text=text):
                result = subprocess.run([find_bash(), '-c', check['run']],
                                        env={**os.environ, 'PERF_GATE': text}, capture_output=True)
                self.assertEqual(result.returncode == 0, passes)

    def test_release_push_uses_a_token_that_triggers_both_workflows(self):
        jobs = load('version-release.yml')['jobs']
        version = jobs['version']
        checkout = next(s for s in version['steps'] if s.get('uses', '').startswith('actions/checkout@'))
        self.assertEqual(checkout['with']['ref'], 'develop')
        self.assertEqual(checkout['with']['fetch-depth'], 0)
        self.assertFalse(checkout['with']['persist-credentials'])
        push = step(version, 'Push develop and release tag together')
        self.assertEqual(push['env']['GH_TOKEN'], '${{ secrets.PERSONAL_ACCESS_TOKEN }}')
        self.assertIn('gh auth setup-git', push['run'])
        self.assertIn('refs/tags/$TAG', push['run'])
        self.assertNotIn('--force', push['run'])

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

    def test_binaries_are_built_with_the_rc_version(self):
        # The CLI decides between the OpenUPM pin and the Git URL at its own
        # tag from the version compiled into it.
        self.assertEqual(self.rc['build']['env'],
                         {BUILD_VERSION_ENV: '${{ needs.prepare.outputs.rc_version }}'})
        bridge = (ROOT / 'src/core/bridge.rs').read_text(encoding='utf-8')
        self.assertIn(f'option_env!("{BUILD_VERSION_ENV}")', bridge)
        # A stable release always reports the Cargo.toml version.
        self.assertNotIn(BUILD_VERSION_ENV,
                         (WORKFLOWS / 'release.yml').read_text(encoding='utf-8'))

    def test_tag_is_created_by_the_bridge_version_sync_script(self):
        tag = step(self.rc['publish'], 'Create and push tag')['run']
        self.assertIn('scripts/release/create-rc-tag.sh "${TAG}" "${GITHUB_SHA}"', tag)
        self.assertNotIn('git tag ', tag)
        self.assertIn('git push origin "${TAG}"', tag)

    def test_never_changes_develop_or_its_version_files(self):
        for name, job in self.rc.items():
            runs = '\n'.join(s.get('run', '') for s in job['steps'])
            pushes = re.findall(r'git push[^\n]*', runs)
            self.assertLessEqual(set(pushes), {'git push origin "${TAG}"'}, name)
            for forbidden in ('git commit', 'update-versions', 'cargo set-version'):
                self.assertNotIn(forbidden, runs, name)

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


class CreateRcTagTest(unittest.TestCase):
    """The RC tag tree carries the bridge at the RC version; nothing else moves."""

    PACKAGE = ('{\n  "name": "com.akiojin.unity-cli-bridge",\n  "version": "0.20.0",\n'
               '  "dependencies": {\n    "com.unity.ugui": "1.0.0"\n  }\n}\n')

    def setUp(self):
        self.bash = find_bash()
        self.assertIsNotNone(self.bash, 'bash is required')
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.repo = Path(self.tmp.name)
        self.env = {**os.environ,
                    'GIT_AUTHOR_NAME': 't', 'GIT_AUTHOR_EMAIL': 't@example.invalid',
                    'GIT_COMMITTER_NAME': 't', 'GIT_COMMITTER_EMAIL': 't@example.invalid'}
        self.git('init', '-q', '-b', 'develop')
        self.git('config', 'core.autocrlf', 'false')
        package = self.repo / BRIDGE_PACKAGE
        package.parent.mkdir(parents=True)
        package.write_bytes(self.PACKAGE.encode())
        (self.repo / 'Cargo.toml').write_bytes(b'[package]\nversion = "0.20.0"\n')
        self.git('add', '.')
        self.git('commit', '-q', '-m', 'init')
        self.head = self.git('rev-parse', 'HEAD')

    def git(self, *args):
        return subprocess.run(['git', *args], cwd=self.repo, check=True, capture_output=True,
                              text=True, env=self.env).stdout.strip()

    def create(self, *args):
        return subprocess.run([self.bash, CREATE_RC_TAG.as_posix(), *args], cwd=self.repo,
                              capture_output=True, text=True, env=self.env)

    def test_tag_tree_has_the_bridge_at_the_rc_version(self):
        run = self.create('v0.20.0-rc.3', self.head)
        self.assertEqual(run.returncode, 0, run.stderr)
        tagged = self.git('rev-parse', 'v0.20.0-rc.3^{commit}')
        self.assertEqual(run.stdout.strip(), tagged)
        self.assertEqual(self.git('cat-file', '-t', 'v0.20.0-rc.3'), 'tag')
        self.assertEqual(self.git('show', f'v0.20.0-rc.3:{BRIDGE_PACKAGE}') + '\n',
                         self.PACKAGE.replace('"0.20.0",', '"0.20.0-rc.3",'))
        # One commit on top of the built commit, changing only the bridge version.
        self.assertEqual(self.git('rev-parse', f'{tagged}^'), self.head)
        self.assertEqual(self.git('diff', '--name-only', self.head, tagged), BRIDGE_PACKAGE)

    def test_develop_and_the_working_tree_are_left_alone(self):
        run = self.create('v0.20.0-rc.1', self.head)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(self.git('rev-parse', 'develop'), self.head)
        self.assertEqual(self.git('rev-parse', 'HEAD'), self.head)
        self.assertEqual(self.git('status', '--porcelain'), '')
        self.assertEqual((self.repo / BRIDGE_PACKAGE).read_bytes(), self.PACKAGE.encode())

    def test_refuses_an_existing_tag_and_bad_arguments(self):
        self.assertEqual(self.create('v0.20.0-rc.1', self.head).returncode, 0)
        again = self.create('v0.20.0-rc.1', self.head)
        self.assertNotEqual(again.returncode, 0)
        self.assertIn('already exists', again.stderr)
        for args in ((), ('v0.20.0', self.head), ('0.20.0-rc.1', self.head),
                     ('v0.20.0-rc.2',), ('v0.20.0-rc.2', 'no-such-commit')):
            with self.subTest(args=args):
                self.assertNotEqual(self.create(*args).returncode, 0)
        self.assertEqual(self.git('tag', '--list'), 'v0.20.0-rc.1')

    def test_real_bridge_package_has_a_single_version_key(self):
        text = (ROOT / BRIDGE_PACKAGE).read_text(encoding='utf-8')
        self.assertEqual(len(re.findall(r'"version"\s*:', text)), 1)


if __name__ == '__main__':
    unittest.main()
