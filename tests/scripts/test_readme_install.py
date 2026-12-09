import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
READMES = ['README.md', 'README.ja.md', 'README.zh.md', 'README.de.md',
           'README.es.md', 'README.fr.md', 'README.it.md']

PROMPT_STEPS = [
    'scripts/install.sh',
    'scripts/install.ps1',
    'PATH',
    'unity-cli --output json setup --launch-editor',
    'unity-cli system ping',
    'unity-cli doctor --output json',
    'Packages/manifest.json',
]

UPDATE_STEPS = [
    'UNITY_CLI_NO_AUTO_UPDATE',
    'UNITY_CLI_VERSION',
    'unity-cli cli install',
    'brew upgrade akiojin/tap/unity-cli',
]

BRIDGE_STEPS = [
    'unity-cli --output json bridge status',
    'mismatch',
    'unity-cli bridge upgrade',
    'custom',
    'unknown',
]

# What an agent does when the user only says "set up akiojin/unity-cli". The
# order and the commands mirror the unity-cli-usage skill's bootstrap flow.
ONE_LINE_REQUEST_STEPS = [
    'scripts/install.sh | sh',
    'scripts/install.ps1 | iex',
    'Packages/manifest.json',
    'unity-cli --output json setup --launch-editor',
    'unity-cli lsp install',
    'unity-cli lsp doctor',
    'unity-cli system ping',
    'unity-cli doctor --output json',
]
USAGE_SKILL = '.claude-plugin/plugins/unity-cli/skills/unity-cli-usage/SKILL.md'

# Heading words that say "install or update" in each README language.
UPDATE_HEADINGS = {
    'README.md': 'update', 'README.ja.md': '更新', 'README.zh.md': '更新',
    'README.de.md': 'aktualisier', 'README.es.md': 'actualiz',
    'README.fr.md': 'a jour', 'README.it.md': 'aggiorna',
}

MANUAL_CONTENT = [
    'scripts/install.sh | sh',
    'scripts/install.ps1 | iex',
    'SHA256SUMS',
    'UNITY_CLI_VERSION',
    'UNITY_CLI_NO_AUTO_UPDATE',
    'brew install akiojin/tap/unity-cli',
    'ORT_DYLIB_PATH',
    'releases',
    'cargo install --path .',
    'unity-cli --output json setup --launch-editor',
    'unity-cli bridge install | upgrade | status',
    'activeInputHandler',
    'openupm add com.akiojin.unity-cli-bridge',
    '?path=UnityCliBridge/Packages/unity-cli-bridge',
    'unity-cli system ping',
    'unity-cli doctor --output json',
    'unity-cli cli doctor',
    'unity-cli cli install',
    'UNITY_CLI_TOOLS_ROOT',
    # Release candidates: install the tag; the bridge comes from the same tag.
    'UNITY_CLI_VERSION=vX.Y.Z-rc.N sh',
    "$env:UNITY_CLI_VERSION = 'vX.Y.Z-rc.N'",
    '?path=UnityCliBridge/Packages/unity-cli-bridge#vX.Y.Z-rc.N',
    'source: git',
]


def getting_started(text):
    """Return the `##` section that holds the Editor compatibility note."""
    sections = re.split(r'^(?=## )', text, flags=re.MULTILINE)
    matches = [s for s in sections if 'docs/editor-compatibility.md' in s]
    assert len(matches) == 1, 'Getting Started section not found'
    return matches[0]


def subsections(section):
    parts = re.split(r'^(?=### )', section, flags=re.MULTILINE)[1:]
    return [(part.splitlines()[0], part) for part in parts]


