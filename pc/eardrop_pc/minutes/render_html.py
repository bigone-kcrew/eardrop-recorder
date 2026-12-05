import json
import re
from html import escape
from typing import Optional
from urllib.parse import quote

from .. import edits as edits_mod
from .assets import CSS, JS
from .model import Minutes, speaker_label
from .render_md import _fmt_duration, _fmt_marker, abs_clock, fmt_date_ko, fmt_time, marker_target

FAC_BADGE = '<span class="fac-badge">간사</span>'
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


def group_utterances(items: "list[dict]", groups=None, roles=None) -> "list[dict]":
    """말풍선 묶음: 같은 화자의 연이은 발언을 한 묶음으로. assets.JS groupUtterances 와 같은 알고리즘.

    items: [{"i": 발언 위치, "sp": 화자 번호 또는 None}] (화면 순서).
    groups: 소속 목록(순서), roles: {화자: {"group", "facilitator", ...}}.
    결과: [{"sp", "side": "left"|"right"|"center", "items": [i, ...]}].
    - 소속이 있는 화자: 소속 순서로 1번째 왼쪽, 2번째 오른쪽, 3번째 왼쪽, …
    - 소속 없는 간사: 가운데
    - 그 밖의 화자: 그들끼리 처음 나온 순서대로 왼쪽·오른쪽 번갈아(화자 미상(None)은 늘 왼쪽, 순서 셈에서 뺌)
    """
    gidx = {g["id"]: k for k, g in enumerate(groups or [])}
    roles = roles or {}
    order: "dict[int, int]" = {}
    out: "list[dict]" = []
    for it in items:
        sp = it["sp"]
        if out and out[-1]["sp"] == sp:
            out[-1]["items"].append(it["i"])
            continue
        r = (roles.get(sp) or {}) if sp is not None else {}
        if sp is None:
            side = "left"
        elif r.get("group") in gidx:
            side = "left" if gidx[r["group"]] % 2 == 0 else "right"
        elif r.get("facilitator"):
            side = "center"
        else:
            if sp not in order:
                order[sp] = len(order)
            side = "left" if order[sp] % 2 == 0 else "right"
        out.append({"sp": sp, "side": side, "items": [it["i"]]})
    return out


def _palette_options(selected: Optional[str], empty: str) -> str:
    opts = [f'<option value=""{" selected" if not selected else ""}>{_e(empty)}</option>'] if empty else []
    for k, ko in edits_mod.PALETTE_KO.items():
        opts.append(f'<option value="{k}"{" selected" if k == selected else ""}>{ko}</option>')
    return "".join(opts)


def _gtag(g: dict) -> str:
    return f'<span class="gtag pc-{g["color"]}" title="{_e(g["name"])}">{_e(edits_mod.group_tag(g))}</span>'


_INFO_ROWS = (("location", "장소"), ("attendees", "참석자(입력)"), ("memo", "메모"))


