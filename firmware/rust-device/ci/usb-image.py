"""Package the Rust ELF with the bootloader and table from its own ESP-IDF build."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys

build_root = Path(sys.argv[1]).resolve()
out = Path(sys.argv[2]).resolve()
repo = Path(__file__).resolve().parents[3]
out.mkdir(exist_ok=False)
tool = [sys.executable, "-m", "esptool", "--chip", "esp32s3"]
def locate(name):
    paths = [p for p in build_root.rglob(name) if p.is_file() and "bootloader-prefix" not in p.parts and p.parent.name != "bootloader"]
    if len(paths) != 1:
        raise ValueError(f"expected one {name} under {build_root}, found {paths}")
    return paths[0]

target = build_root / "xtensa-esp32s3-espidf/release"
elf = target / "eardrop-device-scaffold"
if not elf.is_file():
    raise FileNotFoundError(elf)
boot = target / "bootloader.bin"
part = target / "partition-table.bin"
app = out.parent / "rust-recorder-app.bin"
merged = out / "eardrop-rust-esp32s3-usb.bin"

# Compare the Cargo-profile copies to IDF's own flasher_args and binary table.
config = locate("flasher_args.json")
args = json.loads(config.read_text())
for key, offset, expected in [("bootloader", 0, boot), ("partition-table", 0x8000, part)]:
    source = args[key]
    assert int(source["offset"], 0) == offset
    assert (config.parent / source["file"]).read_bytes() == expected.read_bytes()
assert 0x10000 in {int(address, 0) for address in args["flash_files"]}
assert args["flash_settings"]["flash_size"].upper() == "8MB"
table = part.read_bytes()
factory = []
for offset in range(0, len(table), 32):
    entry = table[offset:offset + 32]
    if entry[:2] == b"\xeb\xeb":
        assert entry[16:] == hashlib.md5(table[:offset]).digest()
        break
    magic, kind, subtype, start, length, name, flags = struct.unpack("<HBBII16sI", entry)
    assert magic == 0x50AA and start + length <= 0x800000
    if kind == 0:
        factory.append((subtype, start, length))
else:
    raise ValueError("missing ESP-IDF partition MD5")
assert len(factory) == 1 and factory[0][:2] == (0, 0x10000)

subprocess.run([*tool, "elf2image", "--flash_mode", args["flash_settings"]["flash_mode"],
                "--flash_freq", args["flash_settings"]["flash_freq"], "--flash_size", "8MB",
                "--elf-sha256-offset", "0xb0", "-o", str(app), str(elf)], check=True)
bl = boot.read_bytes()
image = app.read_bytes()
assert len(bl) < 0x8000 and len(image) <= factory[0][2]
assert image[0x20:0x24] == bytes.fromhex("3254cdab")
for path in [boot, app]:
    raw = path.read_bytes()
    assert raw[0] == 0xe9 and int.from_bytes(raw[12:14], "little") == 9
    assert raw[23] == 1 and hashlib.sha256(raw[:-32]).digest() == raw[-32:]
    subprocess.run([*tool, "image_info", str(path)], check=True)
subprocess.run([*tool, "merge_bin", "-o", str(merged),
                "0", str(boot), "0x8000", str(part), "0x10000", str(app)], check=True)
full = merged.read_bytes()
assert full == bl.ljust(0x8000,b"\xff") + table.ljust(0x8000,b"\xff") + image
manifest = {"source_commit": os.environ["GITHUB_SHA"], "target": "ESP32-S3-ePaper-1.54G",
            "feature": "recording-experiment", "flash_bytes": 0x800000, "write_address": "0x0",
            "components": {hex(offset): {"length": len(data), "sha256": hashlib.sha256(data).hexdigest()}
                           for offset, data in [(0, bl),(0x8000, table),(0x10000, image)]},
            "image_sha256": hashlib.sha256(full).hexdigest()}
(out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
(out / "SHA256SUMS.txt").write_text(f"{manifest['image_sha256']}  {merged.name}\n")
shutil.copyfile(repo / "firmware/rust-device/USB-TEST.md", out / "USB-TEST.md")
# Carry firmware, font, and upstream SDK notices together with the binary.
licenses = out / "licenses"
licenses.mkdir()
for src in [repo / "LICENSE", repo / "firmware/rust-device/WAVESHARE-LICENSE.txt",
            *sorted((repo / "firmware/rust-core").glob("LICENSE-*")),
            *sorted((repo / "firmware/rust-core").glob("NOTICE-*"))]:
    shutil.copy2(src, licenses / src.name)
sdk = Path(json.loads((config.parent / "project_description.json").read_text())["idf_path"])
for folder in ["esp_wifi/lib", "esp_phy/lib"]:
    dst = licenses / "esp-idf/components" / folder
    dst.mkdir(parents=True, exist_ok=True)
    shutil.copy2(sdk / "components" / folder / "README.rst", dst / "README.rst")
(src_ca := licenses / "esp-idf/ca-bundle-source").mkdir()
for pem in (sdk / "components/mbedtls/esp_crt_bundle").glob("*.pem"):
    shutil.copy2(pem, src_ca / pem.name)
for src in [sdk / "LICENSE", *(sdk / "components").rglob("*")]:
    if src.is_file() and src.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")):
        dest = licenses / "esp-idf" / src.relative_to(sdk)
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dest)
print(json.dumps(manifest, indent=2))
