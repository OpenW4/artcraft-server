"""Verify the installer set downloaded from GitHub Actions and emit SHA256SUMS."""

import hashlib
import re
import shutil
import sys
import tomllib
from pathlib import Path


def verify(source, destination, revision):
    version = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version) or not re.fullmatch(r"[1-9][0-9]*", revision):
        raise ValueError("Versión o revisión de instalador inválida")

    packages = {
        "build-windows-x64": (f"ArtCraftServer-{version}-x64.msi", bytes.fromhex("d0cf11e0a1b11ae1")),
        "build-linux-x64": (f"artcraft-server_{version}-{revision}_amd64.deb", b"!<arch>\n"),
        "build-macos-x64": (f"artcraft-server-{version}-{revision}-macos-x86_64.pkg", b"xar!"),
        "build-macos-arm64": (f"artcraft-server-{version}-{revision}-macos-arm64.pkg", b"xar!"),
    }
    if {item.name for item in source.iterdir()} != packages.keys():
        raise ValueError("El conjunto descargado debe contener los cuatro artefactos de compilación")

    verified = []
    for group, (name, header) in packages.items():
        directory = source / group
        package = directory / name
        checksum = directory / f"{name}.sha256"
        if {item.name for item in directory.iterdir()} != {package.name, checksum.name}:
            raise ValueError(f"Contenido inesperado en {group}")
        fields = checksum.read_text(encoding="ascii").split()
        with package.open("rb") as stream:
            if stream.read(len(header)) != header:
                raise ValueError(f"Formato de instalador incorrecto: {name}")
            stream.seek(0)
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        if len(fields) != 2 or fields[0].lower() != digest or fields[1] != name:
            raise ValueError(f"SHA-256 o nombre incorrecto: {name}")
        verified.append((package, digest))

    destination.mkdir()
    lines = []
    for package, digest in sorted(verified, key=lambda item: item[0].name):
        shutil.copyfile(package, destination / package.name)
        line = f"{digest}  {package.name}\n"
        (destination / f"{package.name}.sha256").write_text(line, encoding="ascii", newline="\n")
        lines.append(line)
        print(f"Verificado: {package.name}")
    (destination / "SHA256SUMS").write_text("".join(lines), encoding="ascii", newline="\n")


if __name__ == "__main__":
    verify(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3])
