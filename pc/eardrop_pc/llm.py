import http.client
import json
import re
import urllib.error
import urllib.parse
import urllib.request

from .merge import Utterance

MAX_CHARS = 60000
MAX_RESPONSE_BYTES = 2 * 1024 * 1024  # 이보다 큰 응답은 읽지 않는다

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


def _parse(content: str) -> dict:
    content = content.strip()
    mt = re.search(r"```(?:json)?\s*(.*?)```", content, re.S)
    if mt:
        content = mt.group(1).strip()
    try:
        d = json.loads(content)
    except ValueError:
        raise LlmError("LLM 응답이 JSON 형식이 아닙니다.") from None
    if (not isinstance(d, dict)
            or not isinstance(d.get("title"), str)
            or not isinstance(d.get("summary"), str)
            or not all(isinstance(d.get(k), list)
                       and all(isinstance(x, str) for x in d[k])
                       for k in ("decisions", "todos"))):
        raise LlmError("LLM 응답의 항목 형식이 올바르지 않습니다.")
    return {k: d[k] for k in ("title", "summary", "decisions", "todos")}


def summarize(url: str, key: str, model: str, utts: "list[Utterance]",
              timeout: float = 120) -> dict:
    if urllib.parse.urlparse((url or "").strip()).scheme.lower() not in ("http", "https"):
        raise LlmError("주소는 http:// 또는 https:// 로 시작해야 합니다.")
    url = url.strip()
    text, truncated = _transcript(utts)
    user = "다음은 회의 전사입니다."
    if truncated:
        user += " (길이 제한으로 중간 부분이 생략되었습니다.)"
    user += "\n\n" + text
    body = json.dumps({
        "model": model,
        "temperature": 0.2,
        "messages": [{"role": "system", "content": SYSTEM_PROMPT},
                     {"role": "user", "content": user}],
    }).encode("utf-8")
    headers = {"Content-Type": "application/json"}
    if key:
        headers["Authorization"] = f"Bearer {key}"
    req = urllib.request.Request(url.rstrip("/") + "/chat/completions",
                                 data=body, headers=headers, method="POST")
    try:
        with _OPENER.open(req, timeout=timeout) as r:
            raw = r.read(MAX_RESPONSE_BYTES + 1)
        if len(raw) > MAX_RESPONSE_BYTES:
            raise LlmError("LLM 응답이 너무 큽니다. 주소와 모델을 확인하세요.")
        payload = json.loads(raw.decode("utf-8"))
        content = payload["choices"][0]["message"]["content"]
        if not isinstance(content, str):
            raise TypeError
    except urllib.error.HTTPError as e:
        if 300 <= e.code < 400:
            raise LlmError("서버가 다른 주소로 이동시켰습니다. 주소를 확인하세요.") from None
        raise LlmError(f"LLM 서버가 오류를 반환했습니다(HTTP {e.code}).") from None
    except (urllib.error.URLError, TimeoutError, OSError, http.client.HTTPException):
        raise LlmError("LLM 서버에 연결하지 못했거나 시간이 초과되었습니다.") from None
    except (ValueError, KeyError, IndexError, TypeError):
        raise LlmError("LLM 응답을 해석하지 못했습니다.") from None
    return _parse(content)
