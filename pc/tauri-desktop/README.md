# 이어들어 Tauri 데스크톱 시험판

Tauri 2와 shadcn/ui로 구성한 Windows 독립 창입니다. 전사·화자 구분·수신 폴더 조회에는 기존 Rust 코드를 사용합니다. Windows에서는 Microsoft Edge WebView2 Runtime이 필요합니다.

- **받은 녹음**에서 WAV·M4A를 열거나 수신 폴더에서 한 건을 전사합니다.
- **설정**에서 전사 모델과 회의 화자 구분 모델을 고릅니다. 화자 구분은 회의에만 적용됩니다. 외부 실행 엔진은 앱 옆 `engines` 폴더에 준비합니다.
- **결과**에서 HTML·Markdown·TXT·CSV·JSON으로 저장합니다. HTML에서 원본 WAV·M4A를 선택하면 발언 시각부터 재생할 수 있습니다.
- **기기 연결**에서 BOOT를 누른 채 연결한 기기의 COM 포트를 선택합니다. **백업**과 **설치**는 각각 실행하며, 같은 화면에 진행 단계와 검증 결과가 표시됩니다. 무선 수신은 별도 Rust 수신기를 사용합니다.

압축을 풀면 `eardrop-desktop.exe`, [이용안내.html](이용안내.html), `지원` 폴더가 나옵니다. 첫 실행 시 `save`, `output`, `firmware`를 만들며 **설정 → 저장 위치**에서 바꿀 수 있습니다. 동봉된 설치 이미지와 설정 예시는 `지원/firmware`에 있습니다.

빌드는 Windows에서 `npm ci` 후 `npm run tauri -- build --no-bundle -- --locked`로 실행합니다.
