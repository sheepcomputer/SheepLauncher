"""Install a per-user macOS queue agent from this reviewed checkout."""
import argparse
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys


LABEL = "com.sheepcomputer.sheeplauncher.enqueue"
LIBRARY = Path.home() / "Library"
PLIST = LIBRARY / "LaunchAgents" / f"{LABEL}.plist"
DIRECTORY = LIBRARY / "Application Support" / LABEL
SCRIPT = DIRECTORY / "enqueue.py"
DOMAIN = f"gui/{os.getuid()}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--remove", action="store_true")
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("This installer requires macOS.")
    service = f"{DOMAIN}/{LABEL}"
    if not args.remove:
        gh = shutil.which("gh")
        if not gh:
            parser.error("Install GitHub CLI first.")
        subprocess.run([gh, "auth", "status", "--active", "--hostname", "github.com"],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        source = Path(__file__).with_name("enqueue.py").read_bytes()
        compile(source, str(SCRIPT), "exec")
    if subprocess.run(["launchctl", "print", service], capture_output=True).returncode == 0:
        subprocess.run(["launchctl", "bootout", service], check=True)
    if args.remove:
        PLIST.unlink(missing_ok=True)
        SCRIPT.unlink(missing_ok=True)
        return
    os.umask(0o077)
    DIRECTORY.mkdir(mode=0o700, parents=True, exist_ok=True)
    PLIST.parent.mkdir(parents=True, exist_ok=True)
    SCRIPT.write_bytes(source)
    PLIST.write_bytes(plistlib.dumps({
        "Label": LABEL,
        "ProgramArguments": [sys.executable, "-I", "-B", str(SCRIPT)],
        "EnvironmentVariables": {
            "PATH": f"{Path(gh).parent}:/usr/bin:/bin",
            "GH_PROMPT_DISABLED": "1",
            "GH_NO_UPDATE_NOTIFIER": "1",
        },
        "RunAtLoad": True,
        "StartInterval": 60,
    }))
    subprocess.run(["plutil", "-lint", str(PLIST)], check=True)
    subprocess.run(["launchctl", "bootstrap", DOMAIN, str(PLIST)], check=True)


if __name__ == "__main__":
    main()
