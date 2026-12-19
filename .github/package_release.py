#!/usr/bin/env python3
"""Pack one release binary into a .zip or .tar.gz plus a sha256 sidecar."""

import hashlib
import pathlib
import shutil
import sys
import tarfile
import zipfile

def main() -> None:
    binary, archive_name = sys.argv[1], sys.argv[2]
    stage = pathlib.Path("pkg-stage") / "blitz"
    if stage.parent.exists():
        shutil.rmtree(stage.parent)
    stage.mkdir(parents=True)
    shutil.copy2(binary, stage / pathlib.Path(binary).name)
    for extra in ("README.md", "LICENSE"):
        shutil.copy2(extra, stage / extra)
    archive = pathlib.Path(archive_name)
    if archive.name.endswith(".zip"):
        with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as zipped:
            for path in stage.rglob("*"):
                if path.is_file():
                    zipped.write(path, path.relative_to(stage.parent).as_posix())
    else:
        with tarfile.open(archive, "w:gz") as packed:
            packed.add(stage, arcname="blitz")
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    pathlib.Path(archive.name + ".sha256").write_text(f"{digest}  {archive.name}\n", encoding="utf-8")


if __name__ == "__main__":
    main()
