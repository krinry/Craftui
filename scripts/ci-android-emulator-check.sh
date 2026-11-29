#!/usr/bin/env bash
set -euo pipefail

mkdir -p "$RUNNER_TEMP/ci-logs"
adb wait-for-device

boot_complete=0
for i in $(seq 1 60); do
  if [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = "1" ]; then
    boot_complete=1
    break
  fi
  sleep 2
done

if [ "$boot_complete" -ne 1 ]; then
  echo "Timeout waiting for sys.boot_completed" >&2
  exit 1
fi

adb install -r dist/apk/app-debug.apk
adb logcat -c
adb shell am start -W -n dev.craftui.notes/dev.craftui.app.MainActivity | tee "$RUNNER_TEMP/ci-logs/android-am-start.log"
sleep 5
pid="$(adb shell pidof dev.craftui.notes | tr -d '\r\n')" && test -n "$pid" && printf '%s\n' "$pid" | tee "$RUNNER_TEMP/ci-logs/android-pid.log"
adb logcat -d > "$RUNNER_TEMP/ci-logs/android-logcat.log"
! grep -q "FATAL EXCEPTION" "$RUNNER_TEMP/ci-logs/android-logcat.log"
