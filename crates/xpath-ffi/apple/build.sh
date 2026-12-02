#!/bin/sh
# cl plan-0221: xpath-ffi for Apple platforms — the static library for
# macOS (arm64), iOS (arm64) and the iOS simulator (arm64), joined with
# uniffi's C header into an xcframework, and a SwiftPM package around it
# and the generated Swift binding, assembled in target/apple/XPathFFI.
#
#   crates/xpath-ffi/apple/build.sh         # build and assemble the package
#   crates/xpath-ffi/apple/build.sh test    # and run the harness: macOS
#                                           # (swift run) and the XCTest in
#                                           # the iOS simulator; exit 0 GREEN
#
# SIM names the simulator (default: the first available iPhone of the
# newest iOS runtime). Only the arm64 slices: x86_64-apple-ios and
# x86_64-apple-darwin are not installed rustup targets here, so Intel Macs
# and the x86_64 simulator are not served.
set -e
W=$(cd "$(dirname "$0")/../../.." && pwd)
A=$W/crates/xpath-ffi/apple
cd "$W"
for t in aarch64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim; do
  cargo build -q -p weft-xpath-ffi --release --target $t
done
O=$W/target/apple
P=$O/XPathFFI
rm -rf "$O" && mkdir -p "$O/headers" "$P/Sources/XPathFFI" "$P/Sources/Harness"
cargo run -q -p uniffi-bindgen -- generate \
  --library "$W/target/aarch64-apple-darwin/release/libxpath_ffi.dylib" \
  --language swift --out-dir "$O/swift" --no-format
# a binary target's clang module is found by the name module.modulemap;
# uniffi writes xpath_ffiFFI.modulemap, and the generated Swift imports
# xpath_ffiFFI only `#if canImport' it
cp "$O/swift/xpath_ffiFFI.h" "$O/headers/"
cp "$O/swift/xpath_ffiFFI.modulemap" "$O/headers/module.modulemap"
xcodebuild -create-xcframework \
  -library "$W/target/aarch64-apple-darwin/release/libxpath_ffi.a" -headers "$O/headers" \
  -library "$W/target/aarch64-apple-ios/release/libxpath_ffi.a" -headers "$O/headers" \
  -library "$W/target/aarch64-apple-ios-sim/release/libxpath_ffi.a" -headers "$O/headers" \
  -output "$P/xpath_ffiFFI.xcframework" > /dev/null
cp "$A/Package.swift" "$A/README.md" "$P/"
cp "$O/swift/xpath_ffi.swift" "$P/Sources/XPathFFI/"
cp "$W/crates/xpath-ffi/swift/harness.swift" "$P/Sources/Harness/main.swift"
cp -R "$A/Tests" "$P/"
echo "assembled $P"
[ "${1:-}" = test ] || exit 0

cd "$P"
swift run -q -c release Harness
if [ -z "$SIM" ]; then
  SIM=$(xcrun simctl list devices available -j | /usr/bin/python3 -I -c '
import json, sys
d = json.load(sys.stdin)["devices"]
rs = sorted((k for k in d if ".iOS-" in k), key=lambda k: [int(x) for x in k.rsplit(".iOS-", 1)[1].split("-")])
for r in reversed(rs):
    for dev in d[r]:
        if dev["name"].startswith("iPhone"):
            print(dev["udid"]); sys.exit()')
fi
rc=0
xcodebuild test -scheme XPathFFI-Package -destination "platform=iOS Simulator,id=$SIM" \
  -derivedDataPath "$O/derived" > "$O/xctest.log" 2>&1 || rc=$?
grep -E '^(ok|FAIL) |Executed [0-9]+ tests' "$O/xctest.log" | sort -u
[ $rc = 0 ] || { echo "XCTEST RED on simulator $SIM (exit $rc; $O/xctest.log)"; exit 1; }
echo "XCTEST GREEN on simulator $SIM"
# a device has no runner here: the test bundle is linked against the
# ios-arm64 slice, unsigned, and not run
xcodebuild build-for-testing -scheme XPathFFI-Package -destination generic/platform=iOS \
  -derivedDataPath "$O/derived" CODE_SIGNING_ALLOWED=NO > "$O/device.log" 2>&1 \
  || { echo "iOS DEVICE LINK RED ($O/device.log)"; exit 1; }
echo "iOS device: the test bundle linked (arm64, unsigned, not run)"
