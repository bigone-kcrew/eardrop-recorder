"""로컬 화면 HTML. 모든 값은 escape 해서 넣는다. 스크립트·스타일은 /static 의 파일만 쓴다(인라인 없음)."""
from datetime import datetime
from html import escape
from urllib.parse import urlparse

from .. import __version__, llm
from ..minutes.render_md import fmt_date_ko

STATUS_LABEL = {"received": ("받음", ""), "processing": ("처리 중", "info"),
                "done": ("완료", "ok"), "failed": ("실패", "bad")}
MODE_LABEL = {"personal": "개인", "meeting": "회의"}
ON = ' class="on" aria-current="page"'
NAV = (("/", "홈"), ("/results", "결과"), ("/devices", "기기 연결"), ("/settings", "설정"))


def e(s) -> str:
    return escape(str(s), quote=True)


def layout(title: str, body: str, csrf: str, active: str = "") -> str:
    nav = "".join(
        f'<a href="{href}"{ON if href == active else ""}>{e(label)}</a>'
        for href, label in NAV)
    return (
        "<!doctype html>\n"
        '<html lang="ko"><head><meta charset="utf-8">'
        '<meta name="viewport" content="width=device-width, initial-scale=1">'
        f'<meta name="eardrop-csrf" content="{e(csrf)}">'
        f"<title>{e(title)} · eardrop</title>"
        '<link rel="stylesheet" href="/static/style.css"></head><body>'
        f'<header class="top"><span class="brand">eardrop</span><nav>{nav}</nav></header>'
        f'<main class="wrap"><h1>{e(title)}</h1>{body}</main>'
        f'<footer class="foot">eardrop-pc {e(__version__)}</footer>'
        '<script src="/static/app.js"></script></body></html>')


def card(title: str, body: str, cls: str = "") -> str:
    h = f"<h2>{e(title)}</h2>" if title else ""
    return f'<section class="card {cls}">{h}{body}</section>'


def badge(text: str, kind: str = "") -> str:
    return f'<span class="badge {kind}">{e(text)}</span>'


def hidden_csrf(csrf: str) -> str:
    return f'<input type="hidden" name="csrf" value="{e(csrf)}">'


def post_button(action: str, label: str, csrf: str, cls: str = "", fields: "dict | None" = None) -> str:
    extra = "".join(f'<input type="hidden" name="{e(k)}" value="{e(v)}">' for k, v in (fields or {}).items())
    return (f'<form method="post" action="{e(action)}" class="inline js-post">{hidden_csrf(csrf)}{extra}'
            f'<button type="submit" class="{cls}">{e(label)}</button></form>')


def notice(msg: str, kind: str = "bad") -> str:
    return f'<p class="notice {kind}" role="alert">{e(msg)}</p>'


def _dur(sec) -> str:
    try:
        sec = int(float(sec or 0))
    except (TypeError, ValueError):
        sec = 0
    return f"{sec // 60}분 {sec % 60}초" if sec >= 60 else f"{sec}초"


