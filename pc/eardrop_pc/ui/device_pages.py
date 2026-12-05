"""설정 AP에 연결하기 전 준비한 서버 값과 펌웨어를 같은 화면에서 보낸다."""
from .pages import e, layout, card, hidden_csrf


def transfer_form(mode, url, token, fingerprint, csrf):
    fields = {"mode": mode, "url": url, "token": token, "pin": fingerprint}
    hidden = "".join(f'<input type="hidden" name="{e(k)}" value="{e(v)}">' for k, v in fields.items())
    return card("PC에서 녹음기로 설정 보내기 (권장)",
                '<p>이 화면을 열어 둔 채 녹음기를 설정 모드(BOOT+PWR 함께 3초)로 켜고, '
                'PC의 Wi-Fi를 화면에 나온 EARDROP-XXXX로 바꾸세요. 암호도 기기 화면에 있습니다.</p>'
                f'<p>보낼 주소: <strong>{e(url)}</strong> · 용도: {"음성 메모·강연" if mode == "personal" else "회의"}</p>'
                '<p>원래 공유기에서 쓰던 PC 주소를 그대로 보냅니다. 다른 용도 서버와 Wi-Fi·녹음 설정은 보존됩니다. '
                '저장 후에는 PC를 원래 Wi-Fi로 되돌리세요.</p>'
                f'<form id="device-server-form" method="post" action="/device/server">{hidden_csrf(csrf)}{hidden}'
                '<button type="submit" class="primary">이 설정을 녹음기에 보내기</button></form>'
                '<p id="device-server-result" role="status" aria-live="polite"></p>'
                '<p class="muted">firmware-v0.4.0 이상에서 지원합니다. v0.3.0은 먼저 USB나 기기 설정 페이지로 펌웨어를 갱신하세요. '
                '전송 중에는 이 화면을 새로 고치지 마세요.</p>')


def firmware_panel():
    return card("녹음기 펌웨어 갱신",
                '<ol><li>PC가 인터넷에 연결되어 있을 때 펌웨어를 먼저 내려받으세요.</li>'
                '<li>녹음기를 충분히 충전하고 설정 모드로 켠 뒤, PC를 EARDROP-XXXX Wi-Fi에 연결하세요.</li>'
                '<li>기기에 보내기를 누르면 해시와 배터리를 확인한 뒤 갱신하고 다시 시작합니다.</li></ol>'
                '<div class="row"><button type="button" id="device-fw-download">펌웨어 내려받기</button>'
                '<button type="button" id="device-fw-upload" disabled>기기에 펌웨어 보내기</button></div>'
                '<p id="device-fw-result" role="status" aria-live="polite"></p>'
                '<p class="muted">공식 GitHub 저장소의 firmware-v 태그에서 firmware.bin과 SHA-256을 받습니다. '
                '서명 검증은 아직 없으며, HTTPS 다운로드와 SHA-256으로 파일 손상을 확인합니다. '
                '3.8V 미만이거나 배터리를 읽을 수 없으면 쓰지 않습니다. 앱을 다시 시작하면 다시 내려받아야 합니다.</p>'
                '<p class="muted">firmware-v0.3.0에서 처음 올릴 때는 USB 또는 기기 설정 페이지를 이용하세요. '
                '현재 공개 릴리즈에 바이너리가 없다면 내려받기가 안내와 함께 중단됩니다.</p>')


def page(csrf):
    return layout("기기 설정·펌웨어", firmware_panel()
                  + '<p><a href="/devices">기기 연결에서 새 토큰과 서버 설정 준비하기</a></p>'
                  + script(), csrf, "/devices")


def script():
    return '<script src="/static/device.js"></script>'
