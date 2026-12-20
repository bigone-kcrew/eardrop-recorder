// 화면에 쓰는 한글 문자열. 글꼴(font_ko.h)은 이 파일과 screens.cpp의 문자열 리터럴에서 글자를 모아 만든다.
// UI 문자열은 여기에만 둔다(다른 곳에 한글을 쓰면 글꼴에 없을 수 있다). 줄바꿈 '\n'은 두 줄 표시.
#pragma once

namespace texts {
constexpr const char* UploadingTitle = "전송 중";
constexpr const char* SdMissing = "SD카드 없음";
constexpr const char* CannotRecord = "녹음할 수 없어요\nSD카드를 넣어 주세요";
constexpr const char* SdFull = "SD카드 가득";
constexpr const char* SdFullLine = "녹음을 마쳤어요\n공간을 비워 주세요";       // 녹음 도중 용량이 떨어져 스스로 종료했을 때
constexpr const char* SdFullBlock = "녹음할 수 없어요\n공간을 비워 주세요";      // 시작하려는데 남은 용량이 부족할 때
constexpr const char* BatteryLow = "배터리 부족";
constexpr const char* BatteryLowLine = "충전 후 다시 켜 주세요";
constexpr const char* BlockedBattery = "충전 후 다시 녹음해 주세요";
constexpr const char* PinMismatch = "인증서 지문 불일치";
constexpr const char* PinInvalid = "인증서 지문 설정 오류";
constexpr const char* PinMissing = "인증서 확인 실패";
constexpr const char* PinCheckLine = "PC의 지문을 확인하세요";
constexpr const char* ConfigCheck = "전송 설정 확인";
constexpr const char* ConfigCheckLine = "SD의 config.json을 확인하세요";
// 앱이 날짜·목록 문구를 조립할 때 쓰는 낱말 (글꼴에 반드시 들어 있어야 한다)
constexpr const char* Weekdays = "일월화수목금토";  // 요일은 이 글자들 중 하나로 표시
constexpr const char* LastPrefix = "마지막";
constexpr const char* JustSentPrefix = "방금 ";
constexpr const char* JustSentSuffix = "건 전송";
constexpr const char* Yesterday = "어제";
constexpr const char* Today = "오늘";
constexpr const char* SetupScan1 = "폰 카메라로";   // 오른쪽 안내 열(12px, 84px 이내): QR을 찍어 기기 Wi-Fi에 접속
constexpr const char* SetupScan2 = "QR을 스캔";
constexpr const char* SetupScan3 = "하세요";
constexpr const char* SetupBrowse1 = "접속 뒤";       // 브라우저 주소창에 입력할 주소 안내
constexpr const char* SetupBrowse2 = "주소창에";
constexpr const char* SetupEnd = "버튼을 누르거나 5분이 지나면 종료";   // (12px)
constexpr const char* Separator = " · ";
constexpr const char* ListHint = "BOOT n번 재생 · PWR 다음·2번 이전";  // 목록 아래 안내(12px, 196px 이내)
// 전송 진행·SD 용량·배터리 경고 문구(format.cpp와 screens가 쓴다)
constexpr const char* About = "약 ";
constexpr const char* Hour = "시간";
constexpr const char* Minute = "분";
constexpr const char* EtaLeft = " 남음";
constexpr const char* Calculating = "계산 중";
constexpr const char* LessThanMinute = "1분 미만 남음";
constexpr const char* SdCheck = "SD 확인 필요";
constexpr const char* Preparing = "준비 중";
constexpr const char* StartWord = "시작";
constexpr const char* AsOf = " 기준";
constexpr const char* BatteryWarnTitle = "배터리 부족";
constexpr const char* BatteryWarnLow = "충전을 준비하세요";
constexpr const char* BatteryWarnCritical = "곧 녹음이 자동으로 끝나요";
constexpr const char* BatteryStopped = "배터리 부족으로\n녹음을 마쳤어요";
}  // namespace texts
