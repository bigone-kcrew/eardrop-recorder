# 이어들어 Windows USB 최초 설치 도구

설치 도구는 저장소의 소스 스크립트입니다. Windows 10/11 64비트에서 `설치시작.cmd`를 실행하며, Python과 Arduino CLI 설치는 필요하지 않습니다. 데이터 USB 케이블과 인터넷 연결이 필요합니다. 기존 녹음과 `config.json`은 먼저 백업하고 SD카드를 분리하세요.

이 도구는 사용자의 동의를 받은 뒤 Espressif 공식 GitHub에서 esptool 4.9.1의 Windows ZIP을 다운로드합니다. ZIP과 실행 파일의 SHA-256을 확인하고 임시 폴더에서 실행한 뒤 삭제합니다. Espressif 도구를 이 킷에 포함하지 않습니다. esptool은 GPL-2.0-or-later이며 공식 소스와 라이선스는 https://github.com/espressif/esptool/tree/v4.9.1 에 있습니다.

같은 폴더에 일치하는 네 파일과 `hashes.json`이 필요합니다. 이 파일은 같은 ESP32-S3 빌드에서 가져와야 합니다.

- `bootloader.bin`: Arduino 빌드 `recorder.ino.bootloader.bin`, 플래시 주소 `0x0`
- `partitions.bin`: Arduino 빌드 `recorder.ino.partitions.bin`, 주소 `0x8000`
- `boot_app0.bin`: Arduino ESP32 코어의 `tools/partitions/boot_app0.bin`, 주소 `0xe000`
- `firmware.bin`: Arduino 빌드 `recorder.ino.bin`, 주소 `0x10000`
- `hashes.json`: 네 파일의 이름과 SHA-256을 키와 값으로 둔 JSON 객체

Arduino ESP32 코어 3.2.0의 `platform.txt` 업로드 명령과 동일하게 네 영역만 씁니다. 대상은 Waveshare ESP32-S3-ePaper-1.54G 한 종류입니다. ESP32-S3 칩 검사는 다른 ESP32-S3 보드와 이 보드를 구분하지 못하므로 반드시 사용자가 포트를 확인해야 합니다. 전체 플래시를 지우는 명령은 사용하지 않지만 해당 영역의 기존 펌웨어와 파티션 설정은 바뀝니다. `firmware.bin`은 기존 기기 SD 갱신용과 같습니다.

GitHub Windows CI에서 `ci-check.ps1`은 구문·공식 다운로드 해시·esptool 실행·이미지 누락 시 실패를 확인합니다. 사용자가 연결한 기기에 대한 설치 성공, USB 드라이버와 BOOT 모드, 다운로드 장애 및 실제 녹음은 별도 실기기 시험이 필요합니다.