def home(recs, status: dict, csrf: str) -> str:
    running = status.get("running")
    ctl = (post_button("/process", "처리 시작", csrf, "primary")
           + post_button("/cancel", "취소", csrf))
    prog = (f'<div id="worker-status" class="status" data-poll="1" aria-live="polite">'
            f'{e(_status_text(status))}</div>'
            f'<div class="bar" aria-hidden="true"><i id="worker-bar"></i></div>')
    top = card("처리", f'<div class="row">{ctl}</div>{prog}'
               '<p class="muted">받음·실패 상태의 녹음을 오래된 순서로 하나씩 처리합니다. '
               '각 녹음의 문서 형식을 고르려면 아래에서 선택하고 이것만 처리를 누르세요. '
               '전체 처리와 자동 처리는 녹음의 기본 형식을 사용합니다. '
               '처리가 끝난 녹음은 여기서 형식을 바꿔 다시 처리할 수 없습니다.</p>')
    counts = {k: sum(1 for r in recs if r.status == k) for k in STATUS_LABEL}
    summary = card("현황", '<dl class="facts">'
                   f'<div><dt>전체</dt><dd>{len(recs)}개</dd></div>'
                   + "".join(f'<div><dt>{e(STATUS_LABEL[k][0])}</dt><dd>{counts[k]}개</dd></div>'
                             for k in ("received", "processing", "done", "failed"))
                   + "</dl>")
    if not recs:
        table = '<p class="muted">아직 받은 녹음이 없습니다. 기기 연결 화면에서 녹음기를 연결하세요.</p>'
    else:
        rows = []
        for r in recs:
            label, kind = STATUS_LABEL.get(r.status, (r.status, ""))
            act = ""
            if r.status == "done":
                act = f'<a class="btn" href="/rec/{e(r.rid)}/minutes">회의록 열기</a>'
            elif r.status in ("received", "failed") and not running:
                selected = "meeting" if r.mode == "meeting" else "memo"
                options = "".join(f'<option value="{key}"{" selected" if key == selected else ""}>{label}</option>'
                                  for key, label in (("memo", "음성 메모"), ("lecture", "강연"), ("meeting", "회의")))
                act = (f'<form method="post" action="/process/{e(r.rid)}" class="record-action js-post">'
                       f'{hidden_csrf(csrf)}<label>문서 형식<select name="format">{options}</select></label>'
                       '<button type="submit">이것만 처리</button></form>')
            err = f'<div class="err">{e(r.error)}</div>' if r.error else ""
            rows.append(
                f'<tr><td>{e(fmt_date_ko(r.start_iso))}</td><td class="nw">{e(MODE_LABEL.get(r.mode, r.mode))}</td>'
                f'<td class="nw">{e(_dur(r.duration_s))}</td><td class="nw">{badge(label, kind)}{err}</td>'
                f'<td class="act">{act}</td></tr>')
        table = ('<div class="table-scroll"><table><thead><tr><th>시작</th><th class="nw">구분</th><th class="nw">길이</th>'
                 '<th class="nw">상태</th><th class="act"></th></tr></thead>'
                 f'<tbody>{"".join(rows)}</tbody></table></div>')
    return layout("받은 녹음", card("기기 전송", '<p id="receive-status" aria-live="polite">수신 대기 중</p>') + f'<div class="grid home">{top}{summary}</div>' + card("목록", table), csrf, "/")


def _status_text(st: dict) -> str:
    if not st.get("running"):
        return "대기 중"
    pct = int(round(float(st.get("progress") or 0) * 100))
    return f"처리 중: {st.get('rid', '')} · {st.get('stage') or '준비'} {pct}%"


def results(items, csrf: str) -> str:
    """items: (rec, title, folder) 목록."""
    if not items:
        body = '<p class="muted">아직 만들어진 회의록이 없습니다.</p>'
    else:
        rows = "".join(
            f'<tr><td>{e(title)}</td><td class="nw">{e(fmt_date_ko(r.start_iso))}</td>'
            f'<td><code class="path">{e(folder)}</code></td>'
            f'<td class="act"><a class="btn primary" href="/rec/{e(r.rid)}/minutes">열기·화자 편집</a> '
            f'<a class="btn" href="/rec/{e(r.rid)}/transcript.csv" download>CSV(엑셀)</a></td></tr>'
            for r, title, folder in items)
        body = ('<table><thead><tr><th>제목</th><th class="nw">시작</th><th>폴더</th><th class="act"></th></tr></thead>'
                f"<tbody>{rows}</tbody></table>"
                '<p class="muted">폴더 안에 minutes.md·minutes.html·transcript.csv가 있습니다. '
                '"열기"에서 회의 정보(제목·장소·참석자·메모)를 적거나 화자 이름을 고치고 저장하면 '
                '세 파일이 다시 만들어집니다.</p>')
    return layout("결과", card("회의록", body), csrf, "/results")


