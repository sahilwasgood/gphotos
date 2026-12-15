#!/usr/bin/env bash
# One-command user install (no sudo). Builds from source and installs into
# ~/.local/bin plus the XDG user data/applications/icons dirs.
set -euo pipefail

cd "$(dirname "$0")"

PREFIX="${HOME}/.local"
DATA="${GPHOTOS_ROOT:-${HOME}/.local/share/gphotos-app}"

for tool in cargo curl ffmpeg python3; do
  command -v "$tool" >/dev/null 2>&1 || {
    echo "missing required tool: $tool" >&2
    exit 1
  }
done

if ! python3 -c 'import Cryptodome, secretstorage' >/dev/null 2>&1; then
  echo "missing Python modules: python3 -m pip install pycryptodome secretstorage" >&2
  exit 1
fi

echo "building gphotos..."
cargo build --release

install -Dm755 target/release/gphotos "${PREFIX}/bin/gphotos"
mkdir -p "${DATA}"
install -m644 companion/gcookies.py companion/fifecookies.py "${DATA}/"

# Optional uploader (needed for uploads and "make free"). Copy it when a local
# checkout provides one; otherwise warn instead of pretending upload will work.
UPLOADER_SRC=""
for cand in "${GPHOTOS_GOTOHP:-}" "$PWD/gotohp-cli_amd64" "$HOME/GoogleUnlimited/gotohp-cli_amd64"; do
  if [ -n "$cand" ] && [ -f "$cand" ]; then UPLOADER_SRC="$cand"; break; fi
done
if [ -n "$UPLOADER_SRC" ] && [ ! "$UPLOADER_SRC" -ef "${DATA}/gotohp-cli_amd64" ]; then
  install -m755 "$UPLOADER_SRC" "${DATA}/gotohp-cli_amd64"
elif [ -n "$UPLOADER_SRC" ]; then
  echo "uploader already in place: ${DATA}/gotohp-cli_amd64"
else
  echo "note: uploader gotohp-cli_amd64 not found — uploads need it (see companion/README.md)"
fi
install -Dm644 gphotos.desktop "${PREFIX}/share/applications/gphotos.desktop"
install -Dm644 icons/hicolor/256x256/apps/gphotos.png \
  "${PREFIX}/share/icons/hicolor/256x256/apps/gphotos.png"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "${PREFIX}/share/applications" >/dev/null 2>&1 || true
fi

echo "installed to ${PREFIX}/bin/gphotos"
echo "run: gphotos"
case ":${PATH}:" in
  *":${PREFIX}/bin:"*) ;;
  *) echo "note: add ${PREFIX}/bin to your PATH" ;;
esac
