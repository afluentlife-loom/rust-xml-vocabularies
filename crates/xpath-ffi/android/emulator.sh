#!/bin/sh
# cl plan-0236: xpath-ffi on an Android emulator, no Gradle and no APK —
# the Kotlin harness (kotlin/Harness.kt over uniffi's binding) dexed with the
# Kotlin runtime and JNA's classes by the build-tools' d8 and run by
# app_process, beside the .so for the device's ABI and the libjnidispatch.so
# from JNA's Android AAR (its jar's natives are desktop builds: bionic refuses
# them); and the port's tests/api.rs cross-built and run by adb.
#
#   crates/xpath-ffi/android/emulator.sh boot           # $AVD headless on $PORT, waits for boot
#   crates/xpath-ffi/android/emulator.sh harness        # the Kotlin harness on ART, 17 checks
#   crates/xpath-ffi/android/emulator.sh load [RUNS]    # the harness's load mode, RUNS times (5)
#   crates/xpath-ffi/android/emulator.sh api            # tests/api.rs, whole
#   crates/xpath-ffi/android/emulator.sh api-load [RUNS]  # its kernel-lock load test, RUNS times (10)
#   crates/xpath-ffi/android/emulator.sh stop
#
# load and api-load are the kernel lock's concurrency check, and they are
# REFUSED (exit 3, before anything is built) unless the device's nproc is a
# number above 1: on one vCPU they pass with the lock removed (cl plan-0221
# F8), a false green (cl plan-0308, David's decision 478; the Medium_Phone
# AVD is one-core). harness's 64-thread check is correctness only, and runs
# anywhere; crates/xpath-ffi/android/guard-test.sh checks the refusal over a
# faked device report.
#
# AVD the AVD to boot (default xpath-ffi-4core: the lock's load test needs
# more than one vCPU — on one it passes with the lock removed); PORT its
# console port (default 5560), and ANDROID_SERIAL defaults to emulator-$PORT;
# ANDROID_HOME the SDK (default ~/Library/Android/sdk); ANDROID_NDK_HOME the
# NDK (default its newest); BUILD_TOOLS the build-tools (default the newest);
# JNA the JNA jar, JNA_AAR JNA's Android AAR (default jna-5.17.0.{jar,aar}
# under ~/.local/share/jna); kotlinc from PATH. Exit 0 when every run is GREEN.
set -e
W=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$W"
SDK=${ANDROID_HOME:-$HOME/Library/Android/sdk}
AVD=${AVD:-xpath-ffi-4core}
PORT=${PORT:-5560}
export ANDROID_SERIAL=${ANDROID_SERIAL:-emulator-$PORT}
ADB=$SDK/platform-tools/adb
R=/data/local/tmp/xpath-ffi
O=$W/target/android-run

booted() { [ "$($ADB shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; }

case ${1:-harness} in
  boot)
    booted && { echo "$ANDROID_SERIAL already up"; exit 0; }
    mkdir -p "$O"
    nohup "$SDK/emulator/emulator" -avd "$AVD" -port "$PORT" -no-window -no-audio -no-boot-anim -no-snapshot-save \
      > "$O/emulator.log" 2>&1 &
    "$ADB" wait-for-device
    n=0; until booted; do n=$((n + 1)); [ $n -gt 200 ] && { echo "$AVD: no boot" >&2; exit 1; }; sleep 2; done
    echo "$AVD up as $ANDROID_SERIAL: nproc $($ADB shell nproc | tr -d '\r'), $($ADB shell getprop ro.product.cpu.abi | tr -d '\r')"
    exit 0 ;;
  stop) "$ADB" emu kill; exit 0 ;;
  harness|load|api|api-load) ;;
  *) echo "usage: $0 boot|harness|load [RUNS]|api|api-load [RUNS]|stop" >&2; exit 2 ;;
esac

booted || { echo "$ANDROID_SERIAL is not up (emulator.sh boot)" >&2; exit 2; }
case $1 in load|api-load)
  cores=$($ADB shell nproc 2>/dev/null | tr -d '\r')
  case $cores in *[!0-9]*|'') n=0 ;; *) n=$cores ;; esac
  [ "$n" -gt 1 ] || { echo "$ANDROID_SERIAL reports nproc '$cores': $1 is the kernel lock's concurrency check and passes on one vCPU with the lock removed; refused (boot a multi-core AVD, e.g. AVD=xpath-ffi-4core)" >&2; exit 3; } ;;
esac
abi=$($ADB shell getprop ro.product.cpu.abi | tr -d '\r')
case $abi in
  arm64-v8a) t=aarch64-linux-android ;; armeabi-v7a) t=armv7-linux-androideabi ;;
  x86) t=i686-linux-android ;; x86_64) t=x86_64-linux-android ;;
  *) echo "no rustup target for ABI $abi" >&2; exit 2 ;;
