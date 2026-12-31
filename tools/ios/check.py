"""Launch the WebView example in a disposable iPhone simulator."""
import json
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
    sim("boot", device)
    sim("bootstatus", device)
    sim("install", device, str(bundle))
    identifier = meta["CFBundleIdentifier"]
    log = folder / "example.log"
    with log.open("wb") as output:
        process = subprocess.Popen(
            ["xcrun", "simctl", "launch", "--console", device, identifier],
            stdout=output, stderr=subprocess.STDOUT)
        try:
            end = time.monotonic() + 60
            while process.poll() is None and time.monotonic() < end:
                # A page is attached only after the first Metal presentation.
                if "Page title = Local page" in log.read_text(errors="replace"):
                    print("The example presented and received the page title.")
                    return
                time.sleep(0.2)
            print(log.read_text(errors="replace")[-4000:])
            raise RuntimeError("The WebView example did not present and load its page")
        finally:
            if process.poll() is None:
                sim("terminate", device, identifier)
                process.wait(timeout=15)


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