class ReadmeInstallStructureTest(unittest.TestCase):
    def test_getting_started_has_compat_llm_and_manual_paths(self):
        for name in READMES:
            with self.subTest(readme=name):
                subs = subsections(getting_started((ROOT / name).read_text()))
                self.assertEqual(len(subs), 3, [title for title, _ in subs])
                self.assertIn('docs/editor-compatibility.md', subs[0][1])

    def test_llm_section_has_single_prompt_with_all_steps(self):
        for name in READMES:
            with self.subTest(readme=name):
                llm = subsections(getting_started((ROOT / name).read_text()))[1][1]
                prompts = re.findall(r'^```text\n(.*?)^```', llm,
                                     flags=re.MULTILINE | re.DOTALL)
                self.assertEqual(len(prompts), 1)
                prompt = prompts[0]
                positions = [prompt.find(step) for step in PROMPT_STEPS]
                for step, pos in zip(PROMPT_STEPS, positions):
                    self.assertGreaterEqual(pos, 0, step)
                ordered = [positions[0], positions[3], positions[4], positions[5]]
                self.assertEqual(ordered, sorted(ordered))
                # manifest.json confirmation must come before setup runs
                self.assertLess(positions[6], positions[3])
                self.assertIn('/plugin marketplace add akiojin/unity-cli', llm)
                self.assertIn('.agents/skills/', llm)

    def test_llm_section_starts_with_one_line_request_and_agent_steps(self):
        skill = (ROOT / USAGE_SKILL).read_text(encoding='utf-8')
        for name in READMES:
            with self.subTest(readme=name):
                llm = subsections(getting_started((ROOT / name).read_text(encoding='utf-8')))[1][1]
                intro = llm[:llm.index('```text')]
                # the request itself is a one-line quote naming the repository
                self.assertRegex(intro, r'(?m)^> .*akiojin/unity-cli')
                positions = [intro.find(step) for step in ONE_LINE_REQUEST_STEPS]
                for step, pos in zip(ONE_LINE_REQUEST_STEPS, positions):
                    self.assertGreaterEqual(pos, 0, step)
                # install, then the manifest notice, then setup, LSP and ping
                ordered = [positions[0], positions[2], positions[3], positions[4], positions[6]]
                self.assertEqual(ordered, sorted(ordered))
                self.assertIn('unity-cli-usage', intro)
                self.assertIn('activeInputHandler', intro)
                for step in ONE_LINE_REQUEST_STEPS:
                    self.assertIn(step, skill, f'{step} is not in the unity-cli-usage skill')

    def test_llm_prompt_updates_cli_and_bridge(self):
        for name in READMES:
            with self.subTest(readme=name):
                title, llm = subsections(getting_started((ROOT / name).read_text()))[1]
                self.assertIn(UPDATE_HEADINGS[name], title.lower())
                prompt = re.findall(r'^```text\n(.*?)^```', llm,
                                    flags=re.MULTILINE | re.DOTALL)[0]
                self.assertIn(UPDATE_HEADINGS[name], prompt.splitlines()[0].lower())
                for needle in UPDATE_STEPS + BRIDGE_STEPS:
                    self.assertIn(needle, prompt, needle)
                setup = prompt.find('unity-cli --output json setup --launch-editor')
                ping = prompt.find('unity-cli system ping')
                # CLI update happens before setup; pinned versions are checked first
                self.assertLess(prompt.find('UNITY_CLI_NO_AUTO_UPDATE'),
                                prompt.find('unity-cli cli install'))
                self.assertLess(prompt.find('brew upgrade'), setup)
                # bridge alignment runs between setup and the final ping
                status = prompt.find('unity-cli --output json bridge status')
                upgrade = prompt.find('unity-cli bridge upgrade')
                self.assertTrue(setup < status < upgrade < ping)
                # upgrade asks before touching the manifest
                self.assertIn('Packages/manifest.json', prompt[status:upgrade])
                # the final ping confirms versionCheck is match
                self.assertRegex(prompt[ping:], r'versionCheck\.status[^\n]*match')

    def test_manual_section_keeps_every_install_path(self):
        for name in READMES:
            with self.subTest(readme=name):
                manual = subsections(getting_started((ROOT / name).read_text()))[2][1]
                for needle in MANUAL_CONTENT:
                    self.assertIn(needle, manual, needle)

    def test_unpublished_winget_points_to_powershell_in_every_language(self):
        for name in READMES:
            with self.subTest(readme=name):
                text = (ROOT / name).read_text(encoding='utf-8')
                self.assertNotIn('winget install akiojin.unity-cli', text)
                self.assertNotIn('winget upgrade akiojin.unity-cli', text)
                manual = subsections(getting_started(text))[2][1]
                self.assertIn('#537', manual)
                self.assertIn('PowerShell', manual)
                self.assertRegex(manual, r'winget[^\n]*#537')


if __name__ == '__main__':
    unittest.main()
