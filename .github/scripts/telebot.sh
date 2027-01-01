#!/bin/env bash

# Send the build document with a summary of the commits in this push.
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

# Generate the complete caption before contacting Telegram. Missing commit
# history is an error: never substitute an older release changelog.
script_dir=$(cd "$(dirname "$0")" && pwd)
if ! caption=$(python3 "$script_dir/telegram_caption.py" "$workspace"); then
	echo "error: Could not summarize the build commits" >&2
	exit 1
fi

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
