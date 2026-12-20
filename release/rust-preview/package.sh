#!/usr/bin/env bash
set -euo pipefail
guides=$(cd -- "$(dirname -- "$0")" && pwd)
pc=$(realpath -- "${1:?Windows CI artifact folder required}")
firmware=$(realpath -- "${2:?ESP32 CI artifact folder required}")
out=$(realpath -m -- "${3:?New output folder required}")
mkdir -- "$out"
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
for dir in "$pc" "$firmware"; do
    (cd -- "$dir" && sha256sum --check --strict SHA256SUMS.txt)
done
test -s "$pc/eardrop-native-prototype.exe"
test -s "$pc/eardrop-firmware.exe"
test -s "$pc/eardrop-receive.exe"
test -s "$pc/수신기 연결.html"
test -s "$pc/BUILD.txt"
test -s "$pc/symphonia-0.5.5-source.zip"
test -d "$pc/licenses"
test -s "$firmware/eardrop-rust-esp32s3-usb.bin"
test -s "$firmware/manifest.json"
test -s "$firmware/USB-TEST.md"
test -d "$firmware/licenses"
# Check that the firmware hash also matches the validated image manifest.
python3 - "$firmware" <<'PYTHON'
import hashlib
import json
import sys
from pathlib import Path

root = Path(sys.argv[1])
manifest = json.loads((root / "manifest.json").read_text())
image = (root / "eardrop-rust-esp32s3-usb.bin").read_bytes()
assert manifest["target"] == "ESP32-S3-ePaper-1.54G"
assert manifest["flash_bytes"] == 0x800000 and manifest["write_address"] == "0x0"
assert hashlib.sha256(image).hexdigest() == manifest["image_sha256"]
for address, component in manifest["components"].items():
    start = int(address, 16)
    data = image[start : start + component["length"]]
    assert len(data) == component["length"]
    assert hashlib.sha256(data).hexdigest() == component["sha256"]
PYTHON
mkdir -- "$temp/PC" "$temp/기기"
cp -R -- "$pc"/. "$temp/PC/"
cp -R -- "$firmware"/. "$temp/기기/"
cp -- "$guides/설치안내.html" "$temp/"
cp -- "$guides/usb-guide.html" "$temp/기기/"
cp -R -- "$guides/firmware-notices" "$temp/기기/licenses/additional"
cp -- "$guides/../../firmware/config.example.json" "$temp/기기/"
cp -- "$guides/pc-guide.html" "$temp/PC/"
for folder in "$temp" "$temp/PC" "$temp/기기"; do
    mkdir -p -- "$folder/guide-images"
done
images="$guides/../../docs/images"
cp -- "$images/"{windows-app,windows-usb-installer,rust-device-screens}.png "$temp/guide-images/"
cp -- "$images/windows-app.png" "$temp/PC/guide-images/"
cp -- "$images/windows-usb-installer.png" "$temp/기기/guide-images/"
# Write ZIP entries with the UTF-8 flag for Korean filenames on Windows.
python3 - "$temp" "$out" <<'PYTHON'
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile
import sys

root, output = map(Path, sys.argv[1:])
for name, folder in (("kit-windows-x64-esp32s3", root),
                     ("pc-windows-x64", root / "PC"),
                     ("firmware-esp32s3-usb", root / "기기")):
    with ZipFile(output / f"eardrop-{name}-rust-preview.zip", "x", ZIP_DEFLATED) as archive:
        for file in sorted(folder.rglob("*")):
            if file.is_file():
                archive.write(file, file.relative_to(folder).as_posix())
PYTHON
(
    cd -- "$out"
    for archive in *.zip; do unzip -tq "$archive"; done
    sha256sum -- *.zip > SHA256SUMS.txt
)
