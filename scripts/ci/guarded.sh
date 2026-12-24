#!/usr/bin/env bash
# guarded.sh <minutes> <process name> <command...>
# Runs the command. A test that eats the machine's memory takes the runner and its log away with it: before that, or
# after <minutes>, this says what <process> was doing (a test's thread carries its name) and stops it.
set -uo pipefail
minutes="$1" process="$2"
shift 2

"$@" &
run=$!
(
  for ((tick = 0; ; tick++)); do
    sleep 2
    free=$(awk '/^MemAvailable/ { print int($2 / 1024) }' /proc/meminfo)
    if ((tick % 10 == 9)); then
      echo "[memory] $(for pid in $(pgrep "^$process"); do awk '/^VmRSS/ { print int($2 / 1024) }' "/proc/$pid/status" 2>/dev/null; done | xargs) MB used, $free MB left"
    fi
    if ((free > 1500 && tick * 2 < minutes * 60)); then continue; fi
    echo "::error::stopped after $((tick * 2 / 60)) min with $free MB of memory left"
    for pid in $(pgrep "^$process"); do
      echo "$(awk '/^VmRSS/ { print int($2 / 1024) }' "/proc/$pid/status" 2>/dev/null) MB, process $pid; busiest threads (ticks, name):"
      for task in "/proc/$pid/task"/*; do
        # The name may hold spaces and brackets: the times are counted from the end of it.
        echo "$(sed 's/.*) //' "$task/stat" 2>/dev/null | awk '{ print $12 + $13 }') $(cat "$task/comm" 2>/dev/null)"
      done | sort -rn | head -12
      kill -9 "$pid"
    done
    exit
  done
) &
watch=$!
wait "$run"
status=$?
kill "$watch" 2>/dev/null
exit "$status"
