#!/bin/sh
# cl plan-0308 (David's decision 478): emulator.sh's one-core refusal, with
# no emulator. A directory stands in for the SDK, its platform-tools/adb a
# script answering the boot property, the ABI and nproc as an emulator's
# adb does (each line ending \r\n); a cargo first on PATH records being
# reached and exits 97, so a cell that gets past the guard stops at the
# first build. Nothing is booted: the fake adb refuses `emu' and
# `wait-for-device', and `boot' is not run.
#
#   crates/xpath-ffi/android/guard-test.sh [SCRIPT]   # SCRIPT default emulator.sh beside this
#
# Exit 0 when every cell is as expected: load and api-load refused (exit 3,
# cargo not reached) at nproc 1, 0, empty and not a number; passed (cargo
# reached) at nproc 2 and 4; harness and api passed at nproc 1.
S=${1:-$(cd "$(dirname "$0")" && pwd)/emulator.sh}
T=$(mktemp -d) || exit 2
trap 'rm -rf "$T"' EXIT
mkdir -p "$T/sdk/platform-tools" "$T/sdk/ndk/0" "$T/bin"
cat > "$T/sdk/platform-tools/adb" <<'EOF'
#!/bin/sh
case "$*" in
  "shell getprop sys.boot_completed") printf '1\r\n' ;;
  "shell getprop ro.product.cpu.abi") printf 'arm64-v8a\r\n' ;;
  "shell nproc") printf '%s\r\n' "$FAKE_NPROC" ;;
  emu*|wait-for-device) echo "fake adb: $*" >&2; exit 1 ;;
esac
exit 0
EOF
cat > "$T/bin/cargo" <<'EOF'
#!/bin/sh
: > "$FAKE_REACHED"; exit 97
EOF
chmod +x "$T/sdk/platform-tools/adb" "$T/bin/cargo"
: > "$T/jna.jar"; : > "$T/jna.aar"

fail=0
# cell MODE NPROC WANT: WANT refused (exit 3, no build) or passed (a build)
cell() {
  rm -f "$T/reached"
  out=$(FAKE_NPROC=$2 FAKE_REACHED=$T/reached PATH=$T/bin:$PATH ANDROID_HOME=$T/sdk \
    ANDROID_NDK_HOME=$T/sdk/ndk/0 ANDROID_SERIAL=emulator-fake JNA=$T/jna.jar JNA_AAR=$T/jna.aar \
    sh "$S" "$1" 2>&1); rc=$?
  if [ -f "$T/reached" ]; then got=passed; elif [ $rc = 3 ]; then got=refused; else got="exit $rc"; fi
  [ "$got" = "$3" ] && s=ok || { s=FAIL; fail=1; }
  printf '%-4s %-8s nproc %-5s %s (exit %s)%s\n' "$s" "$1" "'$2'" "$got" "$rc" \
    "$([ "$got" = refused ] && echo ": $(echo "$out" | tail -1)")"
}
for m in load api-load; do
  for n in 1 0 "" x; do cell $m "$n" refused; done
  for n in 2 4; do cell $m $n passed; done
done
cell harness 1 passed
cell api 1 passed
[ $fail = 0 ] && { echo "GUARD TEST GREEN"; exit 0; } || { echo "GUARD TEST RED"; exit 1; }
