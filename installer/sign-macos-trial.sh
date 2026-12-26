#!/usr/bin/env bash
set -euo pipefail

mode=${1:?Indica adhoc o developer-id}
package=${2:?Indica el PKG de entrada}
output=$(cd -- "${3:?Indica el directorio de salida}" && pwd)
name=$(basename -- "$package")
if [[ ! $name =~ ^artcraft-server-([0-9]+\.[0-9]+\.[0-9]+)-([1-9][0-9]*)-macos-(x86_64|arm64)\.pkg$ ]]; then
  echo 'Nombre PKG inesperado' >&2
  exit 1
fi
version=${BASH_REMATCH[1]}
revision=${BASH_REMATCH[2]}
[[ ${BASH_REMATCH[3]} == "$(uname -m)" ]]
staging=$(mktemp -d)
keychain="$staging/signing.keychain-db"
cleanup() {
  if [[ -f $keychain ]]; then security delete-keychain "$keychain" || true; fi
  rm -rf -- "$staging"
}
trap cleanup EXIT
umask 077

pkgutil --expand-full "$package" "$staging/original"
payload="$staging/original/Payload"
bin="$payload/usr/local/libexec/artcraft-server/bin"
[[ -f $bin/craft-server && -f $bin/craftctl ]]
case "$mode" in
  adhoc)
    for file in "$bin/craft-server" "$bin/craftctl"; do
      codesign --force --sign - "$file"
    done
    dest="$output/${name%.pkg}-adhoc.pkg"
    ;;
  developer-id)
    : "${MACOS_APPLICATION_P12_BASE64:?Falta MACOS_APPLICATION_P12_BASE64}"
    : "${MACOS_INSTALLER_P12_BASE64:?Falta MACOS_INSTALLER_P12_BASE64}"
    : "${MACOS_P12_PASSWORD:?Falta MACOS_P12_PASSWORD}"
    : "${MACOS_APPLICATION_ID:?Falta MACOS_APPLICATION_ID}"
    : "${MACOS_INSTALLER_ID:?Falta MACOS_INSTALLER_ID}"
    : "${APPLE_NOTARY_KEY_BASE64:?Falta APPLE_NOTARY_KEY_BASE64}"
    : "${APPLE_NOTARY_KEY_ID:?Falta APPLE_NOTARY_KEY_ID}"
    : "${APPLE_NOTARY_ISSUER_ID:?Falta APPLE_NOTARY_ISSUER_ID}"
    [[ $MACOS_APPLICATION_ID == "Developer ID Application: "* ]]
    [[ $MACOS_INSTALLER_ID == "Developer ID Installer: "* ]]
    password=$(openssl rand -hex 32)
    security create-keychain -p "$password" "$keychain"
    security unlock-keychain -p "$password" "$keychain"
    security set-keychain-settings -lut 3600 "$keychain"
    printf '%s' "$MACOS_APPLICATION_P12_BASE64" | base64 -D > "$staging/application.p12"
    printf '%s' "$MACOS_INSTALLER_P12_BASE64" | base64 -D > "$staging/installer.p12"
    printf '%s' "$APPLE_NOTARY_KEY_BASE64" | base64 -D > "$staging/apple.p8"
    unset MACOS_APPLICATION_P12_BASE64 MACOS_INSTALLER_P12_BASE64 APPLE_NOTARY_KEY_BASE64
    for identity in application installer; do
      security import "$staging/$identity.p12" -k "$keychain" -P "$MACOS_P12_PASSWORD" \
        -T /usr/bin/codesign -T /usr/bin/productsign
      rm -f -- "$staging/$identity.p12"
    done
    unset MACOS_P12_PASSWORD
    security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain"
    for file in "$bin/craft-server" "$bin/craftctl"; do
      codesign --force --timestamp --options runtime --keychain "$keychain" --sign "$MACOS_APPLICATION_ID" "$file"
    done
    dest="$output/${name%.pkg}-notarizado.pkg"
    ;;
  *) echo 'Modo de firma macOS desconocido' >&2; exit 2 ;;
esac

for file in "$bin/craft-server" "$bin/craftctl"; do codesign --verify --strict --verbose=2 "$file"; done
pkgbuild --root "$payload" --install-location / --ownership recommended \
  --identifier org.artcraftserver.engine --version "$version.$revision" "$staging/package.pkg"
if [[ $mode == developer-id ]]; then
  productsign --keychain "$keychain" --sign "$MACOS_INSTALLER_ID" "$staging/package.pkg" "$dest"
  pkgutil --check-signature "$dest"
  xcrun notarytool submit "$dest" --key "$staging/apple.p8" --key-id "$APPLE_NOTARY_KEY_ID" \
    --issuer "$APPLE_NOTARY_ISSUER_ID" --wait --timeout 25m --output-format json > "$staging/notary.json"
  python3 - "$staging/notary.json" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as stream:
    receipt = json.load(stream)
if receipt.get("status") != "Accepted":
    raise SystemExit(f"Apple no aceptó el paquete: {receipt.get('id')} ({receipt.get('status')})")
print(f"Notarización aceptada por Apple: {receipt['id']}")
PY
  xcrun stapler staple "$dest"
  xcrun stapler validate "$dest"
  spctl --assess --type install --verbose=2 "$dest"
else
  mv -- "$staging/package.pkg" "$dest"
fi

sudo -n installer -pkg "$dest" -target /
installed=/usr/local/libexec/artcraft-server/bin
[[ $("$installed/craft-server" --version) == "craft-server $version" ]]
[[ $("$installed/craftctl" --version) == "craftctl $version" ]]
codesign --verify --strict "$installed/craft-server"
codesign --verify --strict "$installed/craftctl"
(cd "$output" && shasum -a 256 "$(basename -- "$dest")" > SHA256SUMS)
