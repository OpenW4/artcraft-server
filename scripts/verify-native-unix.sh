#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 4 || ${GITHUB_ACTIONS:-} != true || ${RUNNER_ENVIRONMENT:-} != github-hosted ]]; then
  echo 'Usa un ejecutor hospedado de GitHub y pasa BINARIOS PAQUETE_BASE PAQUETE_NUEVO DIRECTORIO_DE_PRUEBA.' >&2
  exit 2
fi

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
version=$("$1/craft-server" --version)
version=${version#craft-server }
baseline=$2
candidate=$3
state=$4

for package in "$baseline" "$candidate"; do
  (cd -- "$(dirname -- "$package")" && shasum -a 256 -c "$(basename -- "$package").sha256")
done

case "$(uname -s)" in
  Linux)
    bin=/usr/bin
    install_package=(sudo -n dpkg --install)
    uninstall_package=(sudo -n dpkg --purge artcraft-server)
    base_version="$version-1"
    updated_version="$version-2"
    ;;
  Darwin)
    bin=/usr/local/libexec/artcraft-server/bin
    install_package=(sudo -n installer -allowUntrusted -target / -pkg)
    uninstall_package=(sudo -n /usr/local/libexec/artcraft-server/uninstall)
    base_version="$version.1"
    updated_version="$version.2"
    ;;
  *) exit 2 ;;
esac

installed_version() {
  if [[ $(uname -s) == Linux ]]; then
    dpkg-query -W -f='${Version}' artcraft-server
  else
    pkgutil --pkg-info org.artcraftserver.engine | sed -n 's/^version: //p'
  fi
}

if installed_version >/dev/null 2>&1 || [[ -e $bin/craft-server || -e $bin/craftctl ]]; then
  echo 'El ejecutor ya contiene una instalación de ArtCraft Server.' >&2
  exit 1
fi

"${install_package[@]}" "$baseline"
[[ $(installed_version) == "$base_version" ]]
[[ $("$bin/craftctl" --version) == "craftctl $version" ]]
printf 'Instalado: %s\n' "$base_version"

python3 "$repo/scripts/verify-unix.py" "$bin" --test-dir "$state" \
  --upgrade-command "${install_package[@]}" "$candidate"
[[ $(installed_version) == "$updated_version" ]]
cmp "$1/craft-server" "$bin/craft-server"
cmp "$1/craftctl" "$bin/craftctl"
printf 'Actualizado: %s → %s\n' "$base_version" "$updated_version"

files=("$state/engine/inventory.sqlite3" "$state/engine/jobs.sqlite3" "$state/engine/automation.json")
shasum -a 256 "${files[@]}" > "$state/antes-de-desinstalar.sha256"
"${uninstall_package[@]}"
if installed_version >/dev/null 2>&1 || [[ -e $bin/craft-server || -e $bin/craftctl ]]; then
  echo 'La desinstalación dejó un recibo o binarios activos.' >&2
  exit 1
fi
shasum -a 256 -c "$state/antes-de-desinstalar.sha256"
echo 'Desinstalado. Se conservaron inventario, cola y configuración.'
