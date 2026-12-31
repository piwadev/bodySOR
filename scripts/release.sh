#!/usr/bin/env bash
set -euo pipefail
ROOT=/workspace/bodysor
SRC=$ROOT/src-tree
TRAINER="$SRC/CptnTrainer-src/Trainer src"
INJ="$SRC/CptnTrainer-src/DLL Injector"
OUT=$ROOT/release
. /workspace/vicex-trainer/env.sh

if [[ ${1:-} ]]; then
  echo "$1" > "$ROOT/VERSION"
fi
VER=$(tr -d '[:space:]' < "$ROOT/VERSION" | sed 's/^[vV]//')
TAG="v$VER"
echo "Building bodySOR $TAG"

# Stop before building if the current version has no changelog entries
if ! awk -v tag="$TAG" '
  /^## / { if (active) exit; active = (index(substr($0, 4), tag) == 1); next }
  active && /^- +[^ ]/ { found=1 }
  END { exit !found }
' "$ROOT/CHANGELOG.md"; then
  echo "CHANGELOG.md has no entries for $TAG. Add them before building." >&2
  exit 1
fi

# Keep embedded changelog in sync with repo root
cp -f "$ROOT/CHANGELOG.md" "$SRC/CHANGELOG.md"

# Build DLL first so the injector embeds the fresh bodySOR.dll
( cd "$TRAINER" && cargo build --release --target x86_64-pc-windows-msvc )

# Rebuild injector so include_bytes! picks up the fresh bodySOR.dll
( cd "$INJ" && cargo build --release --target x86_64-pc-windows-msvc )

EXE="$INJ/target/x86_64-pc-windows-msvc/release/bodySOR-Injector.exe"
if [[ ! -f "$EXE" ]]; then
  EXE="$INJ/target/x86_64-pc-windows-msvc/release/CptnTrainer-Injector.exe"
fi

# Clean stale release artifacts before packaging
rm -rf "$OUT"
mkdir -p "$OUT"
cp -f "$EXE" "$OUT/bodySOR-Injector.exe"

# SHA-256 of the single standalone injector executable (DLL is embedded)
SHA=$(sha256sum "$OUT/bodySOR-Injector.exe" | awk '{print $1}')

# Extract active tag notes from CHANGELOG.md
NOTES=$(python3 - "$ROOT/CHANGELOG.md" "$TAG" <<'PY'
import sys, pathlib
md = pathlib.Path(sys.argv[1]).read_text()
tag = sys.argv[2]
lines = md.splitlines()
out = []
cap = False
for line in lines:
    if line.startswith("## "):
        if cap:
            break
        if line[3:].startswith(tag):
            cap = True
            continue
    elif cap:
        out.append(line)
print("\n".join(out).strip())
PY
)

# Write manifest.json matching bodySOR-Injector's updater format + RELEASE_NOTES.md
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
(out / "RELEASE_NOTES.md").write_text(f"# {tag}\n\n{notes}\n")
print("manifest + RELEASE_NOTES written")
PY

if [[ -f "$ROOT/README.txt" ]]; then
  cp -f "$ROOT/README.txt" "$OUT/README.txt"
fi

# Windows zip: injector + README + manifest + RELEASE_NOTES (no loose DLL)
STAGE=$(mktemp -d)
cp -f "$OUT/bodySOR-Injector.exe" "$STAGE/"
cp -f "$OUT/README.txt" "$STAGE/" 2>/dev/null || true
cp -f "$OUT/manifest.json" "$STAGE/"
cp -f "$OUT/RELEASE_NOTES.md" "$STAGE/"
( cd "$STAGE" && zip -0 -r "$OUT/bodySOR-${TAG}-windows.zip" . )
rm -rf "$STAGE"

# Update zip: injector + manifest (store-compressed for updater compatibility)
STAGE=$(mktemp -d)
cp -f "$OUT/bodySOR-Injector.exe" "$STAGE/"
cp -f "$OUT/manifest.json" "$STAGE/"
( cd "$STAGE" && zip -0 -r "$OUT/bodySOR-${TAG}-update.zip" . )
rm -rf "$STAGE"

# Source zip
( cd "$ROOT" && zip -9 -r "$OUT/bodySOR-${TAG}-source.zip" . -x '*/target/*' -x 'target/*' -x 'release/*' -x '*.dll' -x '*.exe' -x '.git/*' -x '*/.git/*' )

( cd "$ROOT" && git add -A && git commit -m "bodySOR $TAG" || true; git tag -f "$TAG" )
echo "Done: $OUT"
ls -lh "$OUT"/bodySOR-${TAG}-*.zip "$OUT"/bodySOR-Injector.exe "$OUT"/manifest.json
