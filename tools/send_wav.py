#!/usr/bin/env python3
"""임의의 WAV를 서버 규격 1절(start → PUT 조각 → finish)대로 올린다. 표준 라이브러리만 사용.
사용: python3 tools/send_wav.py a.wav --url http://127.0.0.1:8080 --token T1 [--mode personal|meeting] [--chunk-mb 4]
     [--pin <인증서 지문 SHA-256 16진수 64자>] [--recording-id <ID> | --new-id]
모의 수신기(tools/mock_receiver)나 실제 서버 시험용. 기기가 보내는 메타 중 파일에서 알 수 있는 값만 채운다.
recording_id: 기본은 파일 내용의 SHA-256 앞 32자라서, 중간에 끊긴 뒤 같은 파일로 다시 실행하면 서버가 받은 곳부터
       이어 올린다(이미 끝난 파일이면 다시 보내지 않고 완료로 끝난다). --recording-id 로 직접 정하거나,
       --new-id 로 실행마다 새 녹음으로 올릴 수 있다. 파일은 조각씩 읽어 보낸다(전체를 메모리에 올리지 않음).
--token: 토큰이 '-' 로 시작하면 --token=<토큰> 처럼 '=' 로 붙여 쓴다(eardrop-pc 가 만드는 토큰은 '-' 로 시작하지 않음).
--pin: 자체 서명 인증서 서버(eardrop-pc)용. CA 검증 대신 서버 인증서(DER)의 SHA-256 을 이 값과 비교하고,
       다르면 아무것도 보내지 않고 멈춘다. --pin 이 없으면 보통의 CA 인증서 검증을 한다.
"""
import argparse
import hashlib
import hmac
import http.client
import json
import re
import secrets
import ssl
import sys
import time
import urllib.error
import urllib.request
import wave
from datetime import datetime, timedelta, timezone


def pin_matches(der, pin):
    """서버 인증서 DER 의 SHA-256 이 pin(대소문자·콜론 무시)과 같은지."""
    if not der:
        return False
    want = pin.replace(":", "").lower()
    return hmac.compare_digest(hashlib.sha256(der).hexdigest(), want)


class PinMismatch(Exception):
    pass


class PinnedHTTPSConnection(http.client.HTTPSConnection):
    """CA 검증 대신 지문을 비교한다(호스트 이름 검증도 하지 않음). 지문이 다르면 요청을 보내기 전에 끊는다."""

    def __init__(self, host, pin, timeout=60):
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
        ctx.check_hostname = False
        ctx.verify_mode = ssl.CERT_NONE  # 대신 아래 connect() 에서 지문을 비교한다
        super().__init__(host, timeout=timeout, context=ctx)
        self._pin = pin

    def connect(self):
        super().connect()
        if not pin_matches(self.sock.getpeercert(binary_form=True), self._pin):
            self.close()
            raise PinMismatch("서버 인증서 지문이 --pin 값과 다릅니다. 아무것도 보내지 않았습니다.")


def make_opener(pin=None):
    if not pin:
        return urllib.request.build_opener()

    class Handler(urllib.request.HTTPSHandler):
        def https_open(self, req):
            return self.do_open(lambda host, timeout=60, **kw: PinnedHTTPSConnection(host, pin, timeout), req)

    return urllib.request.build_opener(Handler)


_OPENER = urllib.request.build_opener()
MAX_STUCK = 5  # 서버 위치가 이만큼 연속으로 앞으로 가지 않으면 포기한다


def call(method, url, token, body=None, ctype="application/json"):
    req = urllib.request.Request(url, data=body, method=method, headers={"Authorization": "Bearer " + token, "Content-Type": ctype})
    try:
        with _OPENER.open(req, timeout=60) as r:
            return r.status, json.loads(r.read() or b"{}")
    except urllib.error.HTTPError as e:
        try:
            return e.code, json.loads(e.read() or b"{}")
        except ValueError:
            return e.code, {}


def file_digest(path, block=1 << 20):
    """(SHA-256 16진수, 크기). 파일을 조각씩 읽는다."""
    h, n = hashlib.sha256(), 0
    with open(path, "rb") as f:
        for blk in iter(lambda: f.read(block), b""):
            h.update(blk)
            n += len(blk)
    return h.hexdigest(), n


def pick_recording_id(sha, given=None, new=False):
    """--recording-id 가 있으면 그 값, --new-id 면 무작위, 아니면 파일 해시 앞 32자(같은 파일 = 같은 녹음)."""
    if given:
        return given
    if new:
        return secrets.token_hex(16)
    return sha[:32]


