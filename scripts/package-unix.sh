#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "Uso: bash scripts/package-unix.sh DIRECTORIO_BINARIOS DIRECTORIO_SALIDA" >&2
  exit 2
fi

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
bin=$(cd -- "$1" && pwd)
mkdir -p -- "$2"
output=$(cd -- "$2" && pwd)

case "$(uname -s):$(uname -m)" in
  Linux:x86_64) platform=linux-x64 ;;
  Darwin:x86_64) platform=macos-x64 ;;
  Darwin:arm64) platform=macos-arm64 ;;
  *) echo 'Sistema o arquitectura fuera de la matriz de paquetes' >&2; exit 1 ;;
esac

engine=$("$bin/craft-server" --version)
version=${engine#craft-server }
if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ || $("$bin/craftctl" --version) != "craftctl $version" ]]; then
  echo 'Las versiones del motor y la CLI deben coincidir' >&2
  exit 1
fi

name="artcraft-server-$version-$platform"
staging=$(mktemp -d)
trap 'rm -rf -- "$staging"' EXIT
mkdir -p -- "$staging/$name/bin"
install -m 755 "$bin/craft-server" "$bin/craftctl" "$staging/$name/bin"
install -m 644 "$repo/docs/paquetes-unix.md" "$staging/$name/README.md"

archive="$name.tar.gz"
tar -czf "$output/$archive" -C "$staging" "$name"
(cd -- "$output" && shasum -a 256 "$archive" > "$archive.sha256")
printf '%s\n' "$output/$archive"
