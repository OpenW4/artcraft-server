#!/usr/bin/env bash
set -euo pipefail

package=$(realpath -- "${1:?Indica la ruta del .deb}")
output=$(realpath -- "${2:?Indica la ruta de salida}")
keyring=$(mktemp -d)
trap 'gpgconf --homedir "$keyring" --kill gpg-agent; rm -rf -- "$keyring"' EXIT
chmod 700 "$keyring"
export GNUPGHOME="$keyring"

name=$(basename -- "$package")
[[ $name == artcraft-server_*_amd64.deb ]]
gpg --batch --pinentry-mode loopback --passphrase '' --quick-generate-key \
  'ArtCraft Server ensayo CI <ci@openw4.invalid>' rsa3072 sign 1d
fingerprint=$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1 == "fpr" { print $10; exit }')
[[ $fingerprint =~ ^[[:xdigit:]]{40}$ ]]
public="$output/artcraft-deb-ensayo.gpg"
gpg --batch --export "$fingerprint" > "$public"
cp -- "$package" "$output/$name"
gpg --batch --pinentry-mode loopback --passphrase '' --local-user "$fingerprint" \
  --armor --detach-sign --output "$output/$name.asc" "$output/$name"
gpgv --keyring "$public" "$output/$name.asc" "$output/$name"
printf '%s' 'prueba de integridad' >> "$keyring/alterado.deb"
if gpgv --keyring "$public" "$output/$name.asc" "$keyring/alterado.deb"; then
  echo 'Se aceptó un archivo distinto del instalador firmado' >&2
  exit 1
fi
(cd "$output" && sha256sum "$name" "$name.asc" "$(basename "$public")" > SHA256SUMS)
