# ESP32-S3 Rust 빌드 실험

**빌드 실험 전용입니다. 기기에 굽거나 SD 갱신·공개 릴리즈에 사용하지 마세요.** 녹음, 화면, 저장, Wi-Fi, TLS, 절전, OTA 및 기존 기기와의 호환성은 구현하거나 검증하지 않았습니다. 기존 펌웨어의 파티션·부트로더·PSRAM 설정은 그대로 적용하지 않았으며, 바이너리는 현행 OTA와 호환된다고 볼 수 없습니다.

별도 ESP32-S3 Xtensa Rust 툴체인(`espup`으로 설치하는 `esp`), ESP-IDF 빌드 전제 패키지, `ldproxy`가 필요합니다. 실험 코드는 BOOT GPIO0와 PWR GPIO18을 풀업 입력으로 설정하고 LOW를 누름으로 읽습니다. 기존 펌웨어의 GPIO 번호와 전기적 입력 설정은 소스에서 대조했습니다. 입력값은 한 번만 읽으며 녹음·설정 진입·기기 전원 유지(GPIO17) 또는 절전 깨우기는 구현하지 않았습니다. SDK는 예제용 ESP-IDF v5.4.4로 고정하며, 기존 Arduino 3.2.0 장치와의 부팅·OTA 호환성은 확인되지 않았습니다.

도구 설치 후 이 폴더에서 `cargo build --locked --release` 또는 `bash ci/build.sh`를 실행합니다. CI에서는 공식 [Xtensa 툴체인 안내](https://docs.espressif.com/projects/rust/book/getting-started/toolchain.html)를 따라 설치하고 위 빌드만 실행하세요. 이 프로젝트는 자동 플래시 runner를 설정하지 않습니다.

현재 상태: Cargo.lock을 생성하고 프로젝트 메타데이터를 확인했습니다. 개발 환경에 Xtensa 툴체인과 ESP-IDF가 없어 실제 ESP32-S3 빌드 및 기기 검증은 미실행입니다.
