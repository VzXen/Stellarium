#!/bin/env bash

# Send the build document to Telegram with the newest changelog entry.
# CHAT_ID selects the channel; TOPIC_ID (optional) selects a forum topic in it.
set -uo pipefail

file="$1"
workspace="${GITHUB_WORKSPACE:-$PWD}"
thumbnail="$workspace/logo.jpg"

if [ ! -f "$file" ]; then
	echo "error: File not found" >&2
	exit 1
fi

if [ -z "${BOT_TOKEN:-}" ] || [ -z "${CHAT_ID:-}" ]; then
	echo "error: BOT_TOKEN or CHAT_ID is not set" >&2
	exit 1
fi

escape_html() {
	sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g'
}

# Only the bullets added to changelog.md by this push. When the diff has no
# bullet lines (a manual run, or a commit that touched other files), fall back
# to the newest entries of the top "## ..." section instead of dumping the
# whole cumulative section into the caption.
repo_root=""
if command -v git >/dev/null 2>&1; then
	repo_root=$(git -C "$workspace" rev-parse --show-toplevel 2>/dev/null || true)
fi
# The caption changelog is the repository-root changelog.md even when the
# calling workflow runs from a subdirectory (Stellarium App posts from
# stellarium-rust). Without this the app workflow read its own stale
# stellarium-rust/changelog.md and repeated the same fallback bullets.
changelog_file="$repo_root/changelog.md"
if [ -z "$repo_root" ] || [ ! -f "$changelog_file" ]; then
	changelog_file="$workspace/changelog.md"
fi