def main(argv=None):
    global _OPENER
    ap = argparse.ArgumentParser()
    ap.add_argument("wav")
    ap.add_argument("--url", required=True)
    ap.add_argument("--token", required=True)
    ap.add_argument("--mode", default="personal", choices=["personal", "meeting"])
    ap.add_argument("--chunk-mb", type=float, default=4.0)
    ap.add_argument("--pin", help="서버 인증서 지문(SHA-256, 16진수 64자). 자체 서명 인증서 서버용")
    g = ap.add_mutually_exclusive_group()
    g.add_argument("--recording-id", help="보낼 recording_id([0-9A-Za-z_-] 1~64자). 기본: 파일 SHA-256 앞 32자")
    g.add_argument("--new-id", action="store_true", help="실행마다 새 recording_id(이어올리기 안 함)")
    a = ap.parse_args(argv)
    if a.recording_id is not None and not re.fullmatch(r"[0-9A-Za-z_-]{1,64}", a.recording_id):
        ap.error("--recording-id 는 영문·숫자·_·- 1~64자여야 합니다")
    if a.pin is not None:
        if not re.fullmatch(r"[0-9a-fA-F]{64}", a.pin.replace(":", "")):
            ap.error("--pin 은 SHA-256 16진수 64자여야 합니다")
        if not a.url.lower().startswith("https://"):
            ap.error("--pin 은 https:// 주소에만 쓸 수 있습니다")
    _OPENER = make_opener(a.pin)
    try:
        upload(a)
    except PinMismatch as e:
        sys.exit(str(e))


def upload(a):
    sha, total = file_digest(a.wav)
    rid = pick_recording_id(sha, a.recording_id, a.new_id)
    with wave.open(a.wav) as w:
        rate, dur = w.getframerate(), w.getnframes() / w.getframerate()
    kst = timezone(timedelta(hours=9))
    meta = {"recording_id": rid, "mode": a.mode, "device_id": "send_wav", "start": datetime.now(kst).isoformat(timespec="seconds"),
            "time_valid": True, "duration_s": round(dur, 1), "sample_rate": rate, "markers": [], "dropped_bytes": 0, "recovered": False,
            "sha256": sha, "fw_version": "test", "total_bytes": total}
    base = a.url.rstrip("/") + "/ingest/" + a.mode
    st, r = call("POST", base + "/start", a.token, json.dumps(meta).encode())
    if st != 200:
        sys.exit(f"start 실패 {st} {r}")
    uid, off, size = r["upload_id"], r["offset"], max(1, int(a.chunk_mb * 1024 * 1024))
    if r.get("done"):
        off = total  # 이미 다 받은 녹음: 조각은 보내지 않고 finish 로 확인만 한다
    elif off:
        print(f"이어 올리기: {off}/{total} bytes 부터", flush=True)
    t0, sent, stuck = time.time(), 0, 0
    with open(a.wav, "rb") as f:
        while off < total:
            f.seek(off)
            chunk = f.read(size)
            st, r = call("PUT", f"{base}/{uid}?offset={off}", a.token, chunk, "application/octet-stream")
            before = off
            if st == 200 and isinstance(r.get("received"), int):
                sent += len(chunk)
                off = r["received"]
            elif st == 409 and isinstance(r.get("offset"), int):
                off = r["offset"]  # 서버가 확정한 위치부터 다시
            elif st == 409:
                sys.exit(f"전송 실패 409 {r}: 서버가 이 녹음을 받을 수 없다고 했습니다"
                         f"{'(id_conflict: 같은 recording_id 에 다른 내용, --new-id 로 다시 시도)' if r.get('error') == 'id_conflict' else ''}"
                         " / server refused this upload")
            else:
                sys.exit(f"전송 실패 {st} {r}")
            stuck = stuck + 1 if off <= before else 0
            if stuck >= MAX_STUCK:
                sys.exit(f"전송 실패: 서버 위치가 {MAX_STUCK}번 연속 진전이 없습니다(offset={off}) / no progress, giving up")
            print(f"\r{off}/{total} bytes", end="", flush=True)
    st, r = call("POST", f"{base}/{uid}/finish", a.token, json.dumps({"sha256": sha}).encode())
    print(f"\nfinish {st} {r}  ({sent / 1024 / max(time.time() - t0, 1e-6):.0f} KB/s)  recording_id={rid}")
    sys.exit(0 if st == 200 and r.get("ok") else 1)


if __name__ == "__main__":
    main()
