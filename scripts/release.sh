#!/usr/bin/env bash
set -euo pipefail
ROOT=/workspace/bodysor
OUT="$ROOT/release"
. /workspace/vicex-trainer/env.sh
WIN_RUSTFLAGS="$RUSTFLAGS"
export BODYSOR_UPDATE_REPO="${BODYSOR_UPDATE_REPO:-piwadev/bodySOR}"

if [[ ${1:-} ]]; then
  echo "$1" > "$ROOT/VERSION"
fi
VER=$(tr -d '[:space:]' < "$ROOT/VERSION" | sed 's/^[vV]//')
TAG="v$VER"
echo "=== Building bodySOR $TAG ==="

cd "$ROOT"

# 1. Run host Linux unit tests (unset Windows RUSTFLAGS so host cc links cleanly)
RUSTFLAGS="" cargo test -p bodysor-core

# 2. Render offline UI previews
RUSTFLAGS="" cargo run -p bodysor-core --example render_previews

# 3. Build Windows x86_64 MSVC bodySOR.dll
RUSTFLAGS="$WIN_RUSTFLAGS" cargo build --release --target x86_64-pc-windows-msvc -p bodysor-dll
mkdir -p "$ROOT/target/release"
cp -f "$ROOT/target/x86_64-pc-windows-msvc/release/bodySOR.dll" "$ROOT/target/release/bodySOR.dll"

# 4. Build Windows x86_64 MSVC bodySOR-Injector.exe (embeds bodySOR.dll)
RUSTFLAGS="$WIN_RUSTFLAGS" cargo build --release --target x86_64-pc-windows-msvc -p bodysor-injector

mkdir -p "$OUT"
cp -f "$ROOT/target/x86_64-pc-windows-msvc/release/bodySOR-Injector.exe" "$OUT/bodySOR-Injector.exe"
cp -f "$ROOT/README.txt" "$OUT/README.txt"

SHA=$(sha256sum "$OUT/bodySOR-Injector.exe" | awk '{print $1}')

NOTES=$(python3 - "$ROOT/CHANGELOG.md" "$TAG" <<'PY'
import sys, pathlib
md = pathlib.Path(sys.argv[1]).read_text()
tag = sys.argv[2]
out, cap = [], False
for line in md.splitlines():
    if line.startswith("## "):
        if cap: break
        if line[3:].startswith(tag):
            cap = True
            continue
    elif cap:
        out.append(line)
print("\n".join(out).strip())
PY
)

python3 - "$OUT" "$TAG" "$SHA" "$NOTES" <<'PY'
import json, sys, pathlib
out, tag, sha, notes = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4]
man = {
  "version": tag,
  "notes": notes,
  "files": [
    {"name": "bodySOR-Injector.exe", "sha256": sha},
  ],
}
(out / "manifest.json").write_text(json.dumps(man, indent=2) + "\n")
(out / "RELEASE_NOTES.md").write_text(f"# bodySOR {tag}\n\n{notes}\n")
PY

STAGE=$(mktemp -d)
cp -f "$OUT/bodySOR-Injector.exe" "$OUT/README.txt" "$OUT/manifest.json" "$OUT/RELEASE_NOTES.md" "$STAGE/"
( cd "$STAGE" && zip -0 -r "$OUT/bodySOR-${TAG}-windows.zip" . )
rm -rf "$STAGE"

STAGE=$(mktemp -d)
cp -f "$OUT/bodySOR-Injector.exe" "$OUT/manifest.json" "$STAGE/"
( cd "$STAGE" && zip -0 -r "$OUT/bodySOR-${TAG}-update.zip" . )
rm -rf "$STAGE"

echo "=== bodySOR $TAG build complete ==="
ls -lh "$OUT"/bodySOR-Injector.exe "$OUT"/manifest.json "$OUT"/bodySOR-${TAG}-*.zip
