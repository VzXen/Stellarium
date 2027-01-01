"""Offline regression checks; no Telegram requests or credentials required.

Run: python3 -m unittest discover -s .github/scripts -p 'test_telegram_caption.py'
"""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

import telegram_caption as captions

SCRIPTS = Path(__file__).resolve().parent


class CaptionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='telegram-caption-')
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo = self.root / 'repo'
        self.repo.mkdir()
        self.git('init', '-q')
        self.git('config', 'user.email', 'test@example.invalid')
        self.git('config', 'user.name', 'Caption Test')
        self.git('config', 'commit.gpgsign', 'false')
        self.git('config', 'core.autocrlf', 'false')
        (self.repo / 'changelog.md').write_text('## Old release\n- OLD DOCTOR BULLET\n', encoding='utf-8')
        (self.repo / 'stellarium-rust').mkdir()
        (self.repo / 'stellarium-rust/changelog.md').write_text('## Old app\n- OLD APP BULLET\n', encoding='utf-8')
        self.base = self.commit('Initial release')
        self.env = {'TITLE': 'Stellarium App', 'VERSION': '42', 'GITHUB_REPOSITORY': 'owner/repo',
                    'RUN_URL': 'https://github.com/owner/repo/actions/runs/42'}

    def git(self, *args):
        return subprocess.check_output(['git', '-C', str(self.repo), *args], encoding='utf-8', stderr=subprocess.PIPE).strip()

    def commit(self, message):
        self.git('add', '.')
        self.git('commit', '--allow-empty', '-q', '-m', message)
        return self.git('rev-parse', 'HEAD')

    def render(self, before, after, subdir=False):
        workspace = self.repo / 'stellarium-rust' if subdir else self.repo
        return captions.caption(workspace, {'before': before, 'after': after}, self.env)

    def test_three_pushes_without_changelog_edits_describe_their_own_commits(self):
        before = self.base
        results = []
        messages = ['Consolidate neutral theme roles', 'Fix residual text scaling', 'Remove seeded app library']
        for message in messages:
            after = self.commit(message)
            result = self.render(before, after, subdir=True)
            self.assertIn(message, result)
            self.assertNotIn('OLD', result)
            self.assertEqual(result.count('<b>Changelog</b>'), 1)
            for prior in messages[:len(results)]:
                self.assertNotIn(prior, result)
            results.append(result)
            before = after
        self.assertEqual(len(set(results)), 3)

    def test_push_includes_all_commits_and_authored_details(self):
        self.commit('Fix app loading\n\n- Start with an empty library.\n- Retain configured profiles.\n\nSigned-off-by: Private Person <test@example.invalid>')
        after = self.commit('Refine panel motion')
        result = self.render(self.base, after)
        self.assertIn('Start with an empty library.', result)
        self.assertIn('Retain configured profiles.', result)
        self.assertIn('Refine panel motion', result)
        self.assertNotIn('Signed-off-by', result)
        self.assertNotIn('Initial release', result)
        self.assertNotIn('/compare/', result)

    def test_separate_commit_description_remains_below_push_summary(self):
        self.commit('Earlier pushed change')
        message = 'Refine panels <safely> & keep focus\n\nPreserve keyboard focus and reduce motion.'
        head = self.commit(message)
        result = self.render(self.base, head)
        top, bottom = result.split('\n\n<pre>', 1)
        self.assertIn('Earlier pushed change', top)
        self.assertIn('Preserve keyboard focus and reduce motion.', top)
        self.assertEqual(bottom.split('</pre>', 1)[0], captions.escape(message.splitlines()[0]))
        self.assertNotIn('Earlier pushed change', bottom)
        self.assertLess(result.index('</pre>'), result.index('>Commit</a>'))

    def test_long_push_retains_bottom_commit_description_within_limit(self):
        for number in range(9):
            head = self.commit(f'Change {number}: adjust panels and retain accessibility')
        result = self.render(self.base, head)
        self.assertIn('<pre>Change 8: adjust panels and retain accessibility</pre>', result)
        self.assertIn('more changes', result)
        self.assertIn('Workflow run', result)
        self.assertLessEqual(captions.units(result), 1000)

    def test_top_changelog_uses_authored_change_bullets_and_preserves_old_layout(self):
        message = ('Preserve Telegram post format\n\nChangelog:\n'
                   '- Keep the lower commit description in its own block.\n'
                   '- Use this push change summaries for the upper bullets.')
        head = self.commit(message)
        result = self.render(self.base, head)
        top, bottom = result.split('\n\n<pre>', 1)
        self.assertIn('<b>Changelog</b>\n- Keep the lower commit description', top)
        self.assertIn('\n- Use this push change summaries', top)
        self.assertNotIn('Preserve Telegram post format', top)
        self.assertTrue(bottom.startswith('Preserve Telegram post format'))
        self.assertNotIn('All changes', bottom)
        self.assertIn('>Commit</a>', bottom)
        self.assertIn('>Workflow run</a>', bottom)

    def test_even_new_release_changelog_is_not_used(self):
        (self.repo / 'changelog.md').write_text('## New release\n- UNRELATED RELEASE TEXT\n', encoding='utf-8')
        after = self.commit('Correct Telegram push summaries')
        result = self.render(self.base, after)
        self.assertIn('Correct Telegram push summaries', result)
        self.assertNotIn('UNRELATED', result)

    def test_manual_run_uses_selected_commit_not_newer_checkout(self):
        head = self.commit('Manual build target')
        self.commit('Later unrelated change')
        result = captions.caption(self.repo, {}, {**self.env, 'GITHUB_SHA': head})
        self.assertIn('Manual build target', result)
        self.assertNotIn('Later unrelated', result)
        self.assertIn('<b>Changelog</b>', result)

    def test_push_range_wins_over_environment_sha(self):
        head = self.commit('Pushed content')
        result = captions.caption(self.repo, {'before': self.base, 'after': head}, {**self.env, 'GITHUB_SHA': self.base})
        self.assertIn('Pushed content', result)
        self.assertIn('/commit/' + head, result)

    def test_pull_request_uses_base_and_head(self):
        head = self.commit('PR changes')
        result = captions.caption(self.repo, {'pull_request': {'base': {'sha': self.base}, 'head': {'sha': head}}}, self.env)
        self.assertIn('PR changes', result)
        self.assertNotIn('Initial release', result)

    def test_new_branch_includes_initial_commits(self):
        head = self.commit('Second initial commit')
        result = self.render('0' * 40, head)
        self.assertIn('Initial release', result)
        self.assertIn('Second initial commit', result)
        self.assertNotIn('/compare/', result)

    def test_missing_base_fails_instead_of_hiding_commits(self):
        head = self.commit('Current build')
        with self.assertRaises(subprocess.CalledProcessError):
            self.render('a' * 40, head)

    def test_empty_push_fails_instead_of_repeating_old_description(self):
        with self.assertRaises(ValueError):
            self.render(self.base, self.base)

    def test_escape_html_and_preserve_length_with_unicode(self):
        head = self.commit('Handle <apps> & "profiles" 🛰️\n\n' + 'Keep device data <safe> & current 🛰️. ' * 100)
        result = self.render(self.base, head)
        self.assertIn('&lt;apps&gt; &amp; &quot;profiles&quot;', result)
        self.assertNotIn('<safe>', result)
        self.assertIn('&quot;profiles&quot; 🛰️</pre>', result)
        self.assertIn('…', result)
        self.assertLessEqual(captions.units(result), 1000)
        self.assertIn('Workflow run', result)

    def test_large_push_reports_omissions_and_keeps_links(self):
        for number in range(15):
            head = self.commit(f'Change {number}: preserve the authored description of this change')
        result = self.render(self.base, head)
        self.assertRegex(result, r'\+\d+ more changes')
        self.assertLessEqual(captions.units(result), 1000)
        self.assertNotIn('All changes', result)
        self.assertIn('Workflow run', result)

    def test_sender_passes_generated_caption_to_mock_transport_and_stops_on_error(self):
        # Replace curl and python3 only inside this subprocess. No API access.
        bash = shutil.which('bash') or shutil.which('bash.exe')
        if not bash and Path('C:/Program Files/Git/bin/bash.exe').is_file():
            bash = 'C:/Program Files/Git/bin/bash.exe'
        if not bash:
            self.skipTest('Bash unavailable')
        bin_dir = self.root / 'bin'
        bin_dir.mkdir()
        python = Path(sys.executable).as_posix()
        (bin_dir / 'python3').write_text(f'#!/bin/sh\nexec "{python}" "$@"\n', encoding='utf-8')
        (bin_dir / 'curl').write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$CAPTURE_ARGS"\nprintf \'{"ok":true}\\n\'\n', encoding='utf-8')
        for shim in bin_dir.iterdir():
            shim.chmod(0o755)
        artifact = self.repo / 'stellarium-rust/build.zip'
        artifact.write_bytes(b'fixture')
        (artifact.parent / 'logo.jpg').write_bytes(b'fixture')
        head = self.commit('Summarize only this push')
        event = self.root / 'event.json'
        event.write_text(json.dumps({'before': self.base, 'after': head}), encoding='utf-8')
        capture = self.root / 'curl-args.txt'
        env = {**os.environ, **self.env, 'BOT_TOKEN': 'fixture', 'CHAT_ID': 'fixture',
               'GITHUB_EVENT_PATH': str(event), 'CAPTURE_ARGS': str(capture), 'PYTHONUTF8': '1'}
        env.pop('GITHUB_WORKSPACE', None)
        # Bash uses POSIX PATH separators, including on Windows.
        bin_path = bin_dir.as_posix()
        if os.name == 'nt':
            bin_path = '/' + bin_path[0].lower() + bin_path[2:]
        command = (f'export PATH="{bin_path}:$PATH"\n'
                   f'test "$(command -v curl)" = "{bin_path}/curl" || exit 73\n'
                   f'bash "{(SCRIPTS / "telebot.sh").as_posix()}" build.zip')
        result = subprocess.run([bash, '-c', command], cwd=artifact.parent, env=env, capture_output=True, encoding='utf-8')
        self.assertEqual(result.returncode, 0, result.stderr)
        args = capture.read_text(encoding='utf-8')
        self.assertIn('caption=<b>Stellarium App', args)
        self.assertIn('Summarize only this push', args)
        self.assertIn('<pre>Summarize only this push</pre>', args)
        self.assertNotIn('OLD DOCTOR', args)
        capture.unlink()
        event.write_text(json.dumps({'before': 'a' * 40, 'after': head}), encoding='utf-8')
        result = subprocess.run([bash, '-c', command], cwd=artifact.parent, env=env, capture_output=True, encoding='utf-8')
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(capture.exists(), 'Transport must not run after caption generation fails')


if __name__ == '__main__':
    unittest.main()
