#!/usr/bin/env python3
"""Advertise one synthetic TP358S through the Android Emulator's local HCI port."""

from itertools import cycle
import socket
import struct
import sys
import time


def connect(port):
    for attempt in range(30):
        try:
            return socket.create_connection(("127.0.0.1", port), timeout=3)
        except ConnectionRefusedError:
            if attempt == 29:
                raise
            time.sleep(1)


def command(controller, opcode, parameters=b""):
    # H4 command packet followed by its Command Complete event.
    controller.sendall(struct.pack("<BHB", 1, opcode, len(parameters)) + parameters)
    while True:
        packet_type, event, length = read_exact(controller, 3)
        if packet_type != 4:
            raise RuntimeError(f"Unexpected HCI packet type: {packet_type}")
        response = read_exact(controller, length)
        if event != 0x0E:
            continue
        _, completed, status = struct.unpack_from("<BHB", response)
        if completed != opcode or status != 0:
            raise RuntimeError(f"HCI command {opcode:#06x} completed as {completed:#06x}, status {status:#04x}")
        return


def read_exact(controller, length):
    data = b""
    while len(data) < length:
        chunk = controller.recv(length - len(data))
        if not chunk:
            raise EOFError("The Android Emulator closed the HCI port.")
        data += chunk
    return data


def main():
    with connect(int(sys.argv[1])) as controller:
        command(controller, 0x0C03)  # Reset.
        command(controller, 0x2005, bytes.fromhex("34b6785634c2"))  # Static random address.
        # Advertise every 100 ms on all three advertising channels.
        command(controller, 0x2006, struct.pack("<HHBBB6sBB", 160, 160, 3, 1, 0, bytes(6), 7, 0))
        name = b"TP358S (B634)"
        sample = bytes.fromhex("c21c004c221b")  # Manufacturer field for 2.8 °C and 76%.
        prefix = bytes.fromhex("020106") + bytes((1 + len(name), 0x09)) + name
        prefix += bytes((2 + len(sample), 0xFF)) + sample

        def set_data(sequence):
            # Keep the reading fixed while emitting distinct advertisements.
            data = prefix + bytes((sequence,))
            command(controller, 0x2008, bytes((len(data),)) + data.ljust(31, b"\0"))

        set_data(0)
        command(controller, 0x200A, b"\1")  # Enable advertisements.
        print("Virtual thermometer advertising", flush=True)
        for sequence in cycle(range(256)):
            time.sleep(2)
            set_data(sequence)


if __name__ == "__main__":
    main()
