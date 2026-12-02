#!/bin/sh
# plan-0213 S3: the uniffi bindings generated and the Swift one proved on
# macOS. Builds xpath-ffi (release), generates the Swift and Kotlin bindings
# into target/uniffi/, compiles the Swift binding as a module of its own
# (XPathFFI) and swift/harness.swift against it, and runs the harness. The
# Kotlin binding is generated only here: kotlin/run.sh compiles and runs it
# (cl plan-0221), and apple/build.sh packages the Swift one.
#
#   crates/xpath-ffi/swift/run.sh        # from anywhere; exit 0 when GREEN
set -e
W=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$W"
cargo build -q -p weft-xpath-ffi --release
L=$W/target/release
O=$W/target/uniffi
rm -rf "$O" && mkdir -p "$O/build"
for lang in swift kotlin; do
  cargo run -q -p uniffi-bindgen -- generate \
    --library "$L/libxpath_ffi.dylib" --language $lang --out-dir "$O/$lang" --no-format
done
B=$O/swift
cd "$O/build"
swiftc -emit-library -emit-module -module-name XPathFFI -parse-as-library \
  -Xcc -fmodule-map-file="$B/xpath_ffiFFI.modulemap" -I "$B" -L "$L" -lxpath_ffi \
  "$B/xpath_ffi.swift" -o libXPathFFI.dylib
swiftc "$W/crates/xpath-ffi/swift/harness.swift" -I . -Xcc -fmodule-map-file="$B/xpath_ffiFFI.modulemap" -I "$B" \
  -L . -lXPathFFI -L "$L" -lxpath_ffi -o harness
DYLD_LIBRARY_PATH=".:$L" ./harness
