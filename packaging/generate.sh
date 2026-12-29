#!/usr/bin/env bash
# Fills the templates with the version and the checksums of a release.
#   packaging/generate.sh <version> <SHA256SUMS> <folder>
set -euo pipefail
version=$1
sums=$2
out=$3
root=$(dirname "$0")

sum() {
  local found
  found=$(awk -v name="telescope-rs-v$version-$1" '$2 == name { print $1 }' "$sums")
  test -n "$found" || { echo "no checksum of $1 in $sums" >&2; exit 1; }
  echo "$found"
}

x64=$(sum x86_64-unknown-linux-gnu.tar.gz)
arm=$(sum aarch64-unknown-linux-gnu.tar.gz)
windows=$(sum x86_64-pc-windows-msvc.zip | tr '[:lower:]' '[:upper:]')

fill() {
  sed -e "s/@VERSION@/$version/g" -e "s/@SHA_LINUX_X64@/$x64/g" \
    -e "s/@SHA_LINUX_ARM@/$arm/g" -e "s/@SHA_WINDOWS@/$windows/g" "$1" >"$2"
}

mkdir -p "$out/aur" "$out/winget"
fill "$root/aur/PKGBUILD" "$out/aur/PKGBUILD"
fill "$root/aur/SRCINFO" "$out/aur/.SRCINFO"
for file in "$root"/winget/*.yaml; do
  fill "$file" "$out/winget/$(basename "$file")"
done
