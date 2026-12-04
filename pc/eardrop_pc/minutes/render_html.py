import json
import re
from html import escape
from typing import Optional
from urllib.parse import quote

from .. import edits as edits_mod
from .assets import CSS, JS
from .model import Minutes, speaker_label
from .render_md import _fmt_duration, _fmt_marker, abs_clock, fmt_date_ko, fmt_time, marker_target

EMPTY_NOTICE = "전사된 내용이 없습니다(무음이거나 인식된 말이 없음)."


def _e(s) -> str:
    return escape(str(s), quote=True)


def safe_json(obj) -> str:
    """<script> 안에 넣어도 빠져나갈 수 없는 JSON(<, >, &, U+2028/2029 이스케이프)."""
    s = json.dumps(obj, ensure_ascii=False, separators=(",", ":"))
    for ch, rep in (("<", "\\u003c"), (">", "\\u003e"), ("&", "\\u0026"),
                    ("\u2028", "\\u2028"), ("\u2029", "\\u2029")):
        s = s.replace(ch, rep)
    return s


_SCHEME = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")


def _audio_src(rel) -> Optional[str]:
    """녹음 폴더 기준 상대 경로만 허용: //host·스킴 경로는 버리고, 앞 슬래시 하나는 뗀다."""
    if not rel:
        return None
    rel = str(rel).replace("\\", "/")
    if rel.startswith("//"):  # 프로토콜 상대 주소(//host/…)는 외부 주소이므로 버린다
        return None
    rel = rel.lstrip("/")
    if not rel or _SCHEME.match(rel):
        return None
    return quote(rel, safe="/")


def _items(v) -> "list[str]":
    """LLM 요약의 목록 값을 정규화: None→[], 문자열→[하나], 문자열·숫자 외 항목은 버린다."""
    if v is None:
        return []
    if isinstance(v, str):
        return [v] if v.strip() else []
    if not isinstance(v, (list, tuple)):
        v = [v]
    out = []
    for x in v:
        if isinstance(x, bool) or not isinstance(x, (str, int, float)):
            continue
        x = str(x)
        if x.strip():
            out.append(x)
    return out


def _sp_class(sp: Optional[int]) -> str:
    return "sp-none" if sp is None else f"sp-{(sp - 1) % 8 + 1}"


def _num(x: float) -> str:
    return str(round(float(x), 3))


def group_utterances(items: "list[dict]") -> "list[dict]":
    """말풍선 묶음: 같은 화자의 연이은 발언을 한 묶음으로. assets.JS groupUtterances 와 같은 알고리즘.

    items: [{"i": 발언 위치, "sp": 화자 번호 또는 None}] (화면 순서).
    결과: [{"sp", "side": "left"|"right", "items": [i, ...]}]. 화자가 처음 나온 순서대로
    왼쪽·오른쪽을 번갈아 정하고, 화자 미상(None)은 늘 왼쪽(순서 셈에서 뺌).
    """
    order: "dict[int, int]" = {}
    groups: "list[dict]" = []
    for it in items:
        sp = it["sp"]
        if groups and groups[-1]["sp"] == sp:
            groups[-1]["items"].append(it["i"])
            continue
        if sp is None:
            side = "left"
        else:
            if sp not in order:
                order[sp] = len(order)
            side = "left" if order[sp] % 2 == 0 else "right"
        groups.append({"sp": sp, "side": side, "items": [it["i"]]})
    return groups


_INFO_ROWS = (("location", "장소"), ("attendees", "참석자(입력)"), ("memo", "메모"))


