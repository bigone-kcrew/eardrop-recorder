import http.client
import ipaddress
import json
import re
import socket
import urllib.error
import urllib.parse
import urllib.request

from .merge import Utterance

MAX_CHARS = 60000
MAX_RESPONSE_BYTES = 2 * 1024 * 1024  # 이보다 큰 응답은 읽지 않는다
DEFAULT_TIMEOUT = 180

# 요약용 공급자. url·model 은 고르면 채워지는 기본값(모델은 바꿀 수 있음), extra 는 요청 본문에 더한다.
PRESETS = {
    "exaone": {"label": "EXAONE (LG AI연구원)", "url": "https://api.exaone.ai/v1",
               "model": "k-exaone_v2.5", "extra": {"reasoning_effort": "low"}},
    "openrouter": {"label": "OpenRouter", "url": "https://openrouter.ai/api/v1",
                   "model": "openai/gpt-oss-120b", "extra": {}},
    "nim": {"label": "NVIDIA NIM", "url": "https://integrate.api.nvidia.com/v1",
            "model": "nvidia/nemotron-3-ultra-550b-a55b", "extra": {}},
    "custom": {"label": "직접 지정 (Ollama·vLLM·사내 서버 등)", "url": "", "model": "", "extra": {}},
}

_HEADER_NAME = re.compile(r"[A-Za-z0-9-]{1,64}")
_RESERVED_HEADERS = {"host", "content-length", "content-type", "transfer-encoding", "connection",
                     "authorization"}

SYSTEM_PROMPT = (
    "당신은 회의록 작성 도우미입니다. 사용자가 주는 전사를 읽고 반드시 엄격한 JSON "
    "객체 하나만 출력하세요. 키는 정확히 title(문자열), summary(문자열), "
    "decisions(문자열 배열), todos(문자열 배열) 네 개입니다. 한국어로 작성하고 "
    "JSON 외의 설명은 쓰지 마세요."
)


class LlmError(Exception):
    pass


class _NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


_OPENER = urllib.request.build_opener(_NoRedirect)


def _mmss(sec: float) -> str:
    s = max(0, int(sec))
    return f"{s // 60:02d}:{s % 60:02d}"


def _transcript(utts: "list[Utterance]") -> "tuple[str, bool]":
    lines = []
    for u in utts:
        who = "화자 미상" if u.speaker is None else f"화자 {u.speaker}"
        lines.append(f"[{_mmss(u.start)}] {who}: {u.text}")
    text = "\n".join(lines)
    if len(text) <= MAX_CHARS:
        return text, False
    half = MAX_CHARS // 2
    return text[:half] + "\n...(중간 생략)...\n" + text[-half:], True


_KEYS = ("title", "summary", "decisions", "todos")


def _first_object(content: str):
    """추론 글·코드 울타리가 섞인 답에서 요약 키가 있는 첫 JSON 객체를 꺼낸다. 없으면 None."""
    content = re.sub(r"<think>.*?</think>", "", content, flags=re.S | re.I)
    dec = json.JSONDecoder()
    for m in re.finditer(r"\{", content):
        try:
            d, _ = dec.raw_decode(content, m.start())
        except ValueError:
            continue
        if isinstance(d, dict) and any(k in d for k in _KEYS):
            return d
    return None


def _parse(content: str) -> dict:
    d = _first_object(content)
    if d is None:
        raise LlmError("LLM 응답이 JSON 형식이 아닙니다. 모델이 JSON으로 답하도록 지원하는지, "
                       "모델 이름이 맞는지 확인하세요.")
    if (not isinstance(d.get("title"), str)
            or not isinstance(d.get("summary"), str)
            or not all(isinstance(d.get(k), list)
                       and all(isinstance(x, str) for x in d[k])
                       for k in ("decisions", "todos"))):
        raise LlmError("LLM 응답의 항목 형식이 올바르지 않습니다.")
    return {k: d[k] for k in _KEYS}


def check_header(name: str, value: str) -> None:
    """추가 인증 헤더(예: 게이트웨이 키) 검사. 잘못되면 LlmError(한국어)."""
    if not name and not value:
        return
    if not _HEADER_NAME.fullmatch(name or "") or name.lower() in _RESERVED_HEADERS:
        raise LlmError("추가 헤더 이름은 영문·숫자·- 만 쓸 수 있고, Host·Authorization 같은 "
                       "기본 헤더는 쓸 수 없습니다.")
    if len(value) > 4096 or any(c in value for c in "\r\n\0"):
        raise LlmError("추가 헤더 값에 줄바꿈을 넣을 수 없고 4096자 이하여야 합니다.")


def is_local(url: str) -> bool:
    """주소가 이 PC나 내부망(사설 IP·점 없는 이름·.local)인지 대략 판단한다. 안내 문구용일 뿐이다."""
    try:
        host = (urllib.parse.urlparse((url or "").strip()).hostname or "").lower()
    except ValueError:
        return False
    if not host:
        return False
    if host == "localhost" or host.endswith(".local") or host.endswith(".localhost"):
        return True
    try:
        ip = ipaddress.ip_address(host)
    except ValueError:
        return "." not in host  # 내부망 컴퓨터 이름(예: gpu-box)
    return ip.is_loopback or ip.is_private or ip.is_link_local


