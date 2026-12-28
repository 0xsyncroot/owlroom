#!/usr/bin/env bash
# The parts of .github/workflows/issue-agent.yml that decide, read and write.
# Usage: .github/scripts/issue-agent.sh <gate|prompt|no-secret|post-analysis|pull-request>
# Needs GH_TOKEN, GITHUB_REPOSITORY and ISSUE, and what the workflow sets.
# shellcheck disable=SC2016,SC2153
set -euo pipefail

repo="$GITHUB_REPOSITORY"
mark="<!-- owlroom-issue-agent:"
here="$(cd "$(dirname "$0")" && pwd)"
# What GitHub draws from text that it does not show, as it stands in its HTML.
hides='<(math-renderer|img|svg|video|details)|render-needs-enrichment|(lang="|highlight-source-)(mermaid|math|geojson|topojson|stl)'

# With "full", GitHub also gives .body_text: what a person sees of a comment.
comments() {
  gh api --paginate -H "Accept: application/vnd.github.full+json" \
    "repos/$repo/issues/$ISSUE/comments?per_page=100" | jq -s 'add // []'
}

# The newest analysis that was there when somebody added the label. Only the
# comment of this workflow counts: everybody can write one that looks like it.
analysis() {
  comments | jq --arg mark "$mark" --arg until "$LABELED_AT" '[.[]
    | select(.user.login == "github-actions[bot]" and .user.type == "Bot"
      and (.body | startswith($mark)) and .created_at <= $until)] | last // empty'
}

say() { gh issue comment "$ISSUE" --repo "$repo" --body-file -; }
stop() { echo "::notice::$1"; echo "mode=none" >> "$GITHUB_OUTPUT"; exit 0; }
fail() { echo "::error::$1"; exit 1; }