def settings_page(s, models, diarizers: dict, hw_info, problems, recommended: str, csrf: str,
                  download: dict, error: str = "", diar_models=()) -> str:
    """models·diar_models: (ModelInfo, downloaded) 목록. 요약 키·추가 헤더 값은 절대 출력하지 않는다."""
    out = notice(error) if error else ""

    # 모델 내려받기 (설정 폼과 분리: form 안에 form 을 둘 수 없다)
    dl_rows = []
    for m, have in models:
        act = (badge("받음", "ok") if have
               else post_button(f"/models/{m.id}/download", "내려받기", csrf))
        rec = " " + badge("추천", "info") if m.id == recommended else ""
        dl_rows.append(f"<tr><td>{e(m.label)}{rec}</td><td class=\"nw\">{m.size_mb:,}MB</td><td class=\"nw\">{m.min_ram_gb}GB 이상</td>"
                       f'<td class="muted">{e(m.note)}</td><td class="act">{act}</td></tr>')
    def dl_status(ms):
        # 내려받기 상태는 그 모델이 있는 카드에만 보인다. app.js 는 data-dl 목록으로 같은 규칙을 따른다.
        ids = [m.id for m, _ in ms]
        text = _download_text(download) if download.get("model") in ids else ""
        return (f'<div class="status" data-poll="1" data-dl="{e(" ".join(ids))}" aria-live="polite">'
                f'{e(text)}</div>')

    grid = card("음성 인식 모델",
                '<table><thead><tr><th>모델</th><th class="nw">크기</th><th class="nw">필요 RAM</th><th>설명</th><th class="act"></th></tr></thead>'
                f'<tbody>{"".join(dl_rows)}</tbody></table>' + dl_status(models), "span-2")
    if diar_models:
        rows = "".join(
            f"<tr><td>{e(m.label)}</td><td class=\"nw\">{m.size_mb:,}MB</td><td class=\"nw\">{m.min_ram_gb}GB 이상</td>"
            f'<td class="muted">{e(m.note)}</td>'
            f'<td class="act">{badge("받음", "ok") if have else post_button(f"/models/{m.id}/download", "내려받기", csrf)}</td></tr>'
            for m, have in diar_models)
        grid += card("화자분리 모델 (선택)",
                    '<table><thead><tr><th>모델</th><th class="nw">크기</th><th class="nw">필요 RAM</th><th>설명</th><th class="act"></th></tr></thead>'
                    f"<tbody>{rows}</tbody></table>" + dl_status(diar_models) +
                    '<p class="muted">Hugging Face에서 받으며 OpenMDW-1.1 라이선스 적용. 모델만 받아서는 동작하지 않습니다. torch(CPU용)와 transformers 개발판 같은 '
                    "추가 패키지를 직접 설치해야 합니다(읽어보세요.txt·사용설명서 참고, 아직 실제 PC에서 확인 못 함). "
                    "모델: nvidia/Nemotron-3-Diarization. 화자 번호만 붙이며 누구인지는 알려 주지 않습니다.</p>")

    radios = "".join(
        f'<label class="opt"><input type="radio" name="stt_model" value="{e(m.id)}"'
        f'{" checked" if m.id == s.stt_model else ""}> {e(m.label)}'
        f'{"" if have else " <span class=muted>(아직 받지 않음)</span>"}</label>'
        for m, have in models)
    diar = "".join(
        f'<label class="opt"><input type="radio" name="diar" value="{e(k)}"'
        f'{" checked" if k == s.diar else ""}> {e(v)}</label>'
        for k, v in diarizers.items())
    diar_personal = "".join(
        f'<label class="opt"><input type="radio" name="diar_personal" value="{e(k)}"'
        f'{" checked" if k == s.diar_personal else ""}> {e(v)}</label>'
        for k, v in diarizers.items())
    styles = "".join(
        f'<label class="opt"><input type="radio" name="personal_style" value="{k}"'
        f'{" checked" if k == s.personal_style else ""}> {label}</label>'
        for k, label in (("memo", "음성 메모"), ("lecture", "강연 기록")))
    def chk(name, on, label):
        return (f'<label class="opt"><input type="checkbox" name="{name}" value="1"'
                f'{" checked" if on else ""}> {e(label)}</label>')

    form = (
        f'<form method="post" action="/settings" class="stack">{hidden_csrf(csrf)}<div class="fgrid">'
        f'<fieldset><legend>사용할 모델</legend>{radios}</fieldset>'
        f'<fieldset><legend>회의 화자 구분</legend>{diar}</fieldset>'
        f'<fieldset><legend>개인 화자 구분</legend>{diar_personal}'
        '<p class="muted">기본은 화자분리 안 함. 개인 결과에는 화자를 표시하지 않습니다.</p></fieldset>'
        f'<fieldset><legend>개인 요약 형식</legend>{styles}'
        '<p class="muted">기기의 개인 모드로 녹음한 메모·강연에 적용합니다. 요약에는 AI 연결이 필요합니다.</p></fieldset>'
        '<fieldset><legend>출력 폴더</legend>'
        f'<input type="text" name="output_dir" value="{e(s.output_dir)}" placeholder="예: C:\\Users\\나\\Documents\\회의록">'
        '<p class="muted">회의록 폴더가 여기에 만들어집니다. 전체 경로로 적어 주세요.</p></fieldset>'
        + _llm_fieldset(s) +
        '<fieldset><legend>처리</legend>'
        f'{chk("copy_audio", s.copy_audio, "회의록 폴더에 음성 파일도 복사")}'
        f'{chk("auto_process", s.auto_process, "녹음을 받으면 바로 처리")}</fieldset>'
        '<fieldset><legend>기기 수신 포트</legend>'
        f'<input type="number" name="ingest_port" min="1024" max="65535" value="{int(s.ingest_port)}">'
        '<p class="muted">바꾸면 프로그램을 다시 시작해야 적용됩니다.</p></fieldset></div>'
        '<div class="row"><button type="submit" class="primary">저장</button></div></form>')

    avx = {True: "지원", False: "지원 안 함", None: "알 수 없음"}[hw_info.avx2]
    hw = (f'<dl class="facts"><div><dt>CPU 코어</dt><dd>{hw_info.cores}개</dd></div>'
          f'<div><dt>RAM</dt><dd>{hw_info.ram_gb:.1f}GB</dd></div>'
          f'<div><dt>AVX2</dt><dd>{e(avx)}</dd></div>'
          f'<div><dt>디스크 여유</dt><dd>{hw_info.free_disk_gb:.1f}GB</dd></div></dl>')
    if problems:
        hw += '<ul class="problems">' + "".join(f"<li>{e(p)}</li>" for p in problems) + "</ul>"
    else:
        hw += f'<p>{badge("문제 없음", "ok")} 추천 모델: {e(recommended)}</p>'
    grid += card("사양 점검", hw, "" if diar_models else "span-2")
    grid += card("설정", form, "span-2")
    return layout("설정", out + f'<div class="grid settings">{grid}</div>', csrf, "/settings")


