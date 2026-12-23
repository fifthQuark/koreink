#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Boot the KMS test machine and collect its results (D42).

    scripts/vm/run.py OUTDIR

Needs scripts/vm/build.sh first. The guest asks for host actions on the serial port:
KOREINK-SHOT NAME saves what the virtual screen shows as OUTDIR/screen-NAME.png, and
KOREINK-TYPE TEXT types TEXT on the virtual keyboard, KOREINK-KEY KEYS presses QEMU key names
one after another, and KOREINK-CLICK X Y clicks the virtual tablet at screen pixel X, Y. Afterwards the guest's own files
(koreinkctl shots, logs) are copied to OUTDIR/guest.
"""
import os
import socket
import struct
import subprocess
import sys
import time
import zlib

KEYS = {" ": "spc", "-": "minus", ".": "dot", "/": "slash"}


def monitor(path, command, wait=0.5):
    with socket.socket(socket.AF_UNIX) as s:
        s.connect(path)
        s.settimeout(5)
        s.recv(4096)
        s.sendall(command.encode() + b"\n")
        time.sleep(wait)


def qmp_click(path, x, y, size):
    """Click the virtual tablet at screen pixel (x, y). HMP's mouse_move only moves relative
    devices, so absolute events go through QMP input-send-event (0 to 32767 on each axis)."""
    import json
    ax = round(x * 32767 / max(1, size[0] - 1))
    ay = round(y * 32767 / max(1, size[1] - 1))
    with socket.socket(socket.AF_UNIX) as s:
        s.connect(path)
        s.settimeout(5)
        f = s.makefile("rwb")
        f.readline()

        def call(cmd, args=None):
            msg = {"execute": cmd}
            if args is not None:
                msg["arguments"] = args
            f.write(json.dumps(msg).encode() + b"\n")
            f.flush()
            while True:
                reply = json.loads(f.readline())
                if "return" in reply or "error" in reply:
                    return reply

        call("qmp_capabilities")
        move = [{"type": "abs", "data": {"axis": "x", "value": ax}},
                {"type": "abs", "data": {"axis": "y", "value": ay}}]
        call("input-send-event", {"events": move})
        time.sleep(0.1)
        for down in (True, False):
            call("input-send-event", {"events": [
                {"type": "btn", "data": {"down": down, "button": "left"}}]})
            time.sleep(0.1)


def ppm_to_png(src, dst):
    data = open(src, "rb").read()
    parts = data.split(maxsplit=4)
    w, h = int(parts[1]), int(parts[2])
    px = parts[4][: w * h * 3]
    rows = b"".join(b"\0" + px[y * w * 3 : (y + 1) * w * 3] for y in range(h))

    def chunk(kind, body):
        c = kind + body
        return struct.pack(">I", len(body)) + c + struct.pack(">I", zlib.crc32(c))

    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(rows, 6)) + chunk(b"IEND", b"")
    open(dst, "wb").write(png)
    os.remove(src)


def main():
    out = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "vm-out")
    vm = os.path.join(os.environ.get("XDG_CACHE_HOME", os.path.expanduser("~/.cache")), "koreink-vm")
    os.makedirs(out, exist_ok=True)
    mon = os.path.join(out, "monitor.sock")
    qmp = os.path.join(out, "qmp.sock")
    size = os.environ.get("KOREINK_VM_SIZE", "1072x1448").split("x")
    qemu = [
        "qemu-system-x86_64", "-enable-kvm", "-cpu", "host", "-m", "2048", "-smp", "2",
        "-kernel", f"{vm}/vmlinuz-virt", "-initrd", f"{vm}/initramfs-virt",
        "-append", "root=/dev/vda rootfstype=ext4 modules=ext4,virtio_blk console=ttyS0 rw quiet",
        "-drive", f"file={vm}/disk.img,format=raw,if=virtio",
        "-device", f"virtio-gpu-pci,xres={size[0]},yres={size[1]}",
        "-device", "virtio-keyboard-pci", "-device", "virtio-tablet-pci",
        "-vga", "none", "-display", "none", "-nic", "none", "-serial", "stdio",
        "-monitor", f"unix:{mon},server,nowait",
        "-qmp", f"unix:{qmp},server,nowait",
    ]
    log = open(os.path.join(out, "serial.log"), "w")
    proc = subprocess.Popen(qemu, stdout=subprocess.PIPE, stdin=subprocess.DEVNULL)
    for raw in proc.stdout:
        line = raw.decode(errors="replace").rstrip("\r\n")
        log.write(line + "\n")
        log.flush()
        if line.startswith("KOREINK-SHOT "):
            name = line.split(" ", 1)[1]
            ppm = os.path.join(out, f"screen-{name}.ppm")
            monitor(mon, f"screendump {ppm}")
            if os.path.exists(ppm):
                ppm_to_png(ppm, ppm[:-4] + ".png")
        elif line.startswith("KOREINK-KEY "):
            for key in line.split(" ")[1:]:
                monitor(mon, f"sendkey {key}", 0.1)
        elif line.startswith("KOREINK-CLICK "):
            _, x, y = line.split(" ")
            qmp_click(qmp, int(x), int(y), (int(size[0]), int(size[1])))
        elif line.startswith("KOREINK-TYPE "):
            for ch in line.split(" ", 1)[1] + "\n":
                key = KEYS.get(ch, "ret" if ch == "\n" else ch.lower())
                if ch.isupper():
                    key = "shift-" + key
                monitor(mon, f"sendkey {key}", 0.05)
        print(line, flush=True)
    proc.wait()
    guest = os.path.join(out, "guest")
    subprocess.run(["rm", "-rf", guest])
    subprocess.run(["debugfs", "-R", f"rdump /root/shots {out}", f"{vm}/disk.img"],
                   check=False, capture_output=True)
    if os.path.isdir(os.path.join(out, "shots")):
        os.rename(os.path.join(out, "shots"), guest)
    return proc.returncode


if __name__ == "__main__":
    sys.exit(main())
