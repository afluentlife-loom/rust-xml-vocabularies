#!/bin/sh
# cl plan-0221: xpath-ffi for Android — the shared library for the four
# ABIs, built with the NDK's clang as linker (.cargo/config.toml names them;
# no cargo-ndk), and an AAR zipped by hand (no Gradle): AndroidManifest.xml,
# classes.jar (uniffi's Kotlin binding, compiled against JNA), an empty
# R.txt and jni/<abi>/libxpath_ffi.so. Out: target/android/xpath-ffi.aar.
#
#   crates/xpath-ffi/android/build.sh
#
# ANDROID_NDK_HOME names the NDK (default: the newest under
# ~/Library/Android/sdk/ndk); JNA the JNA jar the binding compiles against
# (default ~/.local/share/jna/jna-5.17.0.jar); kotlinc from PATH.
set -e
W=$(cd "$(dirname "$0")/../../.." && pwd)
D=$W/crates/xpath-ffi/android
cd "$W"
NDK=${ANDROID_NDK_HOME:-$(ls -d "$HOME"/Library/Android/sdk/ndk/* 2>/dev/null | sort -V | tail -1)}
[ -d "$NDK" ] || { echo "no NDK (set ANDROID_NDK_HOME)" >&2; exit 2; }
JNA=${JNA:-$HOME/.local/share/jna/jna-5.17.0.jar}
[ -f "$JNA" ] || { echo "no JNA jar at $JNA" >&2; exit 2; }
export JAVA_HOME=${JAVA_HOME:-/opt/homebrew/opt/openjdk}
case $(uname) in Darwin) host=darwin-x86_64 ;; *) host=linux-x86_64 ;; esac
PATH=$NDK/toolchains/llvm/prebuilt/$host/bin:$PATH
O=$W/target/android
rm -rf "$O" && mkdir -p "$O/aar"
for pair in aarch64-linux-android:arm64-v8a armv7-linux-androideabi:armeabi-v7a \
            i686-linux-android:x86 x86_64-linux-android:x86_64; do
  t=${pair%%:*}; abi=${pair#*:}
  cargo build -q -p weft-xpath-ffi --release --target $t
  mkdir -p "$O/aar/jni/$abi"
  cp "$W/target/$t/release/libxpath_ffi.so" "$O/aar/jni/$abi/"
done
# the binding from the host's library (the interface is the same on every
# target); this crate's uniffi.toml renames what Kotlin cannot declare
cargo build -q -p weft-xpath-ffi --release
case $(uname) in Darwin) lib=$W/target/release/libxpath_ffi.dylib ;; *) lib=$W/target/release/libxpath_ffi.so ;; esac
cargo run -q -p uniffi-bindgen -- generate --library "$lib" --language kotlin --out-dir "$O/kotlin" --no-format
kotlinc "$O/kotlin/uniffi/xpath_ffi/xpath_ffi.kt" -cp "$JNA" -d "$O/aar/classes.jar" > "$O/kotlinc.log" 2>&1 \
  || { grep -v '^warning:' "$O/kotlinc.log"; exit 1; }
cp "$D/AndroidManifest.xml" "$O/aar/"
: > "$O/aar/R.txt"
(cd "$O/aar" && zip -q -r -X ../xpath-ffi.aar AndroidManifest.xml R.txt classes.jar jni)
cp "$D/README.md" "$O/"
echo "built $O/xpath-ffi.aar"
