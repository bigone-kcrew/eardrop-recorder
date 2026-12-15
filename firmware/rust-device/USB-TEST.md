# 이어들어 Rust 시험판 USB 설치와 복구

대상 기기는 검정·흰색·빨강·노랑 4색 화면을 쓰는 **Waveshare ESP32-S3-ePaper-1.54G (8MB)**입니다. 이 시험판은 USB로 기기 내부의 부트로더·파티션·앱을 함께 바꿉니다. 앱 전용 SD 업데이트 파일과 형식이 다릅니다. USB 시험판 파일을 SD 카드에 넣으면 안 됩니다.

## 설치 전 백업

1. 기기를 끈 뒤 FAT32 microSD를 넣습니다. 첫 시험에는 여분 카드를 권장합니다. 기존 카드를 쓴다면 녹음과 설정을 PC에 먼저 복사합니다. 기존 Windows 키트의 안정판 USB 최초 설치 폴더도 보관하세요.
2. Windows PC에 데이터 전송용 USB 케이블로 기기를 연결합니다. 장치 관리자의 포트 번호를 확인합니다. 아래 명령의 `COM4`를 그 포트로 바꿉니다. 연결되지 않으면 기기를 끈 상태에서 BOOT를 누른 채 USB에 다시 연결한 뒤 놓습니다.
3. Python 3가 설치된 PC에서 PowerShell을 열고 이 파일과 이미지가 있는 폴더에서 실행합니다. 첫 줄은 Espressif의 쓸 도구를 설치합니다.

```powershell
py -m pip install esptool==4.11.0
py -m esptool --chip esp32s3 --port COM4 flash_id
py -m esptool --chip esp32s3 --port COM4 get_security_info
```

기종과 감지된 용량이 ESP32-S3 및 8MB인지 확인하세요. Secure Boot 또는 Flash Encryption이 켜진 보드나 보안 상태를 알 수 없는 보드에서는 여기서 중단하세요. 쓰기 전에 기존 내부 플래시 **8MB 전체**를 새 파일에 백업합니다. 개인 Wi-Fi 설정 등이 담길 수 있으므로 본인 PC에만 보관하세요. 같은 이름의 기존 백업이 있으면 덮어쓰지 말고 새 폴더를 사용하세요.

```powershell
py -m esptool --chip esp32s3 --port COM4 read_flash 0 0x800000 before-rust.bin
(Get-Item .\before-rust.bin).Length
Get-FileHash .\before-rust.bin -Algorithm SHA256
py -m esptool --chip esp32s3 --port COM4 verify_flash 0 before-rust.bin
```

크기 8388608, 원본과 일치한다는 verify 결과, 백업의 SHA256을 확인하고 보관합니다. 어느 명령이든 실패하면 다음 단계로 넘어가지 마세요.

## 시험판 쓰기

```powershell
Get-FileHash .\eardrop-rust-esp32s3-usb.bin -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

해시가 일치하는지 확인한 다음 아래 두 명령을 실행합니다. 검증이 끝나면 전원을 끄고 시험용 FAT32 카드를 넣어 다시 켭니다.

```powershell
py -m esptool --chip esp32s3 --port COM4 write_flash 0x0 eardrop-rust-esp32s3-usb.bin
py -m esptool --chip esp32s3 --port COM4 verify_flash 0x0 eardrop-rust-esp32s3-usb.bin
```

1. 날짜와 시각, 배터리 잔량, SD 여유 공간과 전송 대기 건수가 표시되는지 확인합니다. 기기에 시각이 설정되어 있지 않으면 날짜와 시각 대신 대시가 표시됩니다. 30초 이상 재부팅 없이 유지되는지 확인합니다. 시리얼 로그를 보는 경우 `Recorder ready`와 `Panel worker started`, `Upload worker started`를 확인할 수 있습니다.
2. BOOT를 짧게 눌러 녹음을 시작하고, 3초 이상 지난 뒤 다시 짧게 눌러 마칩니다. LED가 꺼지고 대기 화면 하단에 잠시 `녹음 완료`이 표시되는지 확인합니다. 시리얼 로그에는 `Recording saved`가 표시됩니다.
3. 서버를 설정하지 않았다면 카드의 `rec/unsynced/`에서 WAV와 같은 이름의 JSON을 확인합니다. 서버가 설정되어 있다면 녹음기 재부팅 없이 PC 수신 목록에 녹음이 나타나는지 확인합니다.

기본 설정에서는 서버 주소가 비어 있어 녹음을 카드에 보관합니다. 목록 재생, 시각 동기화, 설정 AP, 절전 및 SD 펌웨어 갱신은 이 시험판에서 준비 중입니다.

## 이전 상태로 복구

전원을 끄고 시험 카드를 뺍니다. 같은 기기에서 만든 8MB 백업의 SHA256이 보관한 값과 일치할 때만 복원하세요.

```powershell
Get-FileHash .\before-rust.bin -Algorithm SHA256
py -m esptool --chip esp32s3 --port COM4 write_flash 0x0 before-rust.bin
py -m esptool --chip esp32s3 --port COM4 verify_flash 0x0 before-rust.bin
```

검증 후 전원을 끄고 원래 카드를 되넣습니다. 백업이 없다면 기존 안정판 Windows 키트의 USB 최초 설치 절차로 안정판 펌웨어를 다시 설치할 수 있습니다. 이 경우 내부 설정의 복원 범위는 8MB 백업과 다릅니다. 기존 SD 카드 원본은 보존하세요.

[Waveshare 기기 사양](https://docs.waveshare.com/ESP32-S3-ePaper-1.54G) · [Espressif USB 명령](https://docs.espressif.com/projects/esptool/en/release-v4/esp32s3/esptool/basic-commands.html) · [ESP-IDF 파티션 표](https://docs.espressif.com/projects/esp-idf/en/v5.4.4/esp32s3/api-guides/partition-tables.html)

## SD 카드 설정

- 기기가 부팅할 때 FAT32 카드의 `config.json`이 없으면 기본 설정으로 새 파일을 만듭니다. 기본 설정에는 Wi-Fi나 전송 서버가 들어 있지 않습니다.
- 기존 설정과 녹음을 유지하려면 그대로 사용합니다. 설정만 새로 만들려면 기기를 끈 뒤 카드 리더에서 `config.json`을 `config.old.json`으로 이름을 바꾸고 카드를 다시 넣습니다. 다음 부팅에 기본 설정을 만듭니다.
- 카드 전체를 비우려면 필요한 데이터를 복사한 뒤 카드 리더를 사용해 해당 카드만 FAT32로 포맷합니다. USB 펌웨어 설치 단계는 PC에 SD 드라이브를 제공하지 않습니다.
