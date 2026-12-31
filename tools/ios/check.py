"""Launch the WebView example in a disposable iPhone simulator."""
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile
import time


def sim(*args):
    return subprocess.check_output(["xcrun", "simctl", *args], text=True).strip()


def phone():
    # Use a device type paired with an installed runtime. A device from
    # the list is only a model reference. Never boot or modify it.
    devices = json.loads(sim("list", "devices", "available", "-j"))["devices"]
    for runtime in reversed(devices):
        if ".iOS-" in runtime:
            for d in devices[runtime]:
                model = d.get("deviceTypeIdentifier", "")
                if ".iPhone-" in model:
                    return sim("create", "Fuju example", model, runtime)
    raise RuntimeError("Install an iOS simulator runtime with an iPhone device type")


def check(device, folder, binary):
    bundle = folder / "Example.app"
    bundle.mkdir()
    manifest = Path(__file__).with_name("Info.plist")
    meta = plistlib.loads(manifest.read_bytes())
    shutil.copy(manifest, bundle)
    shutil.copy(binary, bundle / meta["CFBundleExecutable"])
    print("Booting the temporary simulator", flush=True)
    sim("boot", device)
    sim("bootstatus", device)
    print("Installing the example", flush=True)
    sim("install", device, str(bundle))
    identifier = meta["CFBundleIdentifier"]
    # simctl interprets stderr inside the device's data volume.
    devices = json.loads(sim("list", "devices", "-j"))["devices"]
    data = next(Path(d["dataPath"]) for group in devices.values()
                for d in group if d["udid"] == device)
    log = data / "tmp" / "fuju-example.log"
    print("Launching the example", flush=True)
    # Wait for simctl to return a process before timing the application's
    # work. A cold simulator can still be starting services after bootstatus.
    output = sim("launch", "--stderr=/tmp/fuju-example.log", device, identifier)
    pid = int(output.rsplit(":", 1)[1])
    print(f"Simulator launched process {pid}", flush=True)
    markers = ["Starting WebView example", "Window opened",
               "First frame submitted", "Page title = Local page"]
    try:
        for marker in markers:
            until = time.monotonic() + 60
            while True:
                messages = log.read_text(errors="replace") if log.exists() else ""
                if marker in messages:
                    print(marker, flush=True)
                    break
                try:
                    os.kill(pid, 0)
                except ProcessLookupError as gone:
                    print(messages[-4000:])
                    raise RuntimeError(f"Process exited before {marker}") from gone
                if time.monotonic() >= until:
                    print(messages[-4000:])
                    raise RuntimeError(f"No progress while waiting for {marker}")
                time.sleep(0.2)
    finally:
        # A crash can already have ended the process.
        subprocess.run(["xcrun", "simctl", "terminate", device, identifier])


def main():
    binary = Path(sys.argv[1]).resolve(strict=True)
    device = phone()
    try:
        with tempfile.TemporaryDirectory() as folder:
            check(device, Path(folder), binary)
    finally:
        try:
            sim("shutdown", device)
        finally:
            sim("delete", device)


if __name__ == "__main__":
    main()