def _post(url: str, key: str, body: dict, timeout: float, header) -> str:
    """OpenAI 호환 {url}/chat/completions 에 보내고 choices[0].message.content 를 돌려준다."""
    if urllib.parse.urlparse((url or "").strip()).scheme.lower() not in ("http", "https"):
        raise LlmError("주소는 http:// 또는 https:// 로 시작해야 합니다.")
    url = url.strip()
    headers = {"Content-Type": "application/json"}
    if header and (header[0] or header[1]):
        check_header(header[0], header[1])
        headers[header[0]] = header[1]
    if key:
        headers["Authorization"] = f"Bearer {key}"
    req = urllib.request.Request(url.rstrip("/") + "/chat/completions",
                                 data=json.dumps(body).encode("utf-8"), headers=headers, method="POST")
    timeout_msg = "LLM 서버가 제한 시간 안에 답하지 않았습니다. 설정에서 대기 시간을 늘리거나 서버 상태를 확인하세요."
    try:
        with _OPENER.open(req, timeout=timeout) as r:
            raw = r.read(MAX_RESPONSE_BYTES + 1)
        if len(raw) > MAX_RESPONSE_BYTES:
            raise LlmError("LLM 응답이 너무 큽니다. 주소와 모델을 확인하세요.")
        payload = json.loads(raw.decode("utf-8"))
        content = payload["choices"][0]["message"]["content"]
        if content is None:
            content = ""
        if not isinstance(content, str):
            raise TypeError
    except urllib.error.HTTPError as e:
        e.close()
        if 300 <= e.code < 400:
            raise LlmError("서버가 다른 주소로 이동시켰습니다. 주소를 확인하세요.") from None
        if e.code in (401, 403):
            raise LlmError(f"키가 올바르지 않거나 권한이 없습니다(HTTP {e.code}). 키를 확인하세요.") from None
        if e.code == 404:
            raise LlmError("주소나 모델 이름을 찾을 수 없습니다(HTTP 404). 주소 끝이 /v1 인지, "
                           "모델 이름이 맞는지 확인하세요.") from None
        raise LlmError(f"LLM 서버가 오류를 반환했습니다(HTTP {e.code}).") from None
    except urllib.error.URLError as e:
        if isinstance(e.reason, (TimeoutError, socket.timeout)):
            raise LlmError(timeout_msg) from None
        raise LlmError("LLM 서버에 연결하지 못했습니다. 주소와 인터넷 연결, 서버가 켜져 있는지 확인하세요.") from None
    except TimeoutError:
        raise LlmError(timeout_msg) from None
    except (OSError, http.client.HTTPException):
        raise LlmError("LLM 서버에 연결하지 못했거나 연결이 끊겼습니다.") from None
    except (ValueError, KeyError, IndexError, TypeError):
        raise LlmError("LLM 응답을 해석하지 못했습니다. OpenAI 호환 주소(…/v1)인지 확인하세요.") from None
    return content


def summarize(url: str, key: str, model: str, utts: "list[Utterance]",
              timeout: float = DEFAULT_TIMEOUT, extra: "dict | None" = None, header=None,
              mode: str = "meeting", style: str = "memo") -> dict:
    """extra 는 요청 본문에 더하는 값(공급자별). model·messages 같은 기본 항목은 덮어쓰지 못한다.
    header 는 Bearer 키와 별도로 보낼 (이름, 값) 하나."""
    text, truncated = _transcript(utts)
    user = "다음은 회의 전사입니다."
    if truncated:
        user += " (길이 제한으로 중간 부분이 생략되었습니다.)"
    user += "\n\n" + text
    body = dict(extra or {})
    prompt = SYSTEM_PROMPT
    if mode == "personal":
        kind = "강연 기록" if style == "lecture" else "음성 메모"
        prompt = (f"당신은 {kind} 정리 도우미입니다. 전사를 시간 흐름과 문맥에 맞게 정리하세요. "
                  "반드시 JSON 객체만 답하세요: title(제목 문자열), summary(요약 문자열), "
                  "decisions(핵심 포인트 문자열 배열), todos(할 일 문자열 배열). "
                  "회의 참석자나 합의·결정 사항을 만들어 내지 마세요. 내용에 없는 할 일은 빈 배열로 쓰세요.")
    body.update({
        "model": model,
        "temperature": 0.2,
        "messages": [{"role": "system", "content": prompt},
                     {"role": "user", "content": user}],
    })
    return _parse(_post(url, key, body, timeout, header))


def test_connection(url: str, key: str, model: str, timeout: float = 60,
                    extra: "dict | None" = None, header=None) -> None:
    """짧은 대화 한 번으로 주소·키·모델을 확인한다. 실패하면 LlmError(한국어, 키는 넣지 않음)."""
    if not (url or "").strip():
        raise LlmError("주소를 먼저 넣어 주세요.")
    body = dict(extra or {})
    body.update({"model": model, "messages": [{"role": "user", "content": "연결 시험입니다. OK 라고만 답하세요."}]})
    _post(url, key, body, min(float(timeout), 60.0), header)
