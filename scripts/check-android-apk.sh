#!/usr/bin/env bash
#
# Sanity-check an Android APK produced by `cargo apk2`.
#
# Usage:
#   scripts/check-android-apk.sh <apk> <expected-version> [expected-package]
#
# Verifies the signed package metadata (`aapt2 dump badging`), the signature
# (`apksigner verify`), the native payload for every supported ABI and the
# presence of the `NativeActivity` entry point.

set -euo pipefail

if [ "$#" -lt 2 ]; then
    echo "usage: $0 <apk> <expected-version> [expected-package]" >&2
    exit 2
fi

apk="$1"
version="$2"
package="${3:-io.github.albanysiswanto.livechat}"

fail() {
    echo "error: $*" >&2
    exit 1
}

[ -f "$apk" ] || fail "$apk does not exist"

sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"

# Prefer the newest build-tools installed in the SDK; fall back to PATH.
find_tool() {
    local name="$1" found=""
    if [ -n "$sdk" ] && [ -d "$sdk/build-tools" ]; then
        found="$(find "$sdk/build-tools" -maxdepth 2 -type f -name "$name" 2>/dev/null \
            | sort -V | tail -n 1 || true)"
    fi
    if [ -z "$found" ]; then
        found="$(command -v "$name" 2>/dev/null || true)"
    fi
    if [ -z "$found" ]; then
        fail "cannot find $name (set ANDROID_HOME or install Android build-tools)"
    fi
    printf '%s\n' "$found"
}

aapt2="$(find_tool aapt2)"
apksigner="$(find_tool apksigner)"

badging="$("$aapt2" dump badging "$apk")"

expect() {
    local description="$1" pattern="$2"
    if ! grep -Eq -- "$pattern" <<<"$badging"; then
        echo "--- aapt2 dump badging ---" >&2
        printf '%s\n' "$badging" >&2
        fail "$description (expected /$pattern/)"
    fi
}

expect "package id must be $package" \
    "^package: name='${package//./\\.}'"
expect "versionName must be $version" \
    "^package: .*versionName='${version//./\\.}'"
expect "versionCode must be present" \
    "^package: .*versionCode='[0-9]+'"
# build-tools 34 prints `sdkVersion`, build-tools 35+ print `minSdkVersion`.
expect "minSdkVersion must be 24" \
    "^(minSdkVersion|sdkVersion):'24'"
expect "targetSdkVersion must be 34" \
    "^targetSdkVersion:'34'"
expect "application label must be Live Chat Reader" \
    "^application-label:'Live Chat Reader'"
expect "launcher activity must be NativeActivity" \
    "^launchable-activity: name='android\\.app\\.NativeActivity'"
expect "INTERNET permission not declared" \
    "^uses-permission: name='android\\.permission\\.INTERNET'"

native_line="$(grep -E '^native-code:' <<<"$badging" || true)"
[ -n "$native_line" ] || fail "APK declares no native-code ABIs"
for abi in arm64-v8a armeabi-v7a x86_64; do
    grep -Fq "'$abi'" <<<"$native_line" \
        || fail "APK is missing native-code ABI '$abi' (got: $native_line)"
done

listing="$(unzip -Z1 "$apk")"
for abi in arm64-v8a armeabi-v7a x86_64; do
    grep -Fxq "lib/$abi/liblive_chat_android.so" <<<"$listing" \
        || fail "APK is missing lib/$abi/liblive_chat_android.so"
    grep -Fxq "lib/$abi/libc++_shared.so" <<<"$listing" \
        || fail "APK is missing lib/$abi/libc++_shared.so"
done

signature="$("$apksigner" verify --verbose "$apk" 2>&1)" \
    || fail "apksigner verify failed:
$signature"
grep -Eq '^Verifies$' <<<"$signature" || fail "apksigner did not report Verifies"
grep -Eq '^Verified using v2 scheme \(APK Signature Scheme v2\): true$' <<<"$signature" \
    || fail "APK is not signed with the v2 signature scheme"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
unzip -p "$apk" lib/arm64-v8a/liblive_chat_android.so >"$tmp/lib.so"
if command -v nm >/dev/null 2>&1; then
    symbols="$(nm -D "$tmp/lib.so" 2>/dev/null || true)"
    if [ -n "$symbols" ]; then
        grep -Eq ' [TtWw] ANativeActivity_onCreate$' <<<"$symbols" \
            || fail "liblive_chat_android.so does not export ANativeActivity_onCreate"
        grep -Eq ' [TtWw] android_main$' <<<"$symbols" \
            || fail "liblive_chat_android.so does not contain android_main"
    fi
fi

echo "ok: $apk (package=$package version=$version, ABIs=arm64-v8a/armeabi-v7a/x86_64, signature verified)"