esac
NDK=${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -1)}
[ -d "$NDK" ] || { echo "no NDK (set ANDROID_NDK_HOME)" >&2; exit 2; }
case $(uname) in Darwin) host=darwin-x86_64 ;; *) host=linux-x86_64 ;; esac
PATH=$NDK/toolchains/llvm/prebuilt/$host/bin:$PATH
"$ADB" shell "mkdir -p $R"

# run CMD RUNS: CMD on the device RUNS times, a line a run, then the tally
runs() {
  pass=0; fail=0; i=0
  while [ $i -lt "$2" ]; do
    i=$((i + 1))
    if out=$("$ADB" shell "cd $R && $1" 2>&1); then pass=$((pass + 1)); s=GREEN; else s="RED (exit $?)"; fail=$((fail + 1)); fi
    echo "run $i: $s; $(echo "$out" | grep -E 'test result|GREEN|RED|panicked|fault|Abort|Killed|Error|evaluation' | tr -d '\r' | head -3 | tr '\n' ' ')"
  done
  echo "$abi, nproc $($ADB shell nproc | tr -d '\r'): $2 runs, pass $pass, fail $fail"
  [ $fail = 0 ]
}

case $1 in
  api|api-load)
    cargo test -q -p weft-xpath-ffi --release --target $t --test api --no-run
    bin=$(ls -t "$W/target/$t/release/deps"/api-* | grep -v '\.d$' | head -1)
    "$ADB" push -q "$bin" $R/api
    if [ "$1" = api ]; then "$ADB" shell "cd $R && ./api"; exit; fi
    runs "./api --exact the_kernel_lock_holds_under_load" "${2:-10}"
    exit ;;
esac

# the Kotlin harness: the .so for the ABI, the binding from the host's
# library (the interface is the same on every target; uniffi.toml read),
# kotlinc with the Kotlin runtime, d8 with JNA's classes
JNA=${JNA:-$HOME/.local/share/jna/jna-5.17.0.jar}
JNA_AAR=${JNA_AAR:-$HOME/.local/share/jna/jna-5.17.0.aar}
[ -f "$JNA" ] || { echo "no JNA jar at $JNA" >&2; exit 2; }
[ -f "$JNA_AAR" ] || { echo "no JNA Android AAR at $JNA_AAR" >&2; exit 2; }
BT=${BUILD_TOOLS:-$(ls -d "$SDK"/build-tools/* 2>/dev/null | sort -V | tail -1)}
export JAVA_HOME=${JAVA_HOME:-/opt/homebrew/opt/openjdk}
export PATH=$JAVA_HOME/bin:$PATH
cargo build -q -p weft-xpath-ffi --release --target $t
cargo build -q -p weft-xpath-ffi --release
case $(uname) in Darwin) lib=$W/target/release/libxpath_ffi.dylib ;; *) lib=$W/target/release/libxpath_ffi.so ;; esac
rm -rf "$O/kotlin" "$O/jna" && mkdir -p "$O/kotlin" "$O/jna"
cargo run -q -p uniffi-bindgen -- generate --library "$lib" --language kotlin --out-dir "$O/kotlin" --no-format
kotlinc "$O/kotlin/uniffi/xpath_ffi/xpath_ffi.kt" "$W/crates/xpath-ffi/kotlin/Harness.kt" \
  -cp "$JNA" -include-runtime -d "$O/harness.jar" > "$O/kotlinc.log" 2>&1 \
  || { grep -v '^warning:' "$O/kotlinc.log"; echo "KOTLIN HARNESS RED: kotlinc"; exit 1; }
(cd "$O/jna" && unzip -q -o "$JNA_AAR" classes.jar "jni/$abi/libjnidispatch.so")
"$BT/d8" --release --min-api 24 --output "$O/classes.jar" "$O/harness.jar" "$O/jna/classes.jar"
"$ADB" push -q "$O/classes.jar" $R/classes.jar
"$ADB" push -q "$O/jna/jni/$abi/libjnidispatch.so" $R/libjnidispatch.so
"$ADB" push -q "$W/target/$t/release/libxpath_ffi.so" $R/libxpath_ffi.so
# JNA finds libjnidispatch and xpath_ffi by System.loadLibrary's path: the
# class loader's linker namespace searches java.library.path
kt="CLASSPATH=$R/classes.jar app_process -Djava.library.path=$R /system/bin HarnessKt"
if [ "$1" = harness ]; then "$ADB" shell "cd $R && $kt"; exit; fi
runs "$kt load" "${2:-5}"
