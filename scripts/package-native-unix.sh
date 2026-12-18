#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 3 || ! $3 =~ ^[1-9][0-9]*$ ]]; then
  echo "Uso: bash scripts/package-native-unix.sh BINARIOS SALIDA REVISION" >&2
  exit 2
fi

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
bin=$(cd -- "$1" && pwd)
mkdir -p -- "$2"
output=$(cd -- "$2" && pwd)
revision=$3
version=$("$bin/craft-server" --version)
version=${version#craft-server }
if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ || $("$bin/craftctl" --version) != "craftctl $version" ]]; then
  echo 'Las versiones del motor y la CLI deben coincidir' >&2
  exit 1
fi

staging=$(mktemp -d)
trap 'rm -rf -- "$staging"' EXIT
case "$(uname -s):$(uname -m)" in
  Linux:x86_64)
    root="$staging/root"
    libc=$(getconf GNU_LIBC_VERSION)
    libc=${libc#glibc }
    [[ $libc =~ ^[0-9]+\.[0-9]+$ ]]
    mkdir -p "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/doc/artcraft-server"
    install -m 755 "$bin/craft-server" "$bin/craftctl" "$root/usr/bin"
    install -m 644 "$repo/docs/instaladores-nativos.md" "$root/usr/share/doc/artcraft-server/README.md"
    cat > "$root/DEBIAN/control" <<EOF
Package: artcraft-server
Version: $version-$revision
Architecture: amd64
Maintainer: OpenW4 <OpenW4@users.noreply.github.com>
Section: utils
Priority: optional
Depends: libc6 (>= $libc), libgcc-s1
Description: Motor local y CLI de ArtCraft Server
EOF
    name="artcraft-server_${version}-${revision}_amd64.deb"
    dpkg-deb --root-owner-group --build "$root" "$output/$name" >&2
    ;;
  Darwin:x86_64|Darwin:arm64)
    arch=$(uname -m)
    root="$staging/root"
    prefix="$root/usr/local/libexec/artcraft-server"
    mkdir -p "$prefix/bin"
    install -m 755 "$bin/craft-server" "$bin/craftctl" "$prefix/bin"
    install -m 755 "$repo/installer/uninstall-macos-engine.sh" "$prefix/uninstall"
    install -m 644 "$repo/docs/instaladores-nativos.md" "$prefix/README.md"
    name="artcraft-server-$version-$revision-macos-$arch.pkg"
    pkgbuild --root "$root" --install-location / --ownership recommended \
      --identifier org.artcraftserver.engine --version "$version.$revision" "$output/$name" >&2
    ;;
  *) echo 'Sistema o arquitectura fuera de la matriz de instaladores' >&2; exit 1 ;;
esac

(cd -- "$output" && shasum -a 256 "$name" > "$name.sha256")
printf '%s\n' "$output/$name"
