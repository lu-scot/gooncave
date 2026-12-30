"""Verify the packaged ABIs and guard against desktop credentials in Android builds.

Usage: check-android.py APK ABI...
"""

import os
import re
from pathlib import Path
import subprocess
import sys
from zipfile import ZIP_STORED, ZipFile

secret = os.environ["GOONCAVE_GOOGLE_CLIENT_SECRET"].encode()
if not secret:
    sys.exit("Set a nonempty test credential before building and checking the APK")

aapt = Path(os.environ["ANDROID_HOME"]) / "build-tools/37.0.0/aapt2"

def dump(kind, *args):
    return subprocess.check_output([aapt, "dump", kind, sys.argv[1], *args], text=True)


# Release optimization shortens XML filenames. Follow the actual manifest reference.
manifest = dump("xmltree", "--file", "AndroidManifest.xml")
ref = re.search(r":networkSecurityConfig\([^)]*\)=@(0x[0-9a-f]+)", manifest)
if not ref:
    sys.exit("Android manifest has no network security policy")
resource = re.search(
    rf"resource {ref[1]} xml/network_security_config\s+\(\) \(file\) (\S+)",
    dump("resources"),
)
if not resource:
    sys.exit("Cannot resolve the packaged Android network policy")
policy = dump("xmltree", "--file", resource[1])
for host in ("127.0.0.1", "tauri.localhost", "c.pki.goog"):
    if f"'{host}'" not in policy:
        sys.exit(f"Missing local or certificate revocation host in Android policy: {host}")

with ZipFile(sys.argv[1]) as apk:
    expected = set(sys.argv[2:])
    libraries = [entry for entry in apk.infolist() if entry.filename.startswith("lib/")]
    packaged = {entry.filename.split("/")[1] for entry in libraries}
    if not expected or packaged != expected:
        sys.exit(f"Expected libraries for {sorted(expected)}, found {sorted(packaged)}")
    for entry in libraries:
        if entry.compress_type == ZIP_STORED:
            sys.exit(f"Compress {entry.filename} to keep the download small")
    for abi in sorted(expected):
        if f"lib/{abi}/libonnxruntime.so" not in apk.namelist():
            sys.exit(f"Missing WD14 runtime in {abi}")
        library = apk.read(f"lib/{abi}/libgooncave_ios_lib.so")
        if secret in library:
            sys.exit(f"Desktop Google credential found in {abi}")
        if b"Java_app_gooncave_android_" not in library:
            sys.exit(f"Missing Android JNI entry points in {abi}")
        print(f"Verified {abi}")
    # zipalign checks the APK container. The loader also maps each ELF segment.
    import struct
    for name in apk.namelist():
        if not name.startswith("lib/") or not name.endswith(".so"):
            continue
        with apk.open(name) as so:
            header = so.read(64)
            if header[:6] != b"\x7fELF\x02\x01":
                sys.exit(f"Expected a 64-bit little-endian library: {name}")
            offset = struct.unpack_from("<Q", header, 32)[0]
            size, count = struct.unpack_from("<HH", header, 54)
            so.seek(offset)
            for _ in range(count):
                segment = so.read(size)
                if struct.unpack_from("<I", segment)[0] == 1:
                    alignment = struct.unpack_from("<Q", segment, 48)[0]
                    if alignment < 16384:
                        sys.exit(f"Rebuild {name} for 16 KB Android pages")
