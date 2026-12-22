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

기본 설정에서는 서버 주소가 비어 있어 녹음을 카드에 보관합니다. 녹음 목록에서는 녹음 번호만큼 재생 버튼을 눌러 선택합니다. 재생 중인 행에 `재생 중`이 표시되고 아무 버튼을 눌러 정지할 수 있습니다. 절전 및 SD 펌웨어 갱신은 준비 중입니다.

## SD 파일 관리 점검

1. USB로 연결한 대기 상태에서 Windows 앱의 **기기 연결 → 녹음기 SD 카드**를 엽니다. COM 포트를 선택하고 기기 버튼을 누르지 않아도 이전 녹음과 전송 완료 항목이 표시되는지 확인합니다.
2. 시험용 녹음을 WAV로 복사하고 PC에서 재생합니다. 이름을 바꾼 뒤 목록을 다시 읽어 이름이 유지되는지 확인합니다. 그 녹음의 기기 원본을 삭제하고 PC WAV가 남는지 확인합니다.
3. USB를 분리하고 BOOT와 PWR을 2~3초 눌러 QR 설정을 엽니다. PC를 녹음기의 EARDROP Wi-Fi에 연결하고 앱에서 **기기 목록 동기화**를 실행합니다.
4. 여분의 시험용 카드에서만 **SD 카드 포맷**을 시험합니다. PC에서 요청한 뒤 PWR로 한 번 취소해 파일이 남는지 확인합니다. 다시 요청하고 **SD FORMAT** 화면에서 BOOT를 3초간 누른 뒤 놓습니다. 포맷 후 새 녹음을 저장할 수 있는지 확인합니다.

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

## USB로 시각과 설정 보내기

펌웨어를 설치한 뒤 FAT32 카드가 들어 있는 상태로 일반 부팅합니다. USB를 연결한 뒤 BOOT와 PWR을 함께 2~3초 누르고 둘 다 놓습니다. 기기에 **설정 모드**가 표시되면 60초 이내에 설정을 보냅니다. **USB 설정 실패**가 표시되면 시리얼 로그에서 `USB management driver unavailable` 줄을 확인합니다. 시리얼 모니터가 열려 있다면 포트를 닫습니다.

Windows 앱에서는 **녹음기 관리 → 기기 설정**을 엽니다. 대기 화면에서 앱의 **녹음기에 적용**을 누르면 기기에 **PC 설정**이 뜹니다. 30초 안에 BOOT로 승인하거나 PWR로 취소합니다. CLI에서는 아래처럼 실행합니다. Linux는 USB 직렬 포트 접근 권한과 `stty`가 필요합니다.

```text
eardrop-device configure COM3 --sync-time
eardrop-device configure /dev/ttyACM0 --sync-time
eardrop-device configure /dev/ttyACM0 --sync-time recorder-settings.json
```

설정 파일에는 바꿀 키만 넣습니다. 예를 들어 `{"dual_server_buttons":false,"agc":true}`는 단일 서버와 자동 음량 조절을 선택합니다. `wifi`를 보내면 기존 네트워크 목록을 교체합니다. `personal`은 기본 서버이며 `meeting`은 두 서버 방식의 회의 서버입니다. 서버에는 `url`, `token`, `pin`을 지정할 수 있습니다. 실제 Wi-Fi 비밀번호나 토큰이 들어 있는 파일은 본인 PC에 보관하세요.

시각만 동기화하면 기기를 재시작하지 않습니다. 설정을 저장한 경우 기기가 다시 시작되면 대기 화면에 바뀐 버튼 방식과 시각이 표시되는지 확인합니다. 시리얼 출력에는 설정값을 기록하지 않습니다.

## 휴대폰 QR 설정

1. 녹음기와 PC 사이의 데이터 USB를 분리합니다. 대기 화면에서 BOOT와 PWR을 함께 3초 누르면 손을 떼기 전에도 QR 화면이 표시됩니다.
2. 휴대폰 카메라로 기기 화면의 QR을 스캔해 임시 `EARDROP-…` Wi-Fi에 연결합니다. 인터넷이 없어도 이 Wi-Fi 연결을 유지합니다.
3. 아이폰에서 설정 창이 자동으로 열리는지 확인합니다. 열리지 않으면 EARDROP Wi-Fi에 연결된 상태에서 Safari 주소창에 `http://192.168.4.1`을 입력합니다. 시각, Wi-Fi와 서버 설정을 적용할 수 있습니다.
4. 시각만 적용하면 재시작하지 않습니다. 다른 설정을 저장하면 녹음기가 다시 시작합니다. 아무 버튼을 누르거나 5분이 지나도 임시 Wi-Fi가 닫힙니다.

## 이전 펌웨어 기능 복원 점검

- 여분 SD 카드에서 기존 설정의 `dual_server_buttons` 항목 없이 부팅해 BOOT는 메모, PWR은 회의로 동작하는지 확인합니다. 새 카드에는 일반 방식이 적용됩니다.
- 여분 카드에 녹음 중단으로 메타데이터가 없는 시험 WAV를 준비합니다. 부팅 후 목록·재생을 확인하고 기존 WAV와 JSON이 그대로인지 비교합니다.
- 배터리로 5분 대기해 절전 화면을 확인합니다. 일반 방식에서 BOOT는 녹음, PWR은 목록으로 깨웁니다. 두 서버 방식에서는 PWR이 회의를 시작합니다. 대기 화면의 PWR 길게는 전원 끄기입니다.
- 녹음 시작·정지음, 마커 LED 세 번, 재생 항목 번호 비프음을 확인합니다. 큰 WAV를 전송해 기기 화면에서 전송량·속도·남은 시간이 나오고, 전송 중 BOOT로 녹음할 수 있는지 확인합니다.

## PC 단독과 서버 병행 점검

- 기기 설정에서 **PC 단독 (USB)**을 선택합니다. 기존 서버 주소는 보존하고 서버 전송을 멈춥니다.
- 여분 SD에서 시험 녹음 두 건을 만듭니다. 첫 건은 USB 복사 중 연결을 끊어 원본이 남는지 확인합니다. 다시 연결해 PC 저장을 마치면 SD 원본과 대기 건수가 줄고 PC에서 재생되는지 확인합니다.
- **서버 1개** 또는 **서버 2개**로 바꿉니다. 서버 응답 전에는 PC에 복사해도 기기에 원본과 전송 대기가 남는지 확인합니다. 자동 삭제가 켜져 있으면 서버 완료 후 PC 복사본 확인을 거쳐 SD 원본이 정리됩니다.
