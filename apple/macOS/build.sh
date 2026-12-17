#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "${SCRIPT_DIR}/../.." && pwd)"

export TMPDIR="${PROJECT_DIR}/tmp"
mkdir -p "${TMPDIR}" "${TMPDIR}/swift-cache"

KIT_DIR="${PROJECT_DIR}/apple/ChinglishKit"
KIT_BUILD="${KIT_DIR}/.build"
mkdir -p "${KIT_BUILD}"

FFI_LIB="${PROJECT_DIR}/target/release/libchinglish_ffi.a"
DICT_FILE="${PROJECT_DIR}/data/compiled/chinglish.ckdict"

if [[ ! -f "${FFI_LIB}" ]]; then
  echo "Building chinglish-ffi staticlib..."
  cargo build --release --manifest-path "${PROJECT_DIR}/Cargo.toml" -p chinglish-ffi
fi

if [[ ! -f "${DICT_FILE}" ]]; then
  echo "ERROR: ${DICT_FILE} not found. Run 'make dict' first." >&2
  exit 1
fi

echo "Building ChinglishKit..."
swiftc -O \
  -module-cache-path "${TMPDIR}/swift-cache" \
  -module-name ChinglishKit \
  -emit-module -emit-library -static \
  -emit-module-path "${KIT_BUILD}/ChinglishKit.swiftmodule" \
  -Xcc -fmodule-map-file="${KIT_DIR}/Sources/CChinglish/module.modulemap" \
  -I "${KIT_DIR}/Sources/CChinglish/include" \
  -o "${KIT_BUILD}/libChinglishKit.a" \
  "${KIT_DIR}/Sources/ChinglishKit"/*.swift

APP_DIR="${SCRIPT_DIR}/build/ChinglishKeyboard.app"
rm -rf "${APP_DIR}"
mkdir -p "${APP_DIR}/Contents/MacOS" "${APP_DIR}/Contents/Resources"

cp "${SCRIPT_DIR}/Resources/Info.plist" "${APP_DIR}/Contents/Info.plist"
cp -R "${SCRIPT_DIR}/Resources/"*.lproj "${APP_DIR}/Contents/Resources/"
cp "${DICT_FILE}" "${APP_DIR}/Contents/Resources/chinglish.ckdict"

echo "Generating macOS icons..."
ICON_GEN_BIN="${TMPDIR}/generate_icons"
swiftc -O \
  -module-cache-path "${TMPDIR}/swift-cache" \
  -framework Cocoa \
  -o "${ICON_GEN_BIN}" \
  "${SCRIPT_DIR}/Scripts/generate_icons.swift"
"${ICON_GEN_BIN}" "${APP_DIR}/Contents/Resources"

echo "Building ChinglishKeyboard.app..."
swiftc -O \
  -module-cache-path "${TMPDIR}/swift-cache" \
  -I "${KIT_BUILD}" \
  -Xcc -fmodule-map-file="${KIT_DIR}/Sources/CChinglish/module.modulemap" \
  -I "${KIT_DIR}/Sources/CChinglish/include" \
  -L "${KIT_BUILD}" \
  -L "${PROJECT_DIR}/target/release" \
  -lChinglishKit \
  -lchinglish_ffi \
  -framework Cocoa \
  -framework InputMethodKit \
  -o "${APP_DIR}/Contents/MacOS/ChinglishKeyboard" \
  "${SCRIPT_DIR}/Sources"/*.swift

plutil -lint "${APP_DIR}/Contents/Info.plist"
for strings_file in "${APP_DIR}/Contents/Resources/"*.lproj/InfoPlist.strings; do
  plutil -lint "${strings_file}"
done
codesign --force --deep --sign - "${APP_DIR}"
codesign --verify --verbose=2 "${APP_DIR}"

echo "Built ${APP_DIR}"
