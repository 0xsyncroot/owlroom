#!/usr/bin/env bash
# Whether the commands that Claude writes work in this Git Bash, with
# Vietnamese in what they print, in files and in names.
#
#   check-windows-commands.sh          with what this shell has
#   check-windows-commands.sh --owlroom   as Owlroom starts a session
#
# Changes nothing: it works in a folder of its own, which it removes. A line
# with "known" doesn't fail the check; it is what no setting from outside
# repairs. src/claude_sessions/windows.rs settles the rest and runs this.
set -u

if [ "${1:-}" = "--owlroom" ]; then
  export PYTHONUTF8="${PYTHONUTF8:-1}"
  for dir in "$HOME/.cargo/bin" "$HOME/.local/bin" "$HOME/.bun/bin" "/c/Program Files/dotnet"; do
    [ -d "$dir" ] && PATH="$PATH:$dir"
  done
fi

words='Tiếng Việt: đường dẫn, lỗi ệ ự ỡ → ✓'
name='Báo cáo tiếng Việt ệ.txt'
work=$(mktemp -d) || exit 2
trap 'cd / && rm -rf "$work"' EXIT
cd "$work" || exit 2
failed=0

# check <kind> <what> <expected in the output> <command…>
check() {
  local kind=$1 what=$2 want=$3 out
  shift 3
  out=$("$@" 2>&1)
  if [[ "$out" == *"$want"* ]]; then
    printf 'ok      %s\n' "$what"
  elif [ "$kind" = known ]; then
    printf 'known   %s\n' "$what"
  else
    printf 'FAILED  %s\n        %s\n' "$what" "$(printf '%s' "$out" | tail -n 1)"
    failed=$((failed + 1))
  fi
}

printf '%s\n' "$words" >"$name"
check must 'the shell prints Vietnamese' "$words" echo "$words"
check must 'a file with a Vietnamese name is listed' "$name" ls
check must 'and read' "$words" cat "$name"
check must 'grep finds a word with marks' "$words" grep 'đường dẫn' "$name"
check must 'sed changes one' 'thư mục' sed 's/đường dẫn/thư mục/' "$name"

python=
for one in python3 python py; do
  # Windows has a python.exe that only opens its shop.
  if "$one" -c 'print(1)' >/dev/null 2>&1; then python=$one && break; fi
done
if [ -n "$python" ]; then
  check must 'Python prints Vietnamese' "$words" "$python" -c "print('$words')"
  check must 'Python reads a file' "$words" "$python" -c "print(open('$name').read())"
  # An error shows the line that failed, so that line may not hold the answer.
  check must 'Python writes a file' done "$python" -c "open('b.txt','w').write('$words'); print('do' + 'ne')"
  check must 'which the shell reads' "$words" cat b.txt
  check must 'Python reads what another program says' "$words" "$python" -c \
    "import subprocess,sys; print(subprocess.run([sys.executable,'-c','print(\"$words\")'],capture_output=True,text=True).stdout)"
  check must 'a path is an argument' "$words" "$python" -c \
    'import sys; print(open(sys.argv[1], encoding="utf-8").read())' "$PWD/$name"
  check known 'Python with -I, which takes no setting from outside' "$words" "$python" -I -c "print('$words')"
  check must 'Python with -I and -X utf8' "$words" "$python" -I -X utf8 -c "print('$words')"
else
  echo 'skipped Python: there is none'
fi

if command -v node >/dev/null; then
  check must 'Node prints and reads Vietnamese' "$words" node -e \
    'console.log(require("fs").readFileSync(process.argv[1], "utf8"))' "$name"
fi
if command -v git >/dev/null; then
  git init -q . 2>/dev/null
  check must 'git names the file, as numbers or as it is' 'txt' git status --short
  check must 'git shows its words' "+$words" git diff --no-index /dev/null "$name"
fi
# Newer ones of Git for Windows say cygwin.
if [[ "${OSTYPE:-}" == msys* || "${OSTYPE:-}" == cygwin* ]]; then
  check known 'PowerShell inside Git Bash prints Vietnamese' "$words" powershell.exe -NoProfile -Command "'$words'"
fi

[ "$failed" = 0 ] && echo 'All good.' || echo "$failed failed."
exit $((failed > 0))
