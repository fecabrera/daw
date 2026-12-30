#!/bin/sh
set -eu

notices_dir=$(cd "$(dirname "$0")/appimage" && pwd)
mkdir -p "${1:?Pass the AppImage tools directory.}"
cd "$1"
mkdir -p runtime-sources

download() {
  curl --fail --silent --show-error --location --retry 3 "$1" --output "$2"
  printf '%s  %s\n' "$3" "$2" | sha256sum -c -
}

# Verify ARM assets against the digest for the exact tagged release.
release_digest() {
  curl --fail --silent --show-error --location --retry 3 \
    "https://api.github.com/repos/AppImage/$1/releases/tags/$2" -o "$1.json" || exit 1
  python3 - "$1.json" "$3" <<'PYTHON'
import json
import re
import sys

with open(sys.argv[1]) as manifest:
    digest, = (asset["digest"] for asset in json.load(manifest)["assets"]
               if asset["name"] == sys.argv[2])
if not re.fullmatch(r"sha256:[0-9a-f]{64}", digest):
    sys.exit("Missing release SHA-256")
print(digest[7:])
PYTHON
}

arch=$(uname -m)
case "$arch" in
  x86_64)
    tool_hash=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    runtime_hash=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
    ;;
  aarch64)
    tool_hash=$(release_digest appimagetool 1.9.1 appimagetool-aarch64.AppImage)
    runtime_hash=$(release_digest type2-runtime 20251108 runtime-aarch64)
    ;;
  *) echo "Unsupported AppImage architecture: $arch" >&2; exit 2 ;;
esac
download "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$arch.AppImage" \
  appimagetool "$tool_hash"
download "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$arch" \
  "runtime-$arch" "$runtime_hash"
chmod 755 appimagetool

# Include the launcher sources, relink guide, and static library notices.
cd runtime-sources
download https://codeload.github.com/AppImage/type2-runtime/tar.gz/refs/tags/20251108 \
  type2-runtime-20251108.tar.gz 4c4f6df4647c9f01f871d7edd3716d8aeeffda9d22ffbebe3fccd95a6ab52c95
download https://github.com/libfuse/libfuse/releases/download/fuse-3.15.0/fuse-3.15.0.tar.xz \
  fuse-3.15.0.tar.xz 70589cfd5e1cff7ccd6ac91c86c01be340b227285c5e200baa284e401eea2ca0
download https://github.com/vasi/squashfuse/archive/0.5.2.tar.gz \
  squashfuse-0.5.2.tar.gz db0238c5981dabbd80ee09ae15387f390091668ca060a7bc38047912491443d3
tar -xOf type2-runtime-20251108.tar.gz type2-runtime-20251108/LICENSE > type2-runtime-LICENSE.txt
tar -xOf fuse-3.15.0.tar.xz fuse-3.15.0/LICENSE > libfuse-LICENSE.txt
tar -xOf squashfuse-0.5.2.tar.gz squashfuse-0.5.2/LICENSE > squashfuse-LICENSE.txt
cp "$notices_dir/Zstandard-1.5.6-LICENSE.txt" "$notices_dir/musl-1.2.5-COPYRIGHT.txt" .
cp "$notices_dir/RELINK.md" .
