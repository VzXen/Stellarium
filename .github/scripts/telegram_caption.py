#!/usr/bin/env python3
"""Build a Telegram HTML caption from the exact pushed commit range.

Commit subjects and bodies are the source of the description. No release
changelog is read. A manual run describes its checked-out commit. The separate
commit description below the summary is retained in its original preformatted block.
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
    kept = ''
    for match in re.finditer(r'\S+', text):
        candidate = text[:match.end()]
        if units(escape(candidate) + '…') > budget:
            break
        kept = candidate
    return escape(kept) + '…'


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


def change_descriptions(message):
    """Use authored change bullets from the commit body for the changelog.

    Commit authors should summarize the actual diff in these bullets. A subject
    is used only when the commit contains no change description at all.
    """
    details = []
    bullets = []
    for line in message.splitlines()[1:]:
        if re.match(r'^(Signed-off-by|Co-authored-by|Reviewed-by|Acked-by|Tested-by|Reported-by|Change-Id):', line, re.IGNORECASE):
            continue
        if re.match(r'^\s*(Changelog|Changes|Summary):?\s*$', line, re.IGNORECASE):
            continue
        match = re.match(r'^\s*[-*]\s+(.+)', line)
        if match:
            bullets.append(match.group(1).strip())
        elif line.strip():
            details.append(line.strip())
    return bullets or [' '.join(details) if details else message.splitlines()[0].strip()]


def summary(messages, budget):
    descriptions = [detail for message in messages for detail in change_descriptions(message)]
    # Keep the authored change descriptions, with an explicit count for omissions.
    count = min(len(descriptions), max(1, budget // 100))
    while count:
        marker = f'\n+{len(descriptions) - count} more changes' if count < len(descriptions) else ''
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
    if env.get('RUN_URL'):
        links.append(f'<b><a href="{escape(env["RUN_URL"])}">Workflow run</a></b>')
    footer = '\n\n' + '\n'.join(links) if links else ''
    label = '\n\n<b>Changelog</b>\n'
    # Keep the separate commit description below the push summary. Reserve its
    # space first, so a long summary never removes this existing caption block.
    head_message = git(workspace, 'log', '-1', '--format=%s', head_sha, '--')
    commit_section = '\n\n<pre>' + clip(head_message, 120) + '</pre>'
    budget = LIMIT - units(heading + label + commit_section + footer)
    result = heading + label + summary(messages, budget) + commit_section + footer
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