def _llm_where(s) -> str:
    """지금 저장된 설정이면 전사 글이 어디로 가는지(주소로 대략 판단한 안내 문구)."""
    if not (s.llm_url or "").strip():
        return "지금은 요약을 쓰지 않습니다. 전사 글은 어디로도 보내지 않습니다."
    host = urlparse(s.llm_url.strip()).hostname or s.llm_url
    if s.llm_provider == "custom" and llm.is_local(s.llm_url):
        return (f"지금 주소({host})는 이 PC 또는 내부망으로 보입니다. 내부망 서버는 다른 PC일 수 있으며, "
                "전사 글은 해당 서버로 전송됩니다. 주소만 보고 판단한 안내이므로 "
                "그 서버가 다시 외부로 보내는지는 직접 확인하세요.")
    return f"지금 설정이면 요약할 때 전사 글 전체가 외부 서버 {host} 로 전송됩니다."


def _llm_fieldset(s) -> str:
    def chk(name, label):
        return f'<label class="opt"><input type="checkbox" name="{name}" value="1"> {e(label)}</label>'

    radios = "".join(
        f'<label class="opt"><input type="radio" name="llm_provider" value="{e(k)}"'
        f' data-url="{e(p["url"])}" data-model="{e(p["model"])}"'
        f'{" checked" if k == s.llm_provider else ""}> {e(p["label"])} '
        + (badge("외부 전송", "bad") if k != "custom" else badge("주소에 따라 다름", "info"))
        + "</label>"
        for k, p in llm.PRESETS.items())
    preset = s.llm_provider != "custom"
    key_ph = "저장됨 (바꾸려면 새 키 입력)" if s.llm_key else "없음"
    hv_ph = "저장됨 (바꾸려면 새 값 입력)" if s.llm_header_value else "없음"
    where = notice(_llm_where(s), "info" if s.llm_provider == "custom" and llm.is_local(s.llm_url) else "bad")
    return (
        '<fieldset id="llm-box"><legend>요약용 AI 연결 (선택)</legend>'
        f'<div role="radiogroup" aria-label="요약 공급자">{radios}</div>'
        '<p class="muted">EXAONE·OpenRouter·NVIDIA NIM을 고르면 요약할 때 전사 글이 그 회사 서버로 전송됩니다. '
        '"직접 지정"은 이 PC나 내부망의 서버(Ollama·vLLM 등)를 쓸 수 있습니다. 내부망 서버는 다른 PC일 수 있고, '
        '그 서버의 외부 전송 여부는 별도로 확인해야 합니다.</p>'
        f'{where}'
        f'<label>주소<input type="text" name="llm_url" id="llm-url" value="{e(s.llm_url)}"'
        f'{" readonly" if preset else ""} placeholder="예: http://localhost:11434/v1"></label>'
        f'<label>모델<input type="text" name="llm_model" id="llm-model" value="{e(s.llm_model)}"></label>'
        f'<label>키<input type="password" name="llm_key" value="" autocomplete="off" placeholder="{e(key_ph)}"></label>'
        '<details><summary>추가 인증 헤더 (직접 지정 서버용, 선택)</summary>'
        f'<label>헤더 이름<input type="text" name="llm_header_name" value="{e(s.llm_header_name)}"'
        ' placeholder="예: X-Api-Key" maxlength="64"></label>'
        f'<label>헤더 값<input type="password" name="llm_header_value" value="" autocomplete="off"'
        f' placeholder="{e(hv_ph)}"></label>'
        '<p class="muted">사내 게이트웨이처럼 Bearer 키 말고 다른 헤더가 필요할 때만 씁니다. 값은 키처럼 다시 보여 주지 않습니다.</p>'
        '</details>'
        f'<label>대기 시간(초)<input type="number" name="llm_timeout" min="30" max="600" value="{int(s.llm_timeout)}"></label>'
        f'{chk("llm_key_clear", "저장된 키·추가 헤더 값 지우기")}'
        '<p class="muted">주소를 비우면 요약 없이 전사만 만듭니다. 키 칸을 비워 두면 저장된 키를 그대로 씁니다. '
        '공급자나 주소를 바꾸면 저장된 키와 추가 헤더 값은 지워집니다. 새 주소에 맞는 키를 넣어 주세요.</p>'
        '<div class="row"><button type="button" id="llm-test">연결 시험</button>'
        '<span id="llm-test-msg" class="muted" aria-live="polite"></span></div>'
        '<p class="muted">연결 시험은 화면에 적힌 값으로 짧은 대화를 한 번 보내 봅니다(전사 글은 보내지 않음). '
        '저장은 따로 눌러야 합니다.</p></fieldset>')