event_before=""
event_after=""
if [ -n "${GITHUB_EVENT_PATH:-}" ] && [ -f "$GITHUB_EVENT_PATH" ] && command -v python3 >/dev/null 2>&1; then
	event_range=$(python3 -c '
import json, os
with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as fh:
    data = json.load(fh)
print(data.get("before") or "")
print(data.get("after") or (data.get("head_commit") or {}).get("id") or "")
')
	event_before=$(printf '%s\n' "$event_range" | sed -n '1p')
	event_after=$(printf '%s\n' "$event_range" | sed -n '2p')
fi

new_changelog=""
if [ -f "$changelog_file" ] && [ -n "$repo_root" ]; then
	if [ "$changelog_file" = "$repo_root/changelog.md" ]; then
		changelog_rel="changelog.md"
	else
		changelog_rel="$(git -C "$workspace" rev-parse --show-prefix 2>/dev/null || true)changelog.md"
	fi
	diff_after="${event_after:-$(git -C "$repo_root" rev-parse HEAD 2>/dev/null || true)}"
	diff_before="$event_before"
	if [ -n "$diff_before" ] && ! printf '%s' "$diff_before" | grep -Eq '^0+$'; then
		git -C "$repo_root" cat-file -e "${diff_before}^{commit}" 2>/dev/null || diff_before=""
	else
		diff_before=""
	fi
	if [ -z "$diff_before" ] && [ -n "$diff_after" ]; then
		if git -C "$repo_root" rev-parse --verify --quiet "${diff_after}~1" >/dev/null 2>&1; then
			diff_before="${diff_after}~1"
		fi
	fi
	if [ -n "$diff_after" ] && [ -n "$diff_before" ]; then
		new_changelog=$(git -C "$repo_root" diff --unified=0 --no-color "$diff_before" "$diff_after" -- "$changelog_rel" 2>/dev/null \
			| tr -d '\r' \
			| awk '/^\+\+\+ / { next } /^\+/ { line = substr($0, 2); if (line ~ /^[[:space:]]*[-*][[:space:]]+/) print line }')
	fi
fi

changelog=""
if [ -f "$changelog_file" ]; then
	section=$(awk '
		/^## / { if (found) exit; found = 1; next }
		found { print }
	' "$changelog_file" | tr -d '\r')
	if [ -n "$new_changelog" ]; then
		changelog="$new_changelog"
	else
		# New bullets are appended to the section, so the tail holds the newest.
		changelog=$(printf '%s\n' "$section" \
			| grep -E '^[[:space:]]*[-*][[:space:]]+' \
			| tail -n 6 || true)
	fi
	changelog=$(printf '%s\n' "$changelog" | sed -e 's/[[:space:]]*$//' -e '/^[[:space:]]*$/d')
	# Trim leading/trailing blank lines and collapse runs of blank lines.
	changelog=$(printf '%s\n' "$changelog" | awk 'NF { blank = 0; print; next } { if (!blank++) print }')
fi

build_version=""
if [ -f "$workspace/version" ]; then
	build_version=$(tr -d '\n\r ' <"$workspace/version")
fi

module_name=""
if [ -f "$workspace/module.yaml" ]; then
	module_name=$(sed -n 's/^name:[[:space:]]*//p' "$workspace/module.yaml" | head -n1)
fi

title="${module_name:-${TITLE:-Stellarium}}"
if [ -n "$build_version" ]; then
	title+=" $build_version"
fi

head="<b>$(printf '%s' "$title" | escape_html)</b>
#ci_${VERSION:-unknown}"

# Link the exact commit first, then the workflow run on the next line.
commit_sha="${GITHUB_SHA:-}"
commit_url="${COMMIT_URL:-}"
if [ -n "${GITHUB_EVENT_PATH:-}" ] && [ -f "$GITHUB_EVENT_PATH" ] && command -v python3 >/dev/null 2>&1; then
	event_sha=$(python3 -c '
import json, os
with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as fh:
    data = json.load(fh)
pr = data.get("pull_request") or {}
sha = (pr.get("head") or {}).get("sha")
if not sha:
    sha = data.get("after") or (data.get("head_commit") or {}).get("id") or ""
print(sha)
')
	if [ -n "$event_sha" ]; then
		commit_sha="$event_sha"
	fi
fi
if [ -z "$commit_url" ] && [ -n "$commit_sha" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
	commit_url="${GITHUB_SERVER_URL:-https://github.com}/${GITHUB_REPOSITORY}/commit/${commit_sha}"
fi

links=""
if [ -n "$commit_url" ]; then
	links+="<b><a href=\"$commit_url\">Commit</a></b>"
fi
if [ -n "${RUN_URL:-}" ]; then
	if [ -n "$links" ]; then
		links+=$'\n'
	fi
	links+="<b><a href=\"$RUN_URL\">Workflow run</a></b>"
fi
links_section=""
if [ -n "$links" ]; then
	links_section=$'\n\n'"$links"
fi

# Keep the commit body short; the changelog is the important part of the caption.
commit_section=""
if [ -n "${COMMIT_MESSAGE:-}" ]; then
	commit_raw="$COMMIT_MESSAGE"
	if [ "${#commit_raw}" -gt 120 ]; then
		commit_raw="${commit_raw:0:117}…"
	fi
	commit_section=$'\n\n<pre>'"$(printf '%s' "$commit_raw" | escape_html)"'</pre>'
fi

# Telegram rejects captions over 1024 characters. Reserve room for every fixed
# section, then trim the changelog to whatever remains. A margin covers HTML
# entity expansion.
caption_limit=1000
changelog_header=$'\n\n<b>Changelog</b>\n'
reserved=$(( ${#head} + ${#commit_section} + ${#links_section} + ${#changelog_header} + 24 ))
changelog_budget=$(( caption_limit - reserved ))
if [ "$changelog_budget" -lt 140 ]; then
	# Drop the commit body if it would starve the changelog.
	commit_section=""
	reserved=$(( ${#head} + ${#links_section} + ${#changelog_header} + 24 ))
	changelog_budget=$(( caption_limit - reserved ))
fi

escaped_changelog=""
if [ -n "$changelog" ] && [ "$changelog_budget" -gt 40 ]; then
	script_dir=$(cd "$(dirname "$0")" && pwd)
	summary_helper="$script_dir/telegram_changelog_summary.py"
	if command -v python3 >/dev/null 2>&1 && [ -f "$summary_helper" ]; then
		# Summarise the bullets on complete word boundaries so the caption
		# never ends in a mid-sentence ellipsis. The helper escapes HTML.
		escaped_changelog=$(printf '%s\n' "$changelog" | python3 "$summary_helper" "$changelog_budget" 2>/dev/null || true)
	fi
fi

caption="$head"
if [ -n "$escaped_changelog" ]; then
	caption+="$changelog_header"
	caption+="$escaped_changelog"
fi
caption+="$commit_section"
caption+="$links_section"

thread_args=()
if [ -n "${TOPIC_ID:-}" ]; then
	thread_args=(-F "message_thread_id=$TOPIC_ID")
fi
response=$(curl -sS "https://api.telegram.org/bot${BOT_TOKEN}/sendDocument" \
	-F document=@"$file" \
	-F chat_id="$CHAT_ID" \
	"${thread_args[@]}" \
	-F "disable_web_page_preview=true" \
	-F "parse_mode=HTML" \
	-F thumb=@"$thumbnail" \
	--form-string "caption=$caption")

if ! printf '%s' "$response" | grep -q '"ok":true'; then
	echo "error: Telegram rejected the upload" >&2
	# Error replies contain only the API error code and description. Never
	# print the success payload: public Actions logs should not expose the
	# private chat id, title or file ids.
	printf '%s\n' "$response" | sed -E 's/"file_id":"[^"]*"/"file_id":"***"/g' >&2
	exit 1
fi
echo "Telegram upload ok"
