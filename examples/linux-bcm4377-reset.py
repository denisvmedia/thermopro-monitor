#!/usr/bin/env python3
"""Handle one controller reset for the collector's Linux recovery socket."""

from pathlib import Path
import subprocess
import sys
import time


CONTROLLER = Path("/sys/class/bluetooth/hci0/device")
DRIVER = Path("/sys/bus/pci/drivers/hci_bcm4377")


def command(*args, timeout=1.5):
    return subprocess.run(
        args, check=True, timeout=timeout, capture_output=True, text=True,
    ).stdout


def wait_for_disconnect():
    deadline = time.monotonic() + 2
    while (remaining := deadline - time.monotonic()) > 0:
        try:
            connected = command("bluetoothctl", "devices", "Connected", timeout=min(remaining, 0.8))
            if not any(line.startswith("Device ") for line in connected.splitlines()):
                return
        except subprocess.TimeoutExpired:
            pass
        time.sleep(0.1)
    raise RuntimeError("A Bluetooth peripheral is still connected")


def controller():
    if sum(line.startswith("Controller ") for line in command("bluetoothctl", "list").splitlines()) != 1:
        raise RuntimeError("Expected one Bluetooth controller")
    # BlueZ may still be removing a GATT connection after the read ends.
    # Never reset the radio while a peripheral remains connected.
    wait_for_disconnect()
    device = CONTROLLER.resolve(strict=True)
    if (device / "driver").resolve() != DRIVER or (device / "reset_method").read_text().split() != ["flr"]:
        raise RuntimeError("The controller does not support the configured reset")
    if any(link.resolve() == device for link in Path("/sys/class/net").glob("*/device")):
        raise RuntimeError("The selected PCI function is also used by a network interface")
    return device


def stop_daemon():
    # A D-Bus call to BlueZ, from an audio session manager for one, can start
    # bluetoothd again while it stops, and systemd then cancels the stop. The
    # reset also works with the daemon running, so go on without it.
    try:
        command("systemctl", "stop", "bluetooth.service")
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
        print(f"Resetting without stopping bluetooth.service: {error}", file=sys.stderr)


def power_on(deadline):
    # Under memory pressure the start can take longer than one command may.
    # Queue it, and wait below until the controller is powered.
    command("systemctl", "start", "--no-block", "bluetooth.service")
    while (remaining := deadline - time.monotonic()) > 0:
        try:
            status = command("bluetoothctl", "show", timeout=min(remaining, 0.8))
            if "Powered: yes" in status:
                return
            remaining = deadline - time.monotonic()
            if "Powered: no" in status and remaining > 0:
                command("bluetoothctl", "power", "on", timeout=min(remaining, 0.8))
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
            # The daemon can start before the re-bound controller registers.
            pass
        time.sleep(0.1)
    raise RuntimeError("The Bluetooth controller did not power on in time")


def reset():
    deadline = time.monotonic() + 7
    device = controller()
    identifier = device.name + "\n"
    try:
        stop_daemon()
        (DRIVER / "unbind").write_text(identifier)
        (device / "reset").write_text("1\n")
    finally:
        try:
            if not (device / "driver").exists():
                (DRIVER / "bind").write_text(identifier)
        finally:
            power_on(deadline)


def main():
    if sys.stdin.buffer.read(6) != b"reset\n":
        return 2
    try:
        reset()
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        print(f"Bluetooth recovery failed: {error}", file=sys.stderr)
        sys.stdout.buffer.write(b"no\n")
        return 1
    sys.stdout.buffer.write(b"ok\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
