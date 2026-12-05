# 펌웨어 빌드 (Windows 예시)

예: `D:\arduino-cli`에서 명령 프롬프트(cmd)를 열고 실행한다. `firmware` 폴더를 `D:\arduino-cli\firmware`에 둔다.

## 한 번만
```
arduino-cli core update-index
arduino-cli core install esp32:esp32@3.2.0
arduino-cli lib install ArduinoJson@7.4.2
```
ESP32 코어 `esp32:esp32@3.2.0`이 필요하다(설치 방법: `docs/firmware-flash-guide.html` 2단계).
CI와 맞추려면 Arduino CLI `1.6.0`을 쓴다. ArduinoJson은 현재 코드의 `JsonDocument` API에 맞는 7.x의 [공식 7.4.2 릴리즈](https://github.com/bblanchon/ArduinoJson/releases/tag/v7.4.2)로 고정한다.

## 컴파일 / 굽기 / 모니터
```
arduino-cli compile --fqbn esp32:esp32:esp32s3:PSRAM=opi,CDCOnBoot=cdc,FlashSize=8M,PartitionScheme=default_8MB firmware\recorder
arduino-cli upload  --fqbn esp32:esp32:esp32s3:PSRAM=opi,CDCOnBoot=cdc,FlashSize=8M,PartitionScheme=default_8MB -p COM3 firmware\recorder
arduino-cli monitor -p COM3 -c baudrate=115200
```
- 기기가 딥슬립이면 BOOT나 PWR로 깨운 뒤 굽는다. 포트가 안 보이면 BOOT를 누른 채 USB를 꽂는다.
- 개발 빌드(모의 수신기용 http 허용): compile/upload 명령 끝에 `--build-property "compiler.cpp.extra_flags=-DRECORDER_DEV_HTTP"`를 붙인다.

## 호스트 테스트 (개발 환경, g++ 필요)
```
bash firmware/tests/run.sh
python3 -m unittest tools/mock_receiver/test_server.py -v
python3 -I tools/syntax_check.py   # 기기 코드 구문 점검(모형 헤더 사용, 진짜 컴파일은 arduino-cli)
```

## 설정 파일
`firmware/config.example.json`을 SD카드 루트에 `config.json`으로 복사해 값을 고친다(토큰·비밀번호는 저장소나 채팅에 올리지 말 것).

설정 키(선택): `play_volume`(재생 음량 10~100, 기본 70), `keep_days`·`keep_days_meeting`(전송 완료본 보존 일수, 0=끔). 설정 모드 웹페이지에서도 바꿀 수 있다.

## SD로 펌웨어 갱신
`firmware.bin`과 `firmware.sha256`(64자리 16진수 한 줄)을 SD 루트에 넣고 전원을 완전히 껐다 켜면 해시가 맞을 때만 갱신한다(배터리 3.8V 이상). 성공하면 `.done`, 해시 불일치·실패는 `.bad`로 이름이 바뀐다. 웹페이지(설정 모드 맨 아래)에서도 같은 방식으로 올릴 수 있다. 잘못된 펌웨어를 올리면 USB로 다시 굽는다.

## GitHub Actions 빌드와 갱신 파일

`.github/workflows/firmware.yml`은 펌웨어·도구·빌드 문서·워크플로 변경의 PR과 브랜치 push, `firmware-v*` 태그 push, 수동 실행(`Actions → Firmware → Run workflow`)에서 실행된다. 태그 push에는 경로 필터가 적용되지 않는다. `pc-v*` 태그는 대상이 아니다.

호스트 테스트와 모형 헤더 구문 점검을 먼저 통과한 뒤 Ubuntu 24.04에서 Arduino CLI 1.6.0, ESP32 코어 3.2.0, ArduinoJson 7.4.2로 실제 컴파일한다. 성공한 빌드는 `firmware` artifact에 아래 두 파일만 담는다.

- `firmware.bin`: `recorder.ino.bin` 앱 이미지. **merged 이미지·bootloader·partition 이미지를 SD나 설정 페이지의 갱신 파일로 쓰면 안 된다.** USB 최초 굽기는 위 Arduino CLI upload 명령을 쓴다.
- `firmware.sha256`: 그 앱 이미지의 SHA-256, 파일명 없이 64자리 소문자 16진수 한 줄.

승인 후 `firmware-v*` 태그를 원격에 push하면 빌드 성공 뒤 같은 태그의 GitHub Release에 두 파일을 첨부한다(릴리즈가 없으면 생성, 이미 펌웨어 자산이 있으면 기존 파일을 보존하고 업로드를 건너뜀). PR·브랜치 push·수동 실행에서는 artifact만 만든다. 빌드 작업은 저장소 읽기 권한만 쓰고, 태그 릴리즈 작업에만 쓰기 권한을 준다. 별도 비밀 키 없이 GitHub가 제공하는 `GITHUB_TOKEN`만 사용한다.

로컬 Linux에서 같은 갱신 파일을 만들려면 저장소 루트에서 실행한다(위 의존성 설치 후):

```bash
bash firmware/tests/run.sh
python3 -I tools/syntax_check.py
arduino-cli compile --jobs 1 --fqbn esp32:esp32:esp32s3:PSRAM=opi,CDCOnBoot=cdc,FlashSize=8M,PartitionScheme=default_8MB --output-dir /tmp/eardrop-fw-build firmware/recorder
cp /tmp/eardrop-fw-build/recorder.ino.bin /tmp/eardrop-fw-build/firmware.bin
sha256sum /tmp/eardrop-fw-build/firmware.bin | cut -d ' ' -f 1 > /tmp/eardrop-fw-build/firmware.sha256
```

릴리즈나 artifact에서 두 파일을 함께 받은 뒤 SD 루트에 복사하거나, 설정 페이지에서 `firmware.bin`과 `firmware.sha256`의 64자리를 넣는다. PC를 기기의 EARDROP 설정용 Wi-Fi에 연결하기 **전에** 파일을 내려받는다(설정용 Wi-Fi에는 인터넷이 없다). SHA-256은 파일 일치 확인이며 전자서명은 아니다.

**검증 상태(2026-12-04):** 임시 폴더에 격리한 위 버전의 도구 모음으로 실제 컴파일·링크와 앱 이미지·SHA-256 파일 생성을 확인했다(앱 이미지 1,544,832바이트). 호스트 테스트 20개와 모형 헤더 구문 점검도 통과했다. GitHub Actions에서는 아직 실행하지 않았으며, 첫 CI 성공과 실제 기기 갱신·TLS 업로드는 별도로 확인해야 한다.

## 현장 확인
`docs/FIELD_CHECKLIST.md` 순서대로 확인한다.
