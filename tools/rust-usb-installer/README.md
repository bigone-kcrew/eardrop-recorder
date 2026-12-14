# 이어들어 USB 펌웨어 설치

Waveshare ESP32-S3-ePaper-1.54G (8MB)에 Rust 시험판 USB 이미지를 설치합니다. 기기를 끈 뒤 평소 쓰던 SD 카드를 빼고, 데이터 전송용 USB 케이블을 연결합니다. 포트가 보이지 않으면 BOOT를 누른 채 연결합니다.

## Windows 11 x64

통합 ZIP을 압축 해제한 뒤 PC 앱에서 **기기 연결 · 펌웨어 설치**를 누릅니다. 같은 폴더의 `eardrop-firmware.exe`를 직접 열 수도 있습니다. PC 전용 ZIP에는 이미지가 필요하므로 통합 ZIP의 기기 폴더 또는 기존 시험판에서 받은 이미지를 선택합니다. 통합 ZIP의 기기 폴더에 있는 이미지가 자동 선택됩니다. 별도로 받은 이미지는 **이미지 선택**에서 지정합니다.

COM 포트를 고르고 **백업 후 설치**를 누른 뒤 백업을 보관할 폴더를 선택합니다. 설치 화면이 Espressif 도구를 내려받고 SHA-256을 확인합니다. 기존 8MB 플래시를 백업하고 기기와 대조한 뒤 새 펌웨어를 쓰고 검증합니다. 도구 다운로드에는 인터넷 연결이 필요합니다.

## Linux

배포용 Linux x64 압축 파일을 풀면 `eardrop-firmware`와 펌웨어 이미지가 같은 폴더에 있습니다. 바이너리는 glibc 2.39 이상이 필요합니다. 아래 명령을 파일을 푼 폴더에서 실행합니다.

```bash
python3 -m venv ~/.local/share/eardrop-esptool
source ~/.local/share/eardrop-esptool/bin/activate
python -m pip install esptool==4.11.0
mkdir -p ~/eardrop-backups
./eardrop-firmware install /dev/ttyACM0 ./eardrop-rust-esp32s3-usb.bin ~/eardrop-backups
```

소스에서 빌드하려면 저장소 루트에서 `cargo install --locked --path tools/rust-usb-installer`를 실행합니다.

`/dev/ttyACM0`를 실제 기기 포트로 바꾸고, 화면에 표시된 포트가 맞으면 `INSTALL`을 입력합니다. 포트 접근 권한이 필요하면 배포판의 시리얼 포트 권한 안내를 따릅니다.

설치가 끝나면 USB를 빼고 빈 FAT32 시험용 카드를 넣은 뒤 전원을 켭니다. `eardrop-backup-*` 폴더에 저장한 `before-rust.bin`과 SHA-256을 함께 보관합니다. 백업에는 기기 설정이 포함될 수 있습니다. 복구 절차는 [USB 설치와 복구 안내](../../release/rust-preview/usb-guide.html)를 참고하세요.
