"""기기(녹음기)에 넣을 설정값 글과 이 PC의 IPv4 주소 목록."""
import socket


def device_config(host: str, port: int, token: str, fingerprint: str) -> str:
    url = f"https://{host}:{int(port)}"
    return "\n".join([
        "[eardrop 기기 설정값]",
        "기기 설정 화면의 서버 칸에 아래 값을 그대로 넣으세요.",
        f"주소: {url}",
        f"토큰: {token}",
        f"인증서 지문(SHA-256): {fingerprint}",
        "토큰은 비밀번호와 같습니다. 다른 사람에게 보여 주지 마세요.",
    ])


def local_ipv4() -> "list[str]":
    """이 PC의 IPv4 주소(127.x 제외). 기본 경로 주소를 맨 앞에 둔다."""
    found = []
    try:
        # UDP connect 는 패킷을 보내지 않고 기본 경로의 출발 주소만 정한다(192.0.2.1 = 문서용 예약 주소).
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
            s.connect(("192.0.2.1", 9))
            found.append(s.getsockname()[0])
    except OSError:
        pass
    try:
        for info in socket.getaddrinfo(socket.gethostname(), None, socket.AF_INET):
            found.append(info[4][0])
    except OSError:
        pass
    out = []
    for ip in found:
        if not ip.startswith("127.") and ip != "0.0.0.0" and ip not in out:
            out.append(ip)
    return out
