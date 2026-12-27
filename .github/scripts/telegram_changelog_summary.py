#!/usr/bin/env python3
"""Fit changelog bullets into a Telegram caption budget.

The caption has a hard Telegram limit, so instead of cutting the last bullet
mid-word with an ellipsis this helper summarizes each bullet to a complete,
word-bounded line. Bullets are kept verbatim when they already fit.
"""

import html
import re
import sys

BULLET_RE = re.compile(r"^\s*[-*]\s+")
WHITESPACE_RE = re.compile(r"\s+")
SENTENCE_RE = re.compile(r"(?<=[.!?])\s+(?=[A-Z0-9`\"'(])")
CLAUSE_RE = re.compile(r";\s+|\s+[—–]\s+")
PAREN_RE = re.compile(r"\s*\([^()]*\)")
SPACE_PUNCT_RE = re.compile(r"\s+([,.;:])")
TRAILING_WORDS = {
    "a",
    "an",
    "and",
    "as",
    "at",
    "but",
    "by",
    "for",
    "from",
    "in",
    "into",
    "of",
    "on",
    "or",
    "plus",
    "that",
    "the",
    "to",
    "via",
    "when",
    "while",
    "with",
}


def esc(text):
    return html.escape(text, quote=False)


def clean_bullet(text):
    text = BULLET_RE.sub("", text)
    text = text.replace("**", "")
    return WHITESPACE_RE.sub(" ", text).strip()


def compress_fillers(text):
    """Trim filler words that do not change the meaning of a summary."""
    previous = None
    current = WHITESPACE_RE.sub(" ", text).strip()
    while current != previous:
        previous = current
        current = re.sub(r"\bnow\s+", "", current, flags=re.IGNORECASE)
        current = re.sub(r"\balso\s+", "", current, flags=re.IGNORECASE)
        current = WHITESPACE_RE.sub(" ", current).strip()
    return SPACE_PUNCT_RE.sub(r"\1", current)


def remove_parentheses(text):
    stripped = PAREN_RE.sub("", text)
    stripped = SPACE_PUNCT_RE.sub(r"\1", stripped)
    return WHITESPACE_RE.sub(" ", stripped).strip(" ,;:—–-")


def first_sentence(text):
    return SENTENCE_RE.split(text, 1)[0].strip()


def first_clause(text):
    return CLAUSE_RE.split(text, 1)[0].strip()


def first_colon_clause(text):
    if ": " not in text:
        return ""
    head = text.split(": ", 1)[0].strip()
    # Only use the head when it already says enough on its own; a short
    # prefix like "Note" would lose the actual change.
    return head if len(head) >= 24 else ""


def candidate_summaries(text):
    bases = []

    def add(value):
        value = WHITESPACE_RE.sub(" ", value).strip(" ,;:—–-")
        if value and value not in bases:
            bases.append(value)

    add(text)
    add(first_sentence(text))
    no_paren = remove_parentheses(text)
    add(no_paren)
    add(first_sentence(no_paren))
    add(first_clause(text))
    add(first_clause(no_paren))
    add(first_colon_clause(text))
    add(first_colon_clause(no_paren))
    for base in list(bases):
        add(compress_fillers(base))
    return bases


def clip_words(text, max_escaped):
    """Word-boundary clip with no ellipsis. Always returns a complete phrase."""
    text = WHITESPACE_RE.sub(" ", text).strip()
    if len(esc(text)) <= max_escaped:
        return text
    kept = []
    for word in text.split(" "):
        candidate = " ".join(kept + [word])
        if len(esc(candidate)) > max_escaped:
            break
        kept.append(word)
    while kept and kept[-1].strip(".,;:!?").lower() in TRAILING_WORDS:
        kept.pop()
    if not kept:
        return ""
    result = " ".join(kept).rstrip(" ,;:—–-.")
    result = WHITESPACE_RE.sub(" ", result)
    if not result:
        return ""
    if result[-1] not in ".!?":
        result += "."
    return result


def summarize_bullet(text, max_escaped):
    """Return the most informative complete variant that fits the budget."""
    text = clean_bullet(text)
    if not text:
        return ""
    fitting = [
        variant
        for variant in candidate_summaries(text)
        if len(esc(variant)) <= max_escaped and variant
    ]
    if fitting:
        # Longer candidates preserve more of the original wording; prefer
        # them over a very short first clause.
        return max(fitting, key=lambda item: (len(item), item.count(" ")))
    # No natural boundary fits: clip on a word boundary without adding "…".
    source = compress_fillers(text)
    clipped = clip_words(source, max_escaped)
    if clipped:
        return clipped
    return clip_words(text, max_escaped)


def main():
    if len(sys.argv) < 2:
        sys.stderr.write("usage: telegram_changelog_summary.py <escaped-budget>\n")
        return 2
    try:
        budget = int(sys.argv[1])
    except ValueError:
        return 2
    if budget <= 0:
        return 0

    raw_lines = sys.stdin.read().replace("\r\n", "\n").split("\n")
    bullets = [line for line in raw_lines if clean_bullet(line)]
    if not bullets:
        return 0

    cleaned = [clean_bullet(line) for line in bullets]
    full_lines = [esc(line) for line in cleaned]
    full_total = sum(len(line) for line in full_lines) + 2 * len(full_lines)
    if len(full_lines) > 1:
        full_total += len(full_lines) - 1
    if full_total <= budget:
        sys.stdout.write("\n".join("- " + line for line in full_lines))
        return 0

    # Each line costs "- " (2 chars) plus the newline between lines (1 char).
    # Leave at least ~40 chars of content per summarised bullet.
    max_lines = max(1, (budget + 1) // 43)
    kept = cleaned[-max_lines:] if len(cleaned) > max_lines else cleaned
    dropped = len(cleaned) - len(kept)
    if dropped:
        # Put the count at the end only when it fits alongside real bullets.
        marker = "+{} more changes".format(dropped)
        lines_count = len(kept) + 1
        overhead = 3 * lines_count - 1
        if budget - overhead >= 40 * len(kept) + len(esc(marker)):
            kept.append(marker)
        else:
            dropped = 0

    count = len(kept)
    overhead = 3 * count - 1
    per_bullet = max(20, (budget - overhead) // count)
    summaries = []
    for index, bullet in enumerate(kept):
        if index == count - 1 and dropped:
            summary = bullet
        else:
            summary = summarize_bullet(bullet, per_bullet)
        if summary:
            summaries.append(esc(summary))
    sys.stdout.write("\n".join("- " + line for line in summaries))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
