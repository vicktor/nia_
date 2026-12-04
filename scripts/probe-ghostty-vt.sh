#!/bin/bash
# SPDX-License-Identifier: MPL-2.0
set -euo pipefail
cd "$(dirname "$0")/.."
probe_dir="$PWD/.build/ghostty-evaluation"
archive="$probe_dir/ghostty-vt-1.0.2.xcframework.zip"
mkdir -p "$probe_dir"
if [[ ! -f "$archive" ]]; then
    curl --fail --location --retry 2 --output "$archive.tmp" \
        https://release.files.ghostty.org/libghostty-vt/1.0.2/ghostty-vt-1.0.2.xcframework.zip
    mv "$archive.tmp" "$archive"
fi
python3 - "$archive" "$probe_dir" <<'PY'
import hashlib, pathlib, sys, zipfile
archive, destination = map(pathlib.Path, sys.argv[1:])
expected = "15477209ce86ad1c944f217e925c84acf796ecc51aba7a935aaa1a7769890bd6"
if hashlib.sha256(archive.read_bytes()).hexdigest() != expected:
    raise SystemExit("libghostty-vt checksum mismatch")
with zipfile.ZipFile(archive) as source:
    for name in source.namelist():
        path = pathlib.PurePosixPath(name)
        if path.is_absolute() or ".." in path.parts:
            raise SystemExit("Unsafe archive path")
    source.extractall(destination)
PY
framework="$probe_dir/ghostty-vt.xcframework/macos-arm64_x86_64"
cc -std=c11 -Wall -Wextra -Werror -I "$framework/Headers" \
    experiments/ghostty-vt/probe.c "$framework/libghostty-vt.a" \
    -o "$probe_dir/probe"
"$probe_dir/probe"
