#!/usr/bin/env python3
"""Build a Telegram HTML caption from the exact pushed commit range.

Commit subjects and bodies are the source of the description. No release
changelog is read. A manual run describes its checked-out commit.
"""

import html
import json
import os
from pathlib import Path
import re
import subprocess
import sys

LIMIT = 1000  # Below Telegram's 1024 UTF-16-unit limit, even before HTML parsing.


def units(text):
    return len(text.encode('utf-16-le')) // 2


def escape(text):
    return html.escape(text, quote=True)


def clip(text, budget):
    """Escape text and mark omitted words explicitly; never invent a sentence."""
    if units(escape(text)) <= budget:
        return escape(text)
    kept = []
    for word in text.split():
        if units(escape(' '.join(kept + [word])) + '…') > budget:
            break
        kept.append(word)
    return escape(' '.join(kept)) + '…'


def git(workspace, *args):
    return subprocess.check_output(
        ['git', '-C', str(workspace), *args], encoding='utf-8', stderr=subprocess.PIPE
    ).strip()


def resolve(workspace, ref):
    return git(workspace, 'rev-parse', '--verify', '--end-of-options', ref + '^{commit}')


def commit_messages(workspace, event, env):
    pr = event.get('pull_request') or {}
    head = (pr.get('head') or {}).get('sha') or event.get('after') or env.get('GITHUB_SHA') or 'HEAD'
    head = resolve(workspace, head)
    before = (pr.get('base') or {}).get('sha') or event.get('before')
    if before:
        # An all-zero before denotes a new branch: include reachable commits.
        # An unavailable nonzero base must fail instead of reusing old text.
        revision = head if set(before) == {'0'} else resolve(workspace, before) + '..' + head
        args = ['log', '--reverse', '--format=%B%x00', revision, '--']
    else:
        args = ['log', '-1', '--format=%B%x00', head, '--']
    messages = [message.strip() for message in git(workspace, *args).split('\0') if message.strip()]
    if not messages:
        raise ValueError('The build commit range contains no commits')
    return head, messages


def describe(message):
    lines = message.splitlines()
    subject = re.sub(r'\s+', ' ', lines[0]).strip()
    # Keep authored change details, while omitting Git trailers.
    details = []
    for line in lines[1:]:
        if re.match(r'^[\w-]+:\s+', line):
            continue
        line = re.sub(r'^\s*[-*]\s+', '', line).strip()
        if line:
            details.append(line)
    return subject + (' — ' + ' '.join(details) if details else '')


def summary(messages, budget):
    descriptions = [describe(message) for message in messages]
    # Show commit subjects and details, with an explicit count for omissions.
    count = min(len(descriptions), max(1, budget // 100))
    while count:
        marker = f'\n+{len(descriptions) - count} more commits' if count < len(descriptions) else ''
        per_line = (budget - units(marker) - 3 * count + 1) // count
        if per_line >= 20:
            return '\n'.join('- ' + clip(text, per_line) for text in descriptions[:count]) + marker
        count -= 1
    raise ValueError('No room for the commit summary')


def caption(workspace, event, env):
    head_sha, messages = commit_messages(workspace, event, env)
    module = workspace / 'module.yaml'
    name = ''
    if module.is_file():
        match = re.search(r'^name:\s*(.+)$', module.read_text(encoding='utf-8'), re.MULTILINE)
        name = match.group(1).strip() if match else ''
    title = name or env.get('TITLE') or 'Stellarium'
    version_file = workspace / 'version'
    if version_file.is_file():
        title += ' ' + ''.join(version_file.read_text(encoding='utf-8').split())
    heading = '<b>' + clip(title, 120) + '</b>\n#ci_' + clip(env.get('VERSION') or 'unknown', 40)
    repository = env.get('GITHUB_REPOSITORY')
    server = env.get('GITHUB_SERVER_URL') or 'https://github.com'
    commit_url = env.get('COMMIT_URL') or (f'{server}/{repository}/commit/{head_sha}' if repository else '')
    links = []
    if commit_url:
        links.append(f'<b><a href="{escape(commit_url)}">Commit</a></b>')
    before = event.get('before')
    if repository and before and set(before) != {'0'}:
        comparison = f'{server}/{repository}/compare/{before}...{head_sha}'
        links.append(f'<b><a href="{escape(comparison)}">All changes</a></b>')
    if env.get('RUN_URL'):
        links.append(f'<b><a href="{escape(env["RUN_URL"])}">Workflow run</a></b>')
    footer = '\n\n' + '\n'.join(links) if links else ''
    label = '\n\n<b>Changes in this push</b>\n' if event.get('before') else '\n\n<b>Commit summary</b>\n'
    budget = LIMIT - units(heading + label + footer)
    result = heading + label + summary(messages, budget) + footer
    if units(result) > LIMIT:
        raise ValueError('Caption exceeds its length budget')
    return result


def main():
    try:
        workspace = Path(sys.argv[1]).resolve()
        event_file = os.environ.get('GITHUB_EVENT_PATH')
        event = json.loads(Path(event_file).read_text(encoding='utf-8')) if event_file else {}
        print(caption(workspace, event, os.environ))
    except (OSError, ValueError, subprocess.CalledProcessError, IndexError):
        # Do not echo credentials or private event data.
        print('error: Commit caption unavailable; verify event range and checkout history', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