# The text of an agent, so that people see all of it and nobody is notified.
# Invisible characters go, and so does what stands behind the start of a code
# block, which GitHub does not show. A zero-width space breaks "@name", HTML,
# pictures and link definitions; it is taken out again before an agent reads it.
quiet() {
  perl -CSD -pe '
    s/[\x{00AD}\x{061C}\x{180E}\x{200B}-\x{200F}\x{202A}-\x{202E}\x{2060}-\x{206F}\x{FE00}-\x{FE0F}\x{FEFF}\x{E0000}-\x{E01EF}]//g;
    s/^((?:[\s>]|[-*+]\s|\d+[.)]\s)*(?:`{3,}|~{3,})).*/$1/;
    s/!(?=\[)/!\x{200B}/g;
    s/@(?=[A-Za-z0-9])/@\x{200B}/g;
    s/<(?=[A-Za-z\/!?])/<\x{200B}/g;
    s/^([\s>*+-]*\[)(?=[^\]]*\]:)/$1\x{200B}/;
    s/\]:/]\x{200B}:/g;'
}
loud() { perl -CSD -pe 's/\x{200B}//g'; }

gate() {
  local mode agent permission recent since found id=""
  if [ "$ACTION" = opened ]; then
    mode=analyse agent="$AUTO"
    # Everybody can open issues, and each analysis costs money.
    since="$(date -u -d '24 hours ago' +%Y-%m-%dT%H:%M:%SZ)"
    recent="$(gh api --paginate "repos/$repo/issues?state=all&since=$since&per_page=100" |
      jq -s --arg since "$since" '[add // [] | .[]
        | select(.pull_request == null and .created_at >= $since)] | length')"
    if [ "$recent" -gt "$DAILY_LIMIT" ]; then
      stop "$recent new issues in 24 hours, more than $DAILY_LIMIT. Add the label claude or codex to analyse this one."
    fi
  else
    # A label needs write access. Asked again here, because an issue form can
    # put a label on the issue of anybody.
    permission="$(gh api "repos/$repo/collaborators/$ACTOR/permission" --jq .permission)"
    case "$permission" in admin | write) ;; *) stop "$ACTOR has no write access." ;; esac
    case "$LABEL" in
      claude | codex) mode=analyse agent="$LABEL" ;;
      develop)
        mode=develop
        found="$(analysis)"
        [ -n "$found" ] || fail "There is no analysis yet. Add the label claude or codex first."
        agent="$(jq -r --arg mark "$mark" '.body | ltrimstr($mark) | split(" ")[0]' <<< "$found")"
        id="$(jq -r .id <<< "$found")"
        # Formulas get past `quiet`. They stop here, and so does what it missed.
        jq -e --arg hides "$hides" '.body_html | length > 0 and (test($hides; "i") | not)' <<< "$found" > /dev/null ||
          fail "The analysis has a formula, a picture, a diagram or a folded part, which can hide text. Add the label $agent again for a new one."
        ;;
      *) stop "The label $LABEL starts nothing." ;;
    esac
  fi
  case "$agent" in
    claude) [ "$HAS_CLAUDE" = true ] || fail "The secret ANTHROPIC_API_KEY or CLAUDE_CODE_OAUTH_TOKEN is missing." ;;
    codex) [ "$HAS_CODEX" = true ] || fail "The secret OPENAI_API_KEY is missing." ;;
    *) fail "\"$agent\" is not an agent. It must be claude or codex." ;;
  esac
  { echo "mode=$mode"; echo "agent=$agent"; echo "analysis=$id"; } | tee -a "$GITHUB_OUTPUT"
}

# Prints the prompt. The analysis reads the issue. The development does not: it
# gets the analysis that was approved and what maintainers wrote after it, both
# as people see them, so nothing hidden in the Markdown gets through.
prompt() {
  cat "$here/../agent/$MODE.md"
  if [ "$MODE" = analyse ]; then
    local line
    line="=== issue $(od -An -N8 -tx1 /dev/urandom | tr -d ' \n') ==="
    printf '\n%s\n' "$line"
    gh api "repos/$repo/issues/$ISSUE" |
      jq -r '"Title: \(.title)\n\n\((.body // "")[:20000])"'
    comments | jq -r --arg mark "$mark" '[.[] | select(.body | startswith($mark) | not)
      | "\nComment by \(.user.login):\n\(.body)"] | join("\n") | .[:20000]'
    printf '%s\n' "$line"
  else
    printf '\n## The approved analysis\n\n'
    comments | jq -er --argjson id "$ANALYSIS" '.[] | select(.id == $id) | .body_text' | loud
    printf '\n## Notes of maintainers after it\n\n'
    comments | jq -r --argjson id "$ANALYSIS" --arg until "$LABELED_AT" '[.[]
      | select(.id > $id and .created_at <= $until and .user.type == "User"
        and (.author_association | IN("OWNER", "MEMBER", "COLLABORATOR"))) | .body_text]
      | if length == 0 then "None." else join("\n\n") end'
  fi
}

name() { case "$AGENT" in claude) echo Claude ;; codex) echo Codex ;; esac; }

# Finds a key only as it is. What keeps the keys from an agent is its sandbox.
no_secret() {
  local keys
  keys="$(grep . <<< "$KEYS" || true)"
  [ -n "$keys" ] || return 0
  if grep -rqF -e "$keys" -- "$1"; then
    fail "The answer of the agent has a secret in it. Replace that key now, and delete this run."
  fi
}

post_analysis() {
  [ -s "$1" ] || fail "The agent gave no answer."
  {
    echo "$mark$AGENT -->"
    head -c 55000 "$1" | iconv -c -f utf-8 -t utf-8 | quiet
    printf '\n\n---\n*Written by %s, which could only read the code. Nothing is changed yet.*\n' "$(name)"
    printf '*Maintainers: comment what should be different, then add the label `develop`. %s builds it and opens a draft pull request.*\n' "$(name)"
  } | say
}

# Runs with write access, so it runs no code of the project and no agent.
pull_request() {
  local branch title link
  if [ ! -s "$1/change.patch" ]; then
    { echo "$(name) changed nothing:"; echo; head -c 20000 "$1/summary.md" | quiet; } | say
    return
  fi
  git apply --index "$1/change.patch"
  if ! git diff --cached --quiet --no-renames -- ':(top,icase).github'; then
    fail "The change touches .github/. Only people change what runs with access to this repository."
  fi
  title="$(head -n 1 "$1/summary.md" | tr -d '\r`')"
  if ! [[ "$title" =~ ^(feat|fix|perf|docs|refactor|style|test|build|ci|chore|revert)(\([a-z0-9-]+\))?!?:\ .+ ]] || [ "${#title}" -gt 100 ]; then
    title="feat: work on issue $ISSUE"
  fi
  branch="agent/issue-$ISSUE-$GITHUB_RUN_ID"
  git config user.name "github-actions[bot]"
  git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
  git switch --quiet -c "$branch"
  git commit --quiet --no-verify -m "$title" -m "Written by $(name) for issue #$ISSUE."
  gh auth setup-git
  git push --quiet origin "HEAD:refs/heads/$branch"
  {
    echo "Closes #$ISSUE"
    echo
    head -c 50000 "$1/summary.md" | tail -n +2 | iconv -c -f utf-8 -t utf-8 | quiet
    printf '\n\n---\n*Written by %s from the analysis in #%s. No person has read this code yet. Add the label `ci` to check it.*\n' "$(name)" "$ISSUE"
  } > "$RUNNER_TEMP/body.md"
  if link="$(gh pr create --repo "$repo" --draft --base main --head "$branch" --title "$title" --body-file "$RUNNER_TEMP/body.md")"; then
    echo "$(name) has built it: $link" | say
  else
    # The setting "Allow GitHub Actions to create pull requests" is off.
    echo "$(name) has built it. [Open the pull request](https://github.com/$repo/compare/main...$branch?expand=1)" | say
  fi
}

case "${1:?usage: issue-agent.sh <gate|prompt|no-secret|post-analysis|pull-request>}" in
  gate) gate ;;
  prompt) prompt ;;
  no-secret) no_secret "${2:?the folder with the answer}" ;;
  post-analysis) post_analysis "${2:?the file with the analysis}" ;;
  pull-request) pull_request "${2:?the folder with change.patch and summary.md}" ;;
  *) fail "unknown command $1" ;;
esac
