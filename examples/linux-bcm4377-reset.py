#!/usr/bin/env python3
"""Handle one controller reset for the collector's Linux recovery socket."""

from pathlib import Path
import json
import subprocess
import sys
import time


BLUETOOTH = Path("/sys/class/bluetooth")
DRIVER = Path("/sys/bus/pci/drivers/hci_bcm4377")


def command(*args, timeout=1.5):
    return subprocess.run(
        args, check=True, timeout=timeout, capture_output=True, text=True,
    ).stdout


def wait_for_disconnect(adapter):
    deadline = time.monotonic() + 2
    while (remaining := deadline - time.monotonic()) > 0:
        try:
            reply = command(
                "busctl", "--json=short", "call", "org.bluez", "/",
                "org.freedesktop.DBus.ObjectManager", "GetManagedObjects",
                timeout=min(remaining, 0.8),
            )
            objects = json.loads(reply)["data"][0]
            if "org.bluez.Adapter1" not in objects.get(adapter, {}):
                raise RuntimeError("The BCM4377 adapter is missing from BlueZ")
            devices = (interfaces.get("org.bluez.Device1") for interfaces in objects.values())
            if not any(
                device and device["Adapter"]["data"] == adapter and device["Connected"]["data"]
                for device in devices
            ):
                return
        except subprocess.TimeoutExpired:
            pass
        time.sleep(0.1)
    raise RuntimeError("A Bluetooth peripheral is still connected")


def controller():
    matches = []
    for radio in BLUETOOTH.glob("hci*"):
        device = (radio / "device").resolve()
        if (device / "driver").resolve() == DRIVER:
            matches.append((radio, device))
    if len(matches) != 1:
        raise RuntimeError("Expected exactly one BCM4377 Bluetooth controller")
    radio, device = matches[0]
    if (device / "reset_method").read_text().split() != ["flr"]:
        raise RuntimeError("The controller does not support the configured reset")
    if any(link.resolve() == device for link in Path("/sys/class/net").glob("*/device")):
        raise RuntimeError("The selected PCI function is also used by a network interface")
    # BlueZ may still be removing a GATT connection after the read ends.
    wait_for_disconnect(f"/org/bluez/{radio.name}")
    return device


def power_on(device, deadline):
    while (remaining := deadline - time.monotonic()) > 0:
        # The number can change on rebind. Look under the same PCI function.
        radio = next((device / "bluetooth").glob("hci*"), None)
        if radio is None:
            time.sleep(0.1)
            continue
        target = ("org.bluez", f"/org/bluez/{radio.name}", "org.bluez.Adapter1", "Powered")
        try:
            status = command("busctl", "get-property", *target, timeout=min(remaining, 0.8))
            if status.strip() == "b true":
                return
            remaining = deadline - time.monotonic()
            if status.strip() == "b false" and remaining > 0:
                command("busctl", "set-property", *target, "b", "true", timeout=min(remaining, 0.8))
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
            # BlueZ can still be registering the re-bound controller.
            pass
        time.sleep(0.1)
    raise RuntimeError("The Bluetooth controller did not power on in time")


def reset():
    deadline = time.monotonic() + 7
    device = controller()
    identifier = device.name + "\n"
    try:
        (DRIVER / "unbind").write_text(identifier)
        (device / "reset").write_text("1\n")
    finally:
        try:
            if not (device / "driver").exists():
                (DRIVER / "bind").write_text(identifier)
        finally:
            power_on(device, deadline)


def main():
    if sys.stdin.buffer.read(6) != b"reset\n":
        return 2
    try:
        reset()
    except (OSError, RuntimeError, ValueError, KeyError, subprocess.SubprocessError) as error:
        print(f"Bluetooth recovery failed: {error}", file=sys.stderr)
        sys.stdout.buffer.write(b"no\n")
        return 1
    sys.stdout.buffer.write(b"ok\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
