"""Exercise local import, export and trust decisions in the integrated launcher."""
from pathlib import Path
import subprocess


def main():
    root = Path(__file__).resolve().parents[1]
    manifest = root / "launcher/minecraft-workspace/Cargo.toml"
    for package, scope in (
        ("sheep-engine", "archive::"),
        ("minecraft-workspace", "backend::integration::archive::"),
    ):
        subprocess.run(
            ["cargo", "test", "--offline", "--locked", "--manifest-path", str(manifest),
             "-p", package, scope],
            cwd=root, check=True,
        )


if __name__ == "__main__":
    main()