def render(m: Minutes, edits: "Optional[edits_mod.Edits]" = None,
           save_url: Optional[str] = None) -> str:
    e = edits or edits_mod.Edits()
    personal = m.mode == "personal"
    hidden = " hidden" if personal else ""
    utts = edits_mod.apply(m.utterances, e)
    info = edits_mod.clean_info(e.info or m.info)
    if personal:
        info.pop("attendees", None)
    groups = [] if personal else edits_mod.clean_groups(e.groups)
    roles = {} if personal else edits_mod.clean_roles(e.roles, groups)
    gmap = {g["id"]: g for g in groups}

    def role(sp: Optional[int]) -> dict:
        return (roles.get(sp) or {}) if sp is not None else {}

    def color_cls(sp: Optional[int]) -> str:
        c = edits_mod.effective_color(role(sp))
        return f" pc-{c}" if c else ""
    audio_src = _audio_src(m.audio_rel)
    has_audio = audio_src is not None

    def label(sp: Optional[int]) -> str:
        if sp is not None:
            custom = (e.names.get(sp) or "").strip()
            if custom:
                return custom
        return speaker_label(m, sp)

    speakers = [] if personal else sorted({u.speaker for u in m.utterances + utts if u.speaker is not None})
    present = sorted({u.speaker for u in utts if u.speaker is not None})
    state = {"names": {str(k): v for k, v in e.names.items()},
             "moves": {str(k): v for k, v in e.moves.items()},
             "speakers": speakers,
             "base": {str(s): speaker_label(m, s) for s in speakers},
             "info": info,
             "groups": groups,
             "roles": {str(k): v for k, v in roles.items()},
             "mode": m.mode, "personal_style": m.personal_style,
             "texts": {str(k): v for k, v in e.texts.items()}}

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
    o.append(f'<style>{CSS}</style></head><body' + (' class="personal"' if personal else '') + '>')
    o.append('<main class="wrap">')

    # 머리 카드
    o.append('<header class="card head">')
    o.append(f'<h1 id="title-text" data-base="{_e(base_title)}">{_e(title)}</h1><dl class="facts">')
    o.append(f"<div><dt>날짜</dt><dd>{_e(fmt_date_ko(m.start_iso))}</dd></div>")
    o.append(f"<div><dt>길이</dt><dd>{_e(_fmt_duration(m.duration_s))}</dd></div>")
    kind = ("강연" if m.personal_style == "lecture" else "음성 메모") if personal else "회의"
    o.append(f"<div><dt>구분</dt><dd>{kind}</dd></div>")
    o.append("</dl>")
    if not personal:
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
    info_label = "기록 정보" if personal else "회의 정보"
    o.append(f'<section id="info" class="info{" editing" if editing else ""}" aria-label="{info_label}">')
    o.append(f'<div class="info-head"><h2>{info_label}</h2>'
             f'<button type="button" id="info-toggle" aria-controls="info-edit" '
             f'aria-expanded="{"true" if editing else "false"}">{"입력 닫기" if editing else info_label + " 수정"}</button></div>')
    o.append('<dl id="info-view" class="info-view">')
    for k, lbl in _INFO_ROWS:
        if personal and k == "attendees":
            continue
        v = info.get(k, "")
        if k == "attendees":
            v = ", ".join(edits_mod.parse_attendees(v))
        o.append(f'<div data-k="{k}"{"" if v else " hidden"}><dt>{lbl}</dt><dd>{_e(v)}</dd></div>')
    o.append("</dl>")
    has_info = any(info.get(k) for k, _ in _INFO_ROWS)
    o.append(f'<p id="info-empty" class="none"{" hidden" if has_info else ""}>입력된 {info_label}가 없습니다.</p>')
    o.append('<div id="info-edit" class="info-edit">')
    o.append(f'<label>제목<input id="info-title" maxlength="200" placeholder="{_e(base_title)}" '
             f'value="{_e(info.get("title", ""))}"></label>')
    o.append(f'<label>장소<input id="info-location" maxlength="200" value="{_e(info.get("location", ""))}"></label>')
    o.append(f'<label class="wide"{hidden}>참석자 (쉼표·줄바꿈으로 구분)<textarea id="info-attendees" maxlength="1000" '
             f'rows="2">{_e(info.get("attendees", ""))}</textarea></label>')
    o.append('<label class="wide">메모<textarea id="info-memo" maxlength="5000" '
             f'rows="3">{_e(info.get("memo", ""))}</textarea></label>')
    if save_url:  # 로컬 화면 전용 안내(.local-only): 수정본 html 에서는 JS stripLocalOnly 가 지운다
        o.append('<p class="hint wide local-only">아래 [저장]을 누르면 회의록 파일(md·html·csv)에 반영됩니다.</p>')
    o.append("</div></section>")
    if has_audio:
        o.append(f'<audio id="player" controls preload="metadata" '
                 f'src="{_e(audio_src)}"></audio>')
        o.append('<label class="click-play"><input type="checkbox" id="click-play"> 발언 내용을 눌러 해당 부분 재생</label>')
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
        o.append(f'<div class="card"><h2>{"핵심 포인트" if personal else "결정 사항"}</h2><ul class="list">')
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
    o.append(f'<button type="button" id="view-toggle"{hidden} aria-pressed="false" '
             'aria-label="보기 전환(말풍선/표)">표로 보기</button>')
    o.append('<span class="sep" aria-hidden="true"></span>')
    o.append('<button type="button" id="select-all" aria-label="모두 선택(보이는 발언)">모두 선택</button>')
    o.append('<button type="button" id="clear-sel" aria-label="선택 해제">선택 해제</button>')
    o.append('<span id="sel-count" aria-live="polite">0개 선택</span>')
    o.append(f'<select id="move-to"{hidden} aria-label="옮길 화자">')
    for sp in speakers:
        o.append(f'<option value="{sp}">{_e(label(sp))}</option>')
    o.append('<option value="new">새 화자</option></select>')
    o.append(f'<button type="button" id="move-btn"{hidden} class="primary" '
             'aria-label="선택한 발언을 이 화자로 옮기기">화자 옮기기</button>')
    o.append('<span class="sep" aria-hidden="true"></span>')
    o.append('<button type="button" id="copy-md" aria-label="마크다운 복사">마크다운 복사</button>')
    o.append('<button type="button" id="save-edited" aria-label="수정본 html 저장">수정본 html 저장</button>')
    o.append('<button type="button" id="revert" aria-label="되돌리기(처음 상태로)">되돌리기</button>')
    if save_url:
        o.append('<button type="button" id="save" class="primary" aria-label="저장">저장</button>')
    o.append("</div>")

    # 소속 편집(순서 = 배치: 1번째 왼쪽, 2번째 오른쪽, …)
    o.append(f'<div id="groups" class="groups"{hidden} role="group" aria-label="소속">')
    o.append('<div class="groups-head"><span class="lbl">소속</span>'
             '<button type="button" id="group-add" aria-label="소속 추가">소속 추가</button>'
             '<span class="hint">위에서부터 왼쪽·오른쪽 번갈아 놓입니다. 소속 없는 간사는 가운데.</span></div>')
    o.append('<ol id="group-list" class="group-list">')
    for k, g in enumerate(groups):
        o.append(f'<li class="grow" data-g="{_e(g["id"])}">{_gtag(g)}'
                 f'<input class="g-name" maxlength="{edits_mod.MAX_GROUP_NAME}" aria-label="소속 이름" '
                 f'value="{_e(g["name"])}">'
                 f'<input class="g-short" maxlength="{edits_mod.MAX_GROUP_SHORT}" placeholder="약칭" '
                 f'aria-label="소속 약칭" value="{_e(g["short"])}">'
                 f'<select class="g-color" aria-label="소속 색">{_palette_options(g["color"], "")}</select>'
                 f'<span class="g-side">{"왼쪽" if k % 2 == 0 else "오른쪽"}</span>'
                 '<button type="button" class="g-up" aria-label="위로">↑</button>'
                 '<button type="button" class="g-down" aria-label="아래로">↓</button>'
                 '<button type="button" class="g-del" aria-label="소속 삭제">삭제</button></li>')
    o.append("</ol></div>")

    # 화자 목록: 소속별로 묶어서(소속 순서, 소속 없음은 마지막)
    def legend_row(sp: int) -> str:
        r = role(sp)
        gopts = "".join(f'<option value="{_e(g["id"])}"{" selected" if g["id"] == r.get("group") else ""}>'
                        f'{_e(g["name"])}</option>' for g in groups)
        return (f'<li class="leg {_sp_class(sp)}{color_cls(sp)}" data-sp="{sp}">'
                f'<i class="dot" aria-hidden="true"></i>'
                f'<input class="rename" data-sp="{sp}" maxlength="40" '
                f'aria-label="화자 {sp} 이름" value="{_e(label(sp))}">'
                f'<select class="role-group" data-sp="{sp}" aria-label="화자 {sp} 소속">'
                f'<option value="">소속 없음</option>{gopts}</select>'
                f'<select class="role-color" data-sp="{sp}" aria-label="화자 {sp} 색">'
                f'{_palette_options(r.get("color"), "기본 색")}</select>'
                f'<label class="fac-lbl"><input type="checkbox" class="role-fac" data-sp="{sp}" '
                f'aria-label="화자 {sp} 간사"{" checked" if r.get("facilitator") else ""}>간사</label>'
                f'<button type="button" class="pick" data-sp="{sp}" '
                f'aria-label="이 화자 발언 전체 선택">전체 선택</button></li>')

    o.append(f'<div id="legend" class="legend"{hidden} role="group" aria-label="화자 목록">')
    for g in groups + [None]:
        gid = g["id"] if g else ""
        head = _gtag(g) if g else '<span class="none">소속 없음</span>'
        o.append(f'<section class="leg-sec" data-g="{_e(gid)}"><div class="leg-h"'
                 f'{"" if groups else " hidden"}>{head}</div><ul class="leg-list">')
        o += [legend_row(sp) for sp in speakers if (role(sp).get("group") or "") == gid]
        o.append("</ul></section>")
    o.append("</div>")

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
    runs = group_utterances([{"i": i, "sp": u.speaker} for i, u in enumerate(utts)], groups, roles)
    group_of = {i: k for k, g in enumerate(runs) for i in g["items"]}
    cur = None
    for i, u in enumerate(utts):
        end_attr = f' data-end="{_num(u.end)}"' if has_audio else ""
        pending = [marker(k, markers[k]) for k in before.get(i, [])]
        if personal:
            o += pending
            o.append(f'<div class="bubble paragraph" data-i="{i}" data-sp="" data-t="{_num(u.start)}"'
                     f'{end_attr}>'
                     f'<input type="checkbox" class="sel" aria-label="문단 {i + 1} 선택">'
                     f'<div class="body">{time_el(u.start, fmt_time(u.start))}'
                     f'<p class="text" contenteditable="true" role="textbox" aria-label="문단 {i + 1} 교정" '
                     f'aria-multiline="true">{_e(u.text)}</p></div></div>')
            continue
        sp = u.speaker
        k = group_of[i]
        if k != cur:
            if cur is not None:
                o.append("</div></div>")
            o += pending
            g = runs[k]
            spv = "" if sp is None else sp
            r = role(sp)
            grp = gmap.get(r.get("group"))
            fac = r.get("facilitator")
            o.append(f'<div class="grp {g["side"]} {_sp_class(sp)}{color_cls(sp)}{" fac" if fac else ""}" '
                     f'data-sp="{spv}"><div class="ghead">{_gtag(grp) if grp else ""}'
                     f'<span class="av" aria-hidden="true">{_e(label(sp)[:1])}</span>'
                     f'<span class="gwho" data-sp="{spv}">{_e(label(sp))}</span>'
                     f'{FAC_BADGE if fac else ""}</div><div class="stack">')
            cur = k
        else:
            o += pending
        o.append(f'<div class="bubble {_sp_class(sp)}{color_cls(sp)}" data-i="{i}" '
                 f'data-sp="{"" if sp is None else sp}" data-t="{_num(u.start)}"'
                 f'{end_attr}>'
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
