#!/bin/sh
set -eu

if [ "$(id -u)" -ne 0 ]; then
  echo 'Detén el motor y ejecuta el desinstalador con sudo.' >&2
  exit 1
fi

package=org.artcraftserver.engine
prefix=/usr/local/libexec/artcraft-server
pkgutil --pkg-info "$package" >/dev/null
if [ -L "$prefix" ] || [ -L "$prefix/bin" ]; then
  echo 'El directorio de instalación fue redirigido.' >&2
  exit 1
fi
rm -f "$prefix/bin/craft-server" "$prefix/bin/craftctl" "$prefix/README.md" "$prefix/uninstall"
rmdir "$prefix/bin" "$prefix" 2>/dev/null || true
pkgutil --forget "$package"
