#!/usr/bin/env bash
# 호스트 테스트: src/core/*.cpp를 한 번 컴파일하고 tests/test_*.cpp마다 링크해서 실행한다.
here=$(cd "$(dirname "$0")" && pwd)
core="$here/../recorder/src/core"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
CXX=${CXX:-g++}
flags="-std=c++17 -Wall -Wextra -I$core -I$here -I$here/stubs"
objs=()
for f in "$core"/*.cpp; do
  [ -e "$f" ] || continue
  o="$out/$(basename "$f").o"
  if ! $CXX $flags -c "$f" -o "$o" 2>"$out/build.err"; then echo "BUILD FAIL $(basename "$f")"; head -30 "$out/build.err"; exit 1; fi
  [ -s "$out/build.err" ] && cat "$out/build.err"
  objs+=("$o")
done
status=0
for t in "$here"/test_*.cpp; do
  n=$(basename "$t" .cpp)
  if ! $CXX $flags "$t" "${objs[@]}" -o "$out/$n" 2>"$out/$n.err"; then
    echo "BUILD FAIL $n"; head -30 "$out/$n.err"; status=1; continue
  fi
  [ -s "$out/$n.err" ] && cat "$out/$n.err"
  if "$out/$n"; then echo "PASS $n"; else echo "FAIL $n"; status=1; fi
done
exit $status