def _download_text(d: dict) -> str:
    if d.get("running"):
        return f"내려받는 중: {d.get('model')} …"
    if d.get("error"):
        return f"내려받기 실패({d.get('model')}): {d.get('error')}"
    if d.get("model"):
        return f"내려받기 완료: {d.get('model')}"
    return ""


_TRANSFER_STEPS = (
    '<p><strong>휴대폰으로 옮기는 방법</strong> (기기 설정 페이지는 휴대폰에서 엽니다)</p><ol>'
    "<li>위 <strong>기기 설정값 복사</strong>를 누르고, 복사한 글을 휴대폰으로 보내세요"
    "(메신저의 '나에게 보내기', 문자, 메일, AirDrop 등). 손으로 옮겨 적지 마세요.</li>"
    "<li>녹음기를 설정 모드로 켭니다(BOOT+PWR를 함께 3초). 화면에 나온 EARDROP-XXXX Wi-Fi에 "
    "휴대폰을 연결하고(암호는 녹음기 화면의 8자리 숫자), 브라우저에서 192.168.4.1 을 엽니다.</li>"
    "<li>받은 글에서 주소·토큰·인증서 지문을 하나씩 길게 눌러 복사해 설정 페이지의 같은 칸에 붙여 넣고 저장합니다.</li>"
    "<li>모두 넣은 뒤 이 화면을 닫으세요. 토큰을 잃어버렸다면 이 토큰을 폐기하고 새로 발급하면 됩니다.</li></ol>")


