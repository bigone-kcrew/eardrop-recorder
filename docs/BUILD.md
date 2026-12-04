# 펌웨어 빌드 (Windows 예시)

예: `D:\arduino-cli`에서 명령 프롬프트(cmd)를 열고 실행한다. `firmware` 폴더를 `D:\arduino-cli\firmware`에 둔다.

## 한 번만
```
arduino-cli lib install ArduinoJson
```
ESP32 코어 `esp32:esp32@3.2.0`이 필요하다(설치 방법: `docs/firmware-flash-guide.html` 2단계).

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

## 현장 확인
`docs/FIELD_CHECKLIST.md` 순서대로 확인한다.
