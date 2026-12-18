"""Exercise the CLI against a disposable native engine and SQLite store."""
import json
import platform
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def verify(binaries, temporary):
    root = temporary / "engine"
    documents = temporary / "documents"
    documents.mkdir()
    archive = temporary / "backup.zip"

    def craft(*args):
        command = [binaries / "craftctl", "--data-dir", root, *args]
        result = subprocess.run(command, check=True, capture_output=True, text=True, timeout=15)
        return json.loads(result.stdout)

    def start():
        return subprocess.Popen([binaries / "craft-server", "--data-dir", root])

    def wait_ready(engine):
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline and engine.poll() is None:
            try:
                assert craft("status")["pid"] == engine.pid
                return
            except subprocess.CalledProcessError:
                time.sleep(0.15)
        raise RuntimeError("El motor no abrió el IPC local")

    engine = start()
    try:
        wait_ready(engine)
        inventory = craft("list")
        assert {app["app"] for app in inventory} == {
            "wordcraft", "gridcraft", "deckcraft", "pdfcraft", "notecraft"
        }
        assert all(app["managed"] is None for app in inventory)
        try:
            craft("install", "wordcraft")
        except subprocess.CalledProcessError as error:
            assert "requiere Windows x64" in error.stderr, error.stderr
        else:
            raise AssertionError("El motor aceptó instalar un paquete de Windows")
        assert craft("jobs", "list") == []
        assert craft("automation", "allow", documents)["read_root"] == str(documents)
        assert craft("stop")["stopping"]
        assert engine.wait(timeout=15) == 0

        craft("backup", "create", archive)
        craft("backup", "verify", archive)
        root.rename(temporary / "former-engine")
        craft("backup", "restore", archive, "--confirm")

        engine = start()
        wait_ready(engine)
        assert craft("automation", "scope")["read_root"] == str(documents)
        assert craft("list") == inventory
        assert craft("jobs", "list") == []
        diagnostics = craft("diagnostics")
        assert diagnostics["engine"]["connected"]
        assert diagnostics["inventory"]["status"] == diagnostics["queue"]["status"] == "ok"
        assert craft("stop")["stopping"]
        assert engine.wait(timeout=15) == 0
    finally:
        if engine.poll() is None:
            engine.kill()
            engine.wait(timeout=15)
    print(f"{platform.system()} {platform.machine()}: IPC, inventario, cola, política y restauración verificados")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="artcraft-ci-") as directory:
        try:
            verify(Path(sys.argv[1]).resolve(), Path(directory).resolve())
        except subprocess.CalledProcessError as error:
            raise RuntimeError(error.stderr) from error