def render(m: Minutes, edits: "Optional[edits_mod.Edits]" = None,
           save_url: Optional[str] = None) -> str:
    e = edits or edits_mod.Edits()
    utts = edits_mod.apply(m.utterances, e)
    info = edits_mod.clean_info(e.info or m.info)
    audio_src = _audio_src(m.audio_rel)
    has_audio = audio_src is not None

    def label(sp: Optional[int]) -> str:
        if sp is not None:
            custom = (e.names.get(sp) or "").strip()
            if custom:
                return custom
        return speaker_label(m, sp)

    speakers = sorted({u.speaker for u in m.utterances + utts if u.speaker is not None})
    present = sorted({u.speaker for u in utts if u.speaker is not None})
    state = {"names": {str(k): v for k, v in e.names.items()},
             "moves": {str(k): v for k, v in e.moves.items()},
             "speakers": speakers,
             "base": {str(s): speaker_label(m, s) for s in speakers},
             "info": info}

    def who(sp: Optional[int]) -> str:
        return f'<span class="who" data-sp="{"" if sp is None else sp}">{_e(label(sp))}</span>'

    def time_el(t: float, text: str, cls: str = "time") -> str:
        clock = abs_clock(m.start_iso, t)
        tip = f' title="실제 시각 {_e(clock)}"' if clock else ""
        if has_audio:
            return (f'<button type="button" class="{cls}" data-t="{_num(t)}" '
                    f'aria-label="{_e(text)} 위치부터 재생"{tip}>{_e(text)}</button>')
        return f'<span class="{cls}"{tip}>{_e(text)}</span>'

    o: "list[str]" = []
    base_title = m.title or "제목 없음"
    title = info.get("title") or base_title
    o.append("<!doctype html>")
    o.append('<html lang="ko"><head><meta charset="utf-8">')
    o.append('<meta name="viewport" content="width=device-width, initial-scale=1">')
    if save_url:
        o.append(f'<meta name="eardrop-save-url" content="{_e(save_url)}">')
    o.append(f"<title>{_e(title)}</title>")
    o.append(f"<style>{CSS}</style></head><body>")
    o.append('<main class="wrap">')

    # 머리 카드
    o.append('<header class="card head">')
    o.append(f'<h1 id="title-text" data-base="{_e(base_title)}">{_e(title)}</h1><dl class="facts">')
    o.append(f"<div><dt>날짜</dt><dd>{_e(fmt_date_ko(m.start_iso))}</dd></div>")
    o.append(f"<div><dt>길이</dt><dd>{_e(_fmt_duration(m.duration_s))}</dd></div>")
    o.append(f"<div><dt>구분</dt><dd>{'회의' if m.mode == 'meeting' else '개인'}</dd></div>")
    o.append("</dl>")
    o.append('<div class="people"><span class="lbl">화자</span>')
    if present:
        for sp in present:
            o.append(f'<span class="chip {_sp_class(sp)}"><i class="dot" aria-hidden="true"></i>{who(sp)}</span>')
    else:
        o.append('<span class="none">(없음)</span>')
    o.append("</div>")
    if m.markers:
        o.append('<div class="people"><span class="lbl">★ 표시</span>')
        for k, t in enumerate(sorted(m.markers)):
            o.append(f'<a class="chip star" href="#mk-{k}">★ {_e(_fmt_marker(t))}</a>')
        o.append("</div>")
    # 회의 정보: 로컬 화면(저장 주소 있음)은 입력 상태, 단독 파일·수정본은 읽기 상태(수정 버튼으로 전환)
    editing = bool(save_url)
    o.append(f'<section id="info" class="info{" editing" if editing else ""}" aria-label="회의 정보">')
    o.append('<div class="info-head"><h2>회의 정보</h2>'
             f'<button type="button" id="info-toggle" aria-controls="info-edit" '
             f'aria-expanded="{"true" if editing else "false"}">{"입력 닫기" if editing else "회의 정보 수정"}</button></div>')
    o.append('<dl id="info-view" class="info-view">')
    for k, lbl in _INFO_ROWS:
        v = info.get(k, "")
        if k == "attendees":
            v = ", ".join(edits_mod.parse_attendees(v))
        o.append(f'<div data-k="{k}"{"" if v else " hidden"}><dt>{lbl}</dt><dd>{_e(v)}</dd></div>')
    o.append("</dl>")
    has_info = any(info.get(k) for k, _ in _INFO_ROWS)
    o.append(f'<p id="info-empty" class="none"{" hidden" if has_info else ""}>입력된 회의 정보가 없습니다.</p>')
    o.append('<div id="info-edit" class="info-edit">')
    o.append(f'<label>제목<input id="info-title" maxlength="200" placeholder="{_e(base_title)}" '
             f'value="{_e(info.get("title", ""))}"></label>')
    o.append(f'<label>장소<input id="info-location" maxlength="200" value="{_e(info.get("location", ""))}"></label>')
    o.append('<label class="wide">참석자 (쉼표·줄바꿈으로 구분)<textarea id="info-attendees" maxlength="1000" '
             f'rows="2">{_e(info.get("attendees", ""))}</textarea></label>')
    o.append('<label class="wide">메모<textarea id="info-memo" maxlength="5000" '
             f'rows="3">{_e(info.get("memo", ""))}</textarea></label>')
    if save_url:  # 로컬 화면 전용 안내(.local-only): 수정본 html 에서는 JS stripLocalOnly 가 지운다
        o.append('<p class="hint wide local-only">아래 [저장]을 누르면 회의록 파일(md·html·csv)에 반영됩니다.</p>')
    o.append("</div></section>")
    if has_audio:
        o.append(f'<audio id="player" controls preload="metadata" '
                 f'src="{_e(audio_src)}"></audio>')
    o.append("</header>")

    # 요약 카드
    if m.summary is not None:
        s = m.summary if isinstance(m.summary, dict) else {"summary": m.summary}
        text = s.get("summary")
        text = str(text) if isinstance(text, (str, int, float)) and not isinstance(text, bool) else ""
        paras = [p.strip() for p in text.split("\n\n") if p.strip()]
        o.append('<section class="grid">')
        o.append('<div class="card sum"><h2>요약</h2>')
        o += [f"<p>{_e(p)}</p>" for p in paras] or ['<p class="none">(없음)</p>']
        o.append("</div>")
        o.append('<div class="card"><h2>결정 사항</h2><ul class="list">')
        o += [f"<li>{_e(d)}</li>" for d in _items(s.get("decisions"))] or ['<li class="none">(없음)</li>']
        o.append("</ul></div>")
        o.append('<div class="card"><h2>할 일</h2><ul class="list todo">')
        o += [f'<li><span class="box" aria-hidden="true"></span>{_e(t)}</li>'
              for t in _items(s.get("todos"))] or ['<li class="none">(없음)</li>']
        o.append("</ul></div></section>")

    # 전사 카드
    o.append('<section class="card tx"><h2>전체 전사</h2>')
    o.append('<div class="toolbar" role="toolbar" aria-label="전사 도구">')
    o.append('<input id="q" type="search" placeholder="검색" aria-label="발언 검색">')
    o.append('<button type="button" id="view-toggle" aria-pressed="false" '
             'aria-label="보기 전환(말풍선/표)">표로 보기</button>')
    o.append('<span class="sep" aria-hidden="true"></span>')
    o.append('<button type="button" id="select-all" aria-label="모두 선택(보이는 발언)">모두 선택</button>')
    o.append('<button type="button" id="clear-sel" aria-label="선택 해제">선택 해제</button>')
    o.append('<span id="sel-count" aria-live="polite">0개 선택</span>')
    o.append('<select id="move-to" aria-label="옮길 화자">')
    for sp in speakers:
        o.append(f'<option value="{sp}">{_e(label(sp))}</option>')
    o.append('<option value="new">새 화자</option></select>')
    o.append('<button type="button" id="move-btn" class="primary" '
             'aria-label="선택한 발언을 이 화자로 옮기기">화자 옮기기</button>')
    o.append('<span class="sep" aria-hidden="true"></span>')
    o.append('<button type="button" id="copy-md" aria-label="마크다운 복사">마크다운 복사</button>')
    o.append('<button type="button" id="save-edited" aria-label="수정본 html 저장">수정본 html 저장</button>')
    o.append('<button type="button" id="revert" aria-label="되돌리기(처음 상태로)">되돌리기</button>')
    if save_url:
        o.append('<button type="button" id="save" class="primary" aria-label="저장">저장</button>')
    o.append("</div>")

    o.append('<ul id="legend" class="legend" aria-label="화자 목록">')
    for sp in speakers:
        o.append(f'<li class="leg {_sp_class(sp)}" data-sp="{sp}">'
                 f'<i class="dot" aria-hidden="true"></i>'
                 f'<input class="rename" data-sp="{sp}" maxlength="40" '
                 f'aria-label="화자 {sp} 이름" value="{_e(label(sp))}">'
                 f'<button type="button" class="pick" data-sp="{sp}" '
                 f'aria-label="이 화자 발언 전체 선택">전체 선택</button></li>')
    o.append("</ul>")

    o.append('<div id="transcript" class="transcript">')
    if not utts:
        o.append(f'<p class="none">{EMPTY_NOTICE}</p>')
    markers = sorted(m.markers)
    # ★ 는 그 시각을 포함하는 발언(없으면 다음 발언) 앞에, 붙을 발언이 없으면 맨 끝에 (md·csv 와 같은 규칙)
    before: "dict[int, list[int]]" = {}
    tail: "list[int]" = []
    for k, t in enumerate(markers):
        i = marker_target(utts, t)
        (tail if i is None else before.setdefault(i, [])).append(k)

    def marker(k: int, t: float) -> str:
        return (f'<div class="marker" id="mk-{k}" data-t="{_num(t)}">'
                f'{time_el(t, "★ " + _fmt_marker(t), "mtime")}</div>')

    # 같은 화자의 연이은 발언은 한 묶음(.grp)으로; ★ 는 제 위치에(묶음 사이 또는 묶음 안 줄 사이)
    groups = group_utterances([{"i": i, "sp": u.speaker} for i, u in enumerate(utts)])
    group_of = {i: k for k, g in enumerate(groups) for i in g["items"]}
    cur = None
    for i, u in enumerate(utts):
        pending = [marker(k, markers[k]) for k in before.get(i, [])]
        sp = u.speaker
        k = group_of[i]
        if k != cur:
            if cur is not None:
                o.append("</div></div>")
            o += pending
            g = groups[k]
            spv = "" if sp is None else sp
            o.append(f'<div class="grp {g["side"]} {_sp_class(sp)}" data-sp="{spv}">'
                     f'<div class="ghead"><span class="av" aria-hidden="true">{_e(label(sp)[:1])}</span>'
                     f'<span class="gwho" data-sp="{spv}">{_e(label(sp))}</span></div><div class="stack">')
            cur = k
        else:
            o += pending
        o.append(f'<div class="bubble {_sp_class(sp)}" data-i="{i}" '
                 f'data-sp="{"" if sp is None else sp}" data-t="{_num(u.start)}">'
                 f'<input type="checkbox" class="sel" aria-label="발언 {i + 1} 선택">'
                 f'<div class="body"><div class="meta">{who(sp)}'
                 f'{time_el(u.start, fmt_time(u.start))}</div>'
                 f'<p class="text">{_e(u.text)}</p></div></div>')
    if cur is not None:
        o.append("</div></div>")
    o += [marker(k, markers[k]) for k in tail]
    o.append("</div></section>")
    o.append('<div id="toast" role="status" aria-live="polite" hidden></div>')
    o.append("</main>")
    o.append(f'<script type="application/json" id="eardrop-state">{safe_json(state)}</script>')
    o.append(f"<script>{JS}</script>")
    o.append("</body></html>")
    return "\n".join(o) + "\n"
