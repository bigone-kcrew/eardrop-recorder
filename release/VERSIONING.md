# 버전과 릴리즈

키트 버전에는 SemVer를 사용합니다. Git 태그는 `vMAJOR.MINOR.PATCH`로 만들고, 현장 확인 중인 후보판에는 `-rc.N`을 붙입니다. 태그는 배포에 사용한 `main` 커밋을 가리키며, 한 번 올린 태그와 첨부 파일은 덮어쓰지 않습니다.

- MAJOR는 호환성을 깨는 변경, MINOR는 호환 기능 추가, PATCH는 수정에 사용합니다.
- Windows 앱, 수신기, USB 기기 관리 도구와 펌웨어는 구성품별 버전과 빌드 커밋을 `release/components.json`에 기록합니다. 구성품을 재사용할 때는 빌드 출처를 유지합니다.
- 릴리즈 하나에 Windows 키트와 Linux USB 도구를 모으고, 자산명에 키트 버전을 넣습니다. ZIP에는 이용안내와 확인값을 넣습니다.
- 배포 전에 Windows 독립 창과 HTML 내보내기, ESP32-S3 빌드, 자산 무결성을 확인합니다. 실기기 검증 범위를 릴리즈 노트에 적고 변경은 `CHANGELOG.md`에 New, Change, Fix로 구분합니다.