def devices(tokens, ips, fingerprint: str, port: int, csrf: str, issued: str = "", error: str = "",
            alerts=(), device_panel="") -> str:
    out = "".join(notice(a) for a in alerts if a)  # 인증서·수신 포트 문제(시작할 때 생김)
    out += notice(error) if error else ""
    if issued:
        # 준비한 토큰이 들어 있는 전송 폼을 수동 입력 안내보다 먼저 보여 준다.
        out += device_panel
        device_panel = ""
        out += card("직접 입력하기 (대안)",
                    '<p>PC에서 전송할 수 없으면 설정값을 복사해 휴대폰에서 직접 입력하세요. '
                    '<strong>이 값은 지금 한 번만</strong> 보입니다.</p>'
                    f'<textarea id="pair-text" class="mono" rows="7" readonly>{e(issued)}</textarea>'
                    '<div class="row"><button type="button" data-copy="pair-text">기기 설정값 복사</button>'
                    '<span id="copy-msg" class="muted" aria-live="polite"></span></div>'
                    + _TRANSFER_STEPS, "hl")

    host_opts = "".join(f'<option value="{e(ip)}">{e(ip)}</option>' for ip in ips) or \
        '<option value="">(IP를 찾지 못함)</option>'
    issue = (f'<form method="post" action="/tokens" class="stack">{hidden_csrf(csrf)}'
             '<label>이름<input type="text" name="label" maxlength="40" required placeholder="예: 내 녹음기"></label>'
             '<label>용도<select name="mode"><option value="personal">개인</option>'
             '<option value="meeting">회의</option></select></label>'
             f'<label>이 PC 주소<select name="host">{host_opts}</select></label>'
             '<div class="row"><button type="submit" class="primary">토큰 발급</button></div></form>'
             '<p class="muted">발급 후 PC를 녹음기의 설정 Wi-Fi에 연결해 전송할 수 있습니다. '
             '연결할 수 없으면 휴대폰으로 복사해 직접 입력할 수 있습니다.</p>')
    left = card("기기 추가", issue)

    if tokens:
        rows = "".join(
            f"<tr><td>{e(t.get('label'))}</td><td class=\"nw\">{e(MODE_LABEL.get(t.get('mode'), t.get('mode')))}</td>"
            f'<td class="nw">{e(_issued_ko(t.get("created")))}</td>'
            f"<td class=\"act\">{post_button('/tokens/revoke', '폐기', csrf, 'danger', {'label': t.get('label') or ''})}</td></tr>"
            for t in tokens)
        lst = ('<table><thead><tr><th>이름</th><th class="nw">용도</th><th class="nw">발급</th><th class="act"></th></tr></thead>'
               f"<tbody>{rows}</tbody></table>")
    else:
        lst = '<p class="muted">발급한 토큰이 없습니다.</p>'
    left += card("발급한 토큰", lst)

    ip_list = "".join(f"<li><code>{e(ip)}</code></li>" for ip in ips) or "<li>찾지 못했습니다.</li>"
    fp = e(fingerprint) if fingerprint else "(인증서가 없어 기기 수신이 꺼져 있습니다)"
    right = card("이 PC 정보",
                f'<dl class="facts"><div><dt>수신 포트</dt><dd>{int(port)}</dd></div></dl>'
                f'<p>인증서 지문(SHA-256)</p><p><code class="path fp">{fp}</code></p>'
                f'<p>이 PC의 IPv4 주소</p><ul>{ip_list}</ul>')
    right += card("방화벽 허용 안내",
                "<ol>"
                "<li>처음 실행할 때 Windows 방화벽 창이 뜨면 <strong>개인 네트워크</strong>에 체크하고 허용을 누르세요.</li>"
                f"<li>창을 놓쳤다면: Windows 보안 → 방화벽 및 네트워크 보호 → 방화벽에서 앱 허용에서 eardrop을 개인 네트워크로 허용하거나, "
                f"고급 설정에서 TCP {int(port)} 포트 인바운드 규칙을 만드세요.</li>"
                "<li>녹음기와 이 PC가 같은 공유기(Wi-Fi)에 연결되어 있어야 합니다.</li>"
                "</ol>")
    out += f'<div class="grid devices"><div class="col">{left}</div><div class="col">{right}</div></div>'
    out += device_panel + '<p><a href="/device">기기 펌웨어 내려받기·갱신</a></p>'
    return layout("기기 연결", out, csrf, "/devices")


def _issued_ko(iso) -> str:
    """토큰 발급 시각(UTC ISO)을 이 PC 현지 시각의 '2026년 12월 4일(금) 14:02' 로. 해석할 수 없으면 그대로."""
    try:
        t = datetime.fromisoformat(str(iso))
    except (TypeError, ValueError):
        return str(iso or "")
    if t.tzinfo is not None:
        t = t.astimezone()
    return fmt_date_ko(t.isoformat())


def error_page(title: str, msg: str, csrf: str) -> str:
    return layout(title, notice(msg) + '<p><a class="btn" href="/">처음 화면으로</a></p>', csrf)
