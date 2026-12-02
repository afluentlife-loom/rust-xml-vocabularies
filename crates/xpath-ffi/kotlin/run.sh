#!/bin/sh
# cl plan-0221: the Kotlin binding proved on the host — xpath-ffi built for
# this machine (release), uniffi's Kotlin binding generated (with this
# crate's uniffi.toml), compiled with kotlinc against JNA, and Harness.kt
# (plan-0213's Swift harness, ported) run on the JVM over the library
# through JNA.
#
#   crates/xpath-ffi/kotlin/run.sh      # exit 0 when GREEN
#   crates/xpath-ffi/kotlin/run.sh load # the kernel lock's load test (cl plan-0236)
#
# JNA names the JNA jar (default ~/.local/share/jna/jna-5.17.0.jar);
# JAVA_HOME the JDK (default Homebrew's openjdk); kotlinc from PATH.
set -e
W=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$W"
JNA=${JNA:-$HOME/.local/share/jna/jna-5.17.0.jar}
export JAVA_HOME=${JAVA_HOME:-/opt/homebrew/opt/openjdk}
[ -f "$JNA" ] || { echo "no JNA jar at $JNA" >&2; exit 2; }
cargo build -q -p weft-xpath-ffi --release
L=$W/target/release
case $(uname) in Darwin) lib=$L/libxpath_ffi.dylib ;; *) lib=$L/libxpath_ffi.so ;; esac
O=$W/target/kotlin
rm -rf "$O" && mkdir -p "$O"
cargo run -q -p uniffi-bindgen -- generate --library "$lib" --language kotlin --out-dir "$O/src" --no-format
kotlinc "$O/src/uniffi/xpath_ffi/xpath_ffi.kt" "$W/crates/xpath-ffi/kotlin/Harness.kt" \
  -cp "$JNA" -include-runtime -d "$O/harness.jar" > "$O/kotlinc.log" 2>&1 \
  || { grep -v '^warning:' "$O/kotlinc.log"; echo "KOTLIN HARNESS RED: kotlinc"; exit 1; }
"$JAVA_HOME/bin/java" --enable-native-access=ALL-UNNAMED -Djna.library.path="$L" -cp "$O/harness.jar:$JNA" HarnessKt "$@"
