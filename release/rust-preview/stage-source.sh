#!/usr/bin/env bash
# Export only public source required by the Rust preview.
set -euo pipefail
source_root=$(cd -- "$(dirname -- "$0")/../.." && pwd)
output=${1:?Specify a new, empty destination directory}
mkdir -p -- "$output"
if [[ -n $(ls -A -- "$output") ]]; then
    echo 'Destination must be empty.' >&2
    exit 1
fi
cd -- "$source_root"
rsync -rR --exclude target --exclude .git --exclude __pycache__ \
    LICENSE firmware/config.example.json firmware/rust-core firmware/rust-device \
    firmware/recorder/src/core docs/images/{eardrop-icon,windows-app,windows-usb-installer,rust-device-screens}.png docs/RUST_FIELD_CHECKLIST.md \
    pc/rust-core pc/rust-diar pc/rust-model pc/rust-native-ui pc/rust-process \
    pc/rust-storage-guard pc/rust-stt pc/rust-worker 'pc/dist_files/수신기 연결.html' \
    'pc/dist_files/시작하기.txt' pc/tools/collect_rust_licenses.py \
    pc/third_party/Symphonia-MPL-2.0.LICENSE pc/third_party/native-windows-gui.LICENSE \
    pc/third_party/newline-converter.LICENSE pc/third_party/yasna.LICENSE pc/third_party/whisper-rs.UNLICENSE \
    .github/workflows/rust-device-build.yml .github/workflows/rust-native-preview-windows.yml \
    tools/rust-usb-installer release/rust-preview "$output/"
cp -- release/rust-preview/REPOSITORY.md "$output/README.md"
cp -- release/rust-preview/CHANGELOG.md "$output/CHANGELOG.md"
cp -- release/rust-preview/gitignore "$output/.gitignore"
# Artifact jobs also need to run from the new repository's default branch.
for workflow in "$output"/.github/workflows/*.yml; do
    sed -e '/if: github.ref == .refs\/heads\/rust-device-build-usb-preview-1./d' \
        -e "s/branches: \[/branches: ['main', /" "$workflow" > "$workflow.tmp"
    mv -- "$workflow.tmp" "$workflow"
done
# Old Actions run URLs will no longer resolve after replacing the repository.
sed 's@https://github.com/bigone-kcrew/eardrop-recorder/actions/runs/[0-9]*@https://github.com/bigone-kcrew/eardrop-recorder/actions@g; s@기존 공개 펌웨어용 절차는 \[현장 확인표\](FIELD_CHECKLIST.md)에 있다.@기기 설치와 복구 절차는 [USB 설치 안내](../firmware/rust-device/USB-TEST.md)에 있다.@' \
    docs/RUST_FIELD_CHECKLIST.md > "$output/docs/RUST_FIELD_CHECKLIST.md"
sed 's@https://github.com/bigone-kcrew/eardrop-recorder/actions/runs/[0-9]*@https://github.com/bigone-kcrew/eardrop-recorder/actions@g; s@기기에 설치하거나 SD 카드 업데이트에 사용하지 마세요.@USB 설치용 이미지와 8MB 백업 절차는 [설치 안내](USB-TEST.md)에서 확인하세요. SD 카드 업데이트용 형식은 별도입니다.@' \
    firmware/rust-device/README.md > "$output/firmware/rust-device/README.md"
