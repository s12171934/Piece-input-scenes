#!/usr/bin/python3

import fcntl
import plistlib
import shutil
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory


if sys.platform != "darwin":
    sys.exit("Run this script on macOS.")

root = Path(__file__).resolve().parent.parent
target_dir = root / "target"
host_info = subprocess.check_output(["rustc", "-vV"], text=True, cwd=root)
host = next(line.removeprefix("host: ") for line in host_info.splitlines() if line.startswith("host: "))
subprocess.run(
    ["cargo", "build", "--release", "--locked", "--target", host, "--target-dir", str(target_dir)],
    check=True,
    cwd=root,
    stdout=sys.stderr,
)

executable = "mac-input-scenes"
bundle_name = "Mac Input Scenes"
bundle_dir = target_dir / "macos"
bundle_dir.mkdir(parents=True, exist_ok=True)
bundle = bundle_dir / f"{bundle_name}.app"

with TemporaryDirectory(prefix=".bundle-", dir=bundle_dir) as scratch:
    staged = Path(scratch) / bundle.name
    contents = staged / "Contents"
    macos = contents / "MacOS"
    macos.mkdir(parents=True)
    shutil.copy2(target_dir / host / "release" / executable, macos / executable)

    with (contents / "Info.plist").open("wb") as plist:
        plistlib.dump(
            {
                "CFBundleDisplayName": bundle_name,
                "CFBundleExecutable": executable,
                "CFBundleIdentifier": "local.mac-input-scenes",
                "CFBundleInfoDictionaryVersion": "6.0",
                "CFBundleName": bundle_name,
                "CFBundlePackageType": "APPL",
                "CFBundleShortVersionString": "0.1.0",
                "CFBundleVersion": "1",
                "NSPrincipalClass": "NSApplication",
            },
            plist,
        )

    subprocess.run(
        ["/usr/bin/codesign", "--sign", "-", "--timestamp=none", str(staged)],
        check=True,
        stdout=sys.stderr,
    )

    with (bundle_dir / ".bundle.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        previous = Path(scratch) / "previous.app"
        if bundle.exists():
            bundle.rename(previous)
        try:
            staged.rename(bundle)
        except OSError:
            if previous.exists():
                previous.rename(bundle)
            raise

print(bundle)
