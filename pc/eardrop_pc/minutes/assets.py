"""회의록 html에 인라인으로 넣는 CSS·JS. 외부 요청(글꼴·CDN) 없음.

JS 앞부분은 DOM 없이 node에서 require 할 수 있는 순수 로직이고(시험용),
DOM 코드는 document 가 있을 때만 실행된다. 편집 의미는 edits.py 와 같다.
"""

CSS = r"""
:root{--bg:#fafafa;--card:#fff;--fg:#18181b;--muted:#71717a;--border:#e4e4e7;
--accent:#2563eb;--radius:12px;--shadow:0 1px 2px rgba(0,0,0,.05);--hover:#f4f4f5}
*{box-sizing:border-box}
html{-webkit-text-size-adjust:100%}
body{margin:0;background:var(--bg);color:var(--fg);line-height:1.6;font-size:15px;
font-family:"Pretendard","Noto Sans KR","Apple SD Gothic Neo","Malgun Gothic",system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
.wrap{max-width:1100px;margin:0 auto;padding:24px 24px 64px;display:flex;flex-direction:column;gap:16px}
.card{background:var(--card);border:1px solid var(--border);border-radius:var(--radius);box-shadow:var(--shadow);padding:20px}
h1{font-size:1.5rem;line-height:1.3;margin:0 0 12px;letter-spacing:-.01em;overflow-wrap:anywhere}
h2{font-size:1rem;margin:0 0 10px}
.facts{display:flex;flex-wrap:wrap;gap:4px 20px;margin:0 0 12px;font-size:.875rem}
.facts div{display:flex;gap:6px}
.facts dt{color:var(--muted)}
.facts dd{margin:0}
.people{display:flex;flex-wrap:wrap;align-items:center;gap:6px;margin-top:8px;font-size:.875rem}
.lbl{color:var(--muted);margin-right:4px}
.none{color:var(--muted)}
.chip{display:inline-flex;align-items:center;gap:6px;border:1px solid var(--border);border-radius:999px;padding:2px 10px;background:#fff;color:var(--fg);text-decoration:none}
.chip.star{color:#b45309}
a.chip:hover{background:var(--hover)}
.dot{width:8px;height:8px;border-radius:50%;background:var(--c);flex:none;display:inline-block}
audio{width:100%;margin-top:14px;height:40px}
.info{margin-top:14px;border:1px solid var(--border);border-radius:10px;padding:10px 12px;background:#fcfcfd}
.info-head{display:flex;align-items:center;justify-content:space-between;gap:8px}
.info h2{font-size:.875rem;margin:0}
#info-toggle{height:28px;font-size:.75rem}
.info-view{margin:8px 0 0;display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:4px 24px;font-size:.875rem}
.info-view div{display:grid;grid-template-columns:auto minmax(0,1fr);gap:12px;min-width:0}
.info-view div[data-k=memo]{grid-column:1/-1}
.info-view div[hidden]{display:none}
.info-view dt{color:var(--muted)}
.info-view dd{margin:0;white-space:pre-wrap;overflow-wrap:anywhere}
#info-empty{margin:6px 0 0;font-size:.8125rem}
.info-edit{display:none;margin-top:8px;grid-template-columns:1fr 1fr;gap:8px}
.info.editing .info-edit{display:grid}
.info.editing .info-view,.info.editing #info-empty{display:none}
.info-edit label{display:flex;flex-direction:column;gap:2px;font-size:.75rem;color:var(--muted)}
.info-edit .wide{grid-column:1/-1}
.info-edit input,.info-edit textarea{border:1px solid var(--border);border-radius:8px;padding:6px 8px;font-size:.875rem;color:var(--fg);background:#fff;width:100%;resize:vertical}
.info-edit .hint{margin:0;font-size:.75rem;color:var(--muted)}
.grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px}
.grid .sum{grid-column:1/-1}
.sum p{margin:0 0 8px;white-space:pre-wrap}
.list{margin:0;padding-left:20px}
.list li{margin:4px 0;overflow-wrap:anywhere}
.todo{list-style:none;padding-left:0}
.todo li{display:flex;gap:8px;align-items:flex-start}
.box{width:14px;height:14px;border:1.5px solid #a1a1aa;border-radius:4px;flex:none;margin-top:5px}
.tx{padding-top:16px}
.toolbar{position:sticky;top:0;z-index:5;display:flex;flex-wrap:wrap;align-items:center;gap:6px;
margin:0 -20px 12px;padding:10px 20px;background:rgba(255,255,255,.96);border-bottom:1px solid var(--border)}
.sep{width:1px;height:20px;background:var(--border);margin:0 2px}
button,select,input{font:inherit;color:inherit}
button,select{height:32px;padding:0 10px;border:1px solid var(--border);border-radius:8px;background:#fff;font-size:.8125rem;cursor:pointer}
button:hover,select:hover{background:var(--hover)}
button.primary{background:#18181b;border-color:#18181b;color:#fff}
button.primary:hover{background:#3f3f46}
#q{height:32px;padding:0 10px;border:1px solid var(--border);border-radius:8px;font-size:.875rem;width:160px;background:#fff}
#sel-count{font-size:.8125rem;color:var(--muted);min-width:3.5em}
:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
.legend{list-style:none;margin:0 0 14px;padding:0;display:flex;flex-wrap:wrap;gap:6px}
.leg{display:flex;align-items:center;gap:6px;border:1px solid var(--border);border-radius:10px;padding:4px 4px 4px 10px;font-size:.8125rem}
.rename{width:8.5rem;border:1px solid transparent;border-radius:6px;padding:2px 6px;background:transparent}
.rename:hover{border-color:var(--border)}
.rename:focus{border-color:var(--accent);background:#fff}
.pick{height:26px;padding:0 8px;font-size:.75rem;color:var(--muted)}
.transcript{display:flex;flex-direction:column;gap:12px}
.grp{display:flex;flex-direction:column;align-items:flex-start;gap:4px;min-width:0}
.grp.right{align-items:flex-end}
.grp[hidden]{display:none}
.ghead{display:flex;align-items:center;gap:8px;font-size:.8125rem;max-width:100%}
.grp.right .ghead{flex-direction:row-reverse}
.gwho{font-weight:600;overflow-wrap:anywhere}
.stack{display:flex;flex-direction:column;align-items:flex-start;gap:4px;width:100%;padding-left:40px}
.grp.right .stack{align-items:flex-end;padding-left:0;padding-right:40px}
.stack .marker{align-self:stretch}
.bubble{display:flex;align-items:flex-start;gap:8px;max-width:70%;min-width:0}
.grp.right .bubble{flex-direction:row-reverse}
.bubble[hidden]{display:none}
.sel{margin:10px 0 0;width:16px;height:16px;accent-color:#18181b;flex:none;cursor:pointer}
.av{width:32px;height:32px;border-radius:50%;background:var(--c);color:var(--on);display:flex;align-items:center;justify-content:center;font-weight:600;font-size:.875rem;flex:none}
.body{min-width:0;background:#fff;background:color-mix(in srgb,var(--c) 8%,#fff);
border:1px solid color-mix(in srgb,var(--c) 22%,#fff);border-radius:12px;padding:6px 12px}
.grp.left .stack>.bubble:first-child .body{border-top-left-radius:4px}
.grp.right .stack>.bubble:first-child .body{border-top-right-radius:4px}
.bubble.selected .body{outline:2px solid var(--accent);outline-offset:1px}
.meta{display:flex;align-items:baseline;gap:8px;font-size:.8125rem}
.grp.right .meta{justify-content:flex-end}
.who{font-weight:600}
.bubble .who{position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap}
.time,.mtime{font-size:.75rem;color:var(--muted);font-variant-numeric:tabular-nums}
button.time,button.mtime{height:auto;padding:0 4px;border:0;background:transparent;border-radius:4px;color:var(--muted)}
button.time:hover,button.mtime:hover{background:var(--hover);color:var(--fg);text-decoration:underline}
.text{margin:2px 0 0;white-space:pre-wrap;word-break:keep-all;overflow-wrap:anywhere}
.marker{display:flex;align-items:center;gap:8px;margin:2px 0}
.marker::before,.marker::after{content:"";flex:1;border-top:1px dashed #f59e0b}
.marker .mtime,.marker button.mtime{color:#b45309;font-weight:600}
.sp-1{--c:#0072B2;--on:#fff}.sp-2{--c:#E69F00;--on:#18181b}.sp-3{--c:#009E73;--on:#18181b}
.sp-4{--c:#CC79A7;--on:#18181b}.sp-5{--c:#56B4E9;--on:#18181b}.sp-6{--c:#D55E00;--on:#18181b}
.sp-7{--c:#7A6F00;--on:#fff}.sp-8{--c:#52525B;--on:#fff}.sp-none{--c:#a1a1aa;--on:#18181b}
.transcript.table{gap:0}
.transcript.table .grp,.transcript.table .stack{display:contents}
.transcript.table .grp[hidden]{display:none}
.transcript.table .ghead{display:none}
.transcript.table .bubble{max-width:none}
.transcript.table .bubble .who{position:static;width:auto;height:auto;overflow:visible;clip:auto;white-space:normal}
.transcript.table .bubble{display:grid;grid-template-columns:24px 64px 9rem 1fr;gap:8px;align-items:baseline;padding:8px 0;border-bottom:1px solid var(--border)}
.transcript.table .bubble[hidden]{display:none}
.transcript.table .av{display:none}
.transcript.table .body,.transcript.table .meta{display:contents}
.transcript.table .sel{order:1;margin:4px 0 0;align-self:start}
.transcript.table .time{order:2}
.transcript.table .who{order:3;overflow-wrap:anywhere}
.transcript.table .text{order:4;margin:0}
.transcript.table .bubble.selected{background:#eff6ff}
.transcript.table .marker{padding:6px 0}
#toast{position:fixed;left:50%;bottom:24px;transform:translateX(-50%);background:#18181b;color:#fff;padding:10px 16px;border-radius:10px;font-size:.875rem;box-shadow:0 4px 12px rgba(0,0,0,.15);z-index:20;max-width:calc(100% - 32px)}
#toast.err{background:#b91c1c}
@media (max-width:640px){
.wrap{padding:12px 10px 48px;gap:12px}.card{padding:14px}
.toolbar{margin:0 -14px 12px;padding:8px 14px}
.grid{grid-template-columns:1fr}
.info-view{grid-template-columns:1fr}
#q{width:100%}.sep{display:none}
.info-edit{grid-template-columns:1fr}
.stack{padding-left:0}.grp.right .stack{padding-right:0}
.grp .bubble{max-width:92%}
.transcript.table .bubble{grid-template-columns:24px 56px 1fr}
.transcript.table .text{grid-column:2/-1}
}
@media print{
body{background:#fff;font-size:12px}.wrap{max-width:none;padding:0}
.card{box-shadow:none;break-inside:avoid-page}.tx{break-inside:auto}
.toolbar,.legend,.sel,audio,#toast,#info-toggle,.info-edit{display:none!important}
.info.editing .info-view{display:grid!important}
.grp[hidden]{display:flex!important}
.transcript.table .grp[hidden]{display:contents!important}
.bubble[hidden]{display:flex!important}
.transcript.table .bubble[hidden]{display:grid!important}
.bubble{break-inside:avoid}
.bubble.selected .body{outline:0}
}
"""

JS = r"""
"use strict";
(function () {
  // ---- 순수 로직 (edits.py 와 같은 의미) ----
  var MAX_NAME = 40;

  // edits.trim 과 같은 문자 집합(Python str.strip() 의 공백 ∪ JS trim() 의 공백, 즉 U+0085·U+FEFF 포함)
  var TRIM_RE = /^[\t\n\v\f\r\x1c-\x1f \x85\xa0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000\ufeff]+|[\t\n\v\f\r\x1c-\x1f \x85\xa0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000\ufeff]+$/g;
  function trim(v) { return String(v).replace(TRIM_RE, ""); }

  function copyState(s) {
    return {
      names: Object.assign({}, s.names || {}),
      moves: Object.assign({}, s.moves || {}),
      speakers: (s.speakers || []).slice(),
      base: Object.assign({}, s.base || {}),
      info: Object.assign({}, s.info || {})
    };
  }

  // edits.clean_info: 아는 키의 문자열만, 제어 문자 제거, 길이 제한(글자 단위), 빈 값은 뺀다
  var INFO_CAPS = { title: 200, location: 200, attendees: 1000, memo: 5000 };

  function cleanInfo(raw) {
    var out = {};
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) return out;
    Object.keys(INFO_CAPS).forEach(function (k) {
      var v = raw[k];
      if (typeof v !== "string") return;
      v = v.replace(/\r\n/g, "\n").replace(/\r/g, "\n").replace(/\t/g, " ");
      if (k === "title" || k === "location") v = v.replace(/\n/g, " ");
      v = trim(v.replace(/[\x00-\x08\x0b-\x1f\x7f]/g, ""));
      v = trim(Array.from(v).slice(0, INFO_CAPS[k]).join(""));
      if (v) out[k] = v;
    });
    return out;
  }

  function applyInfo(state, info) {
    var s = copyState(state);
    s.info = cleanInfo(info);
    return s;
  }

  // edits.parse_attendees: 쉼표·줄바꿈 구분
  function parseAttendees(text) {
    return String(text || "").split(/[,\n]/).map(function (x) { return trim(x); })
      .filter(function (x) { return x; });
  }

  // render_html.group_utterances 와 같은 알고리즘: 같은 화자의 연이은 발언을 한 묶음으로,
  // 화자가 처음 나온 순서대로 왼쪽·오른쪽 번갈아, 화자 미상(null)은 늘 왼쪽(순서 셈에서 뺌).
  // items: [{i, sp}] → [{sp, side, items: [i...]}]
  function groupUtterances(items) {
    var order = {}, n = 0, groups = [];
    (items || []).forEach(function (it) {
      var sp = it.sp === undefined || it.sp === "" ? null : it.sp;
      var last = groups[groups.length - 1];
      if (last && last.sp === sp) { last.items.push(it.i); return; }
      var side = "left";
      if (sp !== null) {
        if (!Object.prototype.hasOwnProperty.call(order, String(sp))) order[String(sp)] = n++;
        side = order[String(sp)] % 2 === 0 ? "left" : "right";
      }
      groups.push({ sp: sp, side: side, items: [it.i] });
    });
    return groups;
  }

  // edits.rename_all: 앞뒤 공백 제거, 40자 제한, 빈 이름이면 사용자 지정 이름 삭제
  function applyRename(state, speaker, name) {
    var s = copyState(state);
    var n = trim(name == null ? "" : name);
    n = trim(Array.from(n).slice(0, MAX_NAME).join(""));
    if (n) s.names[String(speaker)] = n;
    else delete s.names[String(speaker)];
    return s;
  }

  function newSpeakerId(state) {
    var max = 0;
    (state.speakers || []).forEach(function (x) { max = Math.max(max, Number(x) || 0); });
    Object.keys(state.names || {}).forEach(function (k) { max = Math.max(max, Number(k) || 0); });
    Object.keys(state.moves || {}).forEach(function (k) { max = Math.max(max, Number(state.moves[k]) || 0); });
    return max + 1;
  }

  // edits.move_many: 음수 index 는 무시. speaker 가 "new" 면 새 화자 번호를 만든다.
  function applyMove(state, indices, speaker) {
    var s = copyState(state);
    var sp = speaker === "new" ? newSpeakerId(s) : Number(speaker);
    (indices || []).forEach(function (i) {
      i = Number(i);
      if (Number.isInteger(i) && i >= 0) s.moves[String(i)] = sp;
    });
    if (s.speakers.indexOf(sp) < 0) {
      s.speakers.push(sp);
      s.speakers.sort(function (a, b) { return a - b; });
    }
    return s;
  }

  function colorIndex(speaker) {
    if (speaker === null || speaker === undefined || speaker === "") return -1;
    var n = Number(speaker);
    return (((n - 1) % 8) + 8) % 8;
  }

  function spClass(speaker) {
    var c = colorIndex(speaker);
    return c < 0 ? "sp-none" : "sp-" + (c + 1);
  }

  function labelOf(state, speaker) {
    if (speaker === null || speaker === undefined || speaker === "") return "화자 미상";
    var custom = String((state.names || {})[String(speaker)] || "").trim();
    if (custom) return custom;
    return (state.base || {})[String(speaker)] || "화자 " + speaker;
  }

  // 선택 규칙: 검색으로 숨겨진 발언은 선택·옮기기·복사 대상이 절대 아니다.
  // items: [{hidden, checked, sp}] (발언 화면 순서). 결과는 items 의 위치 목록.
  function checkedVisible(items) {
    var out = [];
    items.forEach(function (it, k) { if (!it.hidden && it.checked) out.push(k); });
    return out;
  }

  // 화면에 보이는 발언 중 (sp 가 주어지면 그 화자의) 위치 목록 — "모두 선택"/"전체 선택" 용
  function selectableIndices(items, sp) {
    var out = [];
    items.forEach(function (it, k) {
      if (!it.hidden && (sp === undefined || it.sp === sp)) out.push(k);
    });
    return out;
  }

  // 공유용 "수정본 html" 에 남으면 안 되는 로컬 화면 전용 요소 (CSRF 토큰, 저장 주소, 저장 버튼, [저장] 안내)
  var LOCAL_ONLY = ['meta[name="eardrop-csrf"]', 'meta[name="eardrop-save-url"]', "#save", ".local-only"];

  function stripLocalOnly(root) {
    LOCAL_ONLY.forEach(function (sel) {
      Array.prototype.slice.call(root.querySelectorAll(sel)).forEach(function (el) {
        if (el.parentNode) el.parentNode.removeChild(el);
      });
    });
    return root;
  }

  function pad2(n) { return (n < 10 ? "0" : "") + n; }

  // render_md.fmt_time 의 순수 로직 대응 함수(형식은 시험 명세: 65초 → "1:05")
  function fmtTime(sec) {
    var s = Math.max(0, Math.floor(Number(sec) || 0));
    var h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = s % 60;
    return h ? h + ":" + pad2(m) + ":" + pad2(r) : m + ":" + pad2(r);
  }

  // 서버(POST /rec/<id>/edits)와 디스크 파일 형식: 문자열 키
  function serializeState(state) {
    var names = {}, moves = {};
    Object.keys(state.names || {}).forEach(function (k) { names[String(k)] = state.names[k]; });
    Object.keys(state.moves || {}).forEach(function (k) { moves[String(k)] = state.moves[k]; });
    var out = { names: names, moves: moves };
    if (state.info) out.info = cleanInfo(state.info);
    return JSON.stringify(out);
  }

  // script 요소 안에 넣어도 태그·주석이 깨지지 않는 JSON
  function safeJson(obj) {
    return JSON.stringify(obj).replace(/[<>&\u2028\u2029]/g, function (c) {
      return "\\u" + ("000" + c.charCodeAt(0).toString(16)).slice(-4);
    });
  }

  // render_md._clean 과 같은 이스케이프
  function mdEscape(s) {
    return String(s).replace(/[\r\n\t]/g, " ")
      .replace(/[\x00-\x08\x0b-\x1f\x7f]/g, "")
      .replace(/[\\`*_{}\[\]<>|#]/g, "\\$&");
  }

  function mdLine(name, time, text) {
    return "**" + mdEscape(name) + "** [" + time + "] " + mdEscape(text);
  }

  var api = {
    copyState: copyState, applyRename: applyRename, applyMove: applyMove,
    newSpeakerId: newSpeakerId, colorIndex: colorIndex, spClass: spClass,
    labelOf: labelOf, fmtTime: fmtTime, serializeState: serializeState,
    safeJson: safeJson, mdEscape: mdEscape, mdLine: mdLine,
    checkedVisible: checkedVisible, selectableIndices: selectableIndices,
    LOCAL_ONLY: LOCAL_ONLY, stripLocalOnly: stripLocalOnly,
    INFO_CAPS: INFO_CAPS, cleanInfo: cleanInfo, applyInfo: applyInfo,
    parseAttendees: parseAttendees, groupUtterances: groupUtterances
  };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  if (typeof document === "undefined") return;

  // ---- DOM (서버가 그린 화면을 고치기만 한다; 데이터는 textContent 로만 넣는다) ----
  function init() {
    var stEl = document.getElementById("eardrop-state");
    var tx = document.getElementById("transcript");
    if (!stEl || !tx) return;
    var initial = JSON.parse(stEl.textContent);
    var state = copyState(initial);
    var $ = function (id) { return document.getElementById(id); };
    var bubbles = Array.prototype.slice.call(tx.querySelectorAll(".bubble"));
    // 발언 줄과 ★ 의 화면 순서(처음 그린 그대로). 다시 묶을 때 이 순서를 지킨다.
    var seq = Array.prototype.slice.call(tx.querySelectorAll(".bubble, .marker"));
    var initSp = bubbles.map(function (b) { return b.getAttribute("data-sp"); });
    var legend = $("legend"), moveTo = $("move-to"), player = $("player");
    var toastEl = $("toast"), toastTimer = null, last = null;

    function spOf(v) { return v === null || v === "" ? null : Number(v); }

    function toast(msg, err) {
      toastEl.textContent = msg;
      toastEl.classList.toggle("err", !!err);
      toastEl.hidden = false;
      clearTimeout(toastTimer);
      toastTimer = setTimeout(function () { toastEl.hidden = true; }, 2600);
    }

    function setSpClass(el, sp) {
      Array.prototype.slice.call(el.classList).forEach(function (c) {
        if (c.indexOf("sp-") === 0) el.classList.remove(c);
      });
      el.classList.add(spClass(sp));
    }

    function refreshLabels() {
      document.querySelectorAll(".who, .gwho").forEach(function (w) {
        w.textContent = labelOf(state, spOf(w.getAttribute("data-sp")));
      });
      tx.querySelectorAll(".grp").forEach(function (g) {
        var av = g.querySelector(".av");
        if (av) av.textContent = Array.from(labelOf(state, spOf(g.getAttribute("data-sp"))))[0] || "";
      });
      legend.querySelectorAll(".rename").forEach(function (inp) {
        var v = labelOf(state, spOf(inp.getAttribute("data-sp")));
        inp.setAttribute("value", v);
        if (document.activeElement !== inp) inp.value = v;
      });
      Array.prototype.slice.call(moveTo.options).forEach(function (o) {
        if (o.value !== "new") o.textContent = labelOf(state, spOf(o.value));
      });
    }

    function setBubbleSpeaker(b, sp) {
      b.setAttribute("data-sp", sp === null ? "" : String(sp));
      setSpClass(b, sp);
      var w = b.querySelector(".who");
      if (w) w.setAttribute("data-sp", sp === null ? "" : String(sp));
    }

    function groupEl(g) {
      var spv = g.sp === null ? "" : String(g.sp);
      var el = document.createElement("div");
      el.className = "grp " + g.side + " " + spClass(g.sp);
      el.setAttribute("data-sp", spv);
      var head = document.createElement("div");
      head.className = "ghead";
      var av = document.createElement("span");
      av.className = "av";
      av.setAttribute("aria-hidden", "true");
      var who = document.createElement("span");
      who.className = "gwho";
      who.setAttribute("data-sp", spv);
      head.appendChild(av); head.appendChild(who);
      var stack = document.createElement("div");
      stack.className = "stack";
      el.appendChild(head); el.appendChild(stack);
      return el;
    }

    // 편집(이름 바꾸기·옮기기·되돌리기) 뒤 묶음과 좌우를 지금 데이터로 다시 계산한다(서버와 같은 알고리즘)
    function regroup() {
      if (!bubbles.length) return;
      var groups = groupUtterances(bubbles.map(function (b) {
        return { i: Number(b.getAttribute("data-i")), sp: spOf(b.getAttribute("data-sp")) };
      }));
      var gOf = {};
      groups.forEach(function (g, k) { g.items.forEach(function (i) { gOf[i] = k; }); });
      while (tx.firstChild) tx.removeChild(tx.firstChild);
      var cur = -1, stack = null, pending = [];
      seq.forEach(function (n) {
        if (n.classList.contains("marker")) { pending.push(n); return; }
        var k = gOf[Number(n.getAttribute("data-i"))];
        if (k !== cur) {
          pending.forEach(function (x) { tx.appendChild(x); });
          var el = groupEl(groups[k]);
          tx.appendChild(el);
          stack = el.querySelector(".stack");
          cur = k;
        } else {
          pending.forEach(function (x) { stack.appendChild(x); });
        }
        pending = [];
        stack.appendChild(n);
      });
      pending.forEach(function (x) { tx.appendChild(x); });
      refreshLabels();
      syncGroupHidden();
    }

    // 묶음 안 발언이 모두 검색으로 숨겨지면 묶음(머리 포함)도 숨긴다
    function syncGroupHidden() {
      tx.querySelectorAll(".grp").forEach(function (g) {
        g.hidden = !Array.prototype.some.call(g.querySelectorAll(".bubble"), function (b) { return !b.hidden; });
      });
    }

    function legendRow(sp) {
      var li = document.createElement("li");
      li.className = "leg " + spClass(sp);
      li.setAttribute("data-sp", String(sp));
      li.setAttribute("data-dyn", "1");
      var dot = document.createElement("i");
      dot.className = "dot";
      dot.setAttribute("aria-hidden", "true");
      var inp = document.createElement("input");
      inp.className = "rename";
      inp.setAttribute("data-sp", String(sp));
      inp.setAttribute("maxlength", "40");
      inp.setAttribute("aria-label", "화자 " + sp + " 이름");
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "pick";
      btn.setAttribute("data-sp", String(sp));
      btn.setAttribute("aria-label", "이 화자 발언 전체 선택");
      btn.textContent = "전체 선택";
      li.appendChild(dot); li.appendChild(inp); li.appendChild(btn);
      return li;
    }

    function ensureSpeakerUI(sp) {
      if (!legend.querySelector('.leg[data-sp="' + sp + '"]')) legend.appendChild(legendRow(sp));
      var has = Array.prototype.some.call(moveTo.options, function (o) { return o.value === String(sp); });
      if (!has) {
        var o = document.createElement("option");
        o.value = String(sp);
        o.setAttribute("data-dyn", "1");
        moveTo.insertBefore(o, moveTo.querySelector('option[value="new"]'));
      }
    }

    function items() {
      return bubbles.map(function (b) {
        return { hidden: b.hidden, checked: b.querySelector(".sel").checked, sp: b.getAttribute("data-sp") };
      });
    }

    // 보이는 발언 중 선택된 것만 (숨겨진 발언은 옮기기 대상이 아님; 카운터도 같은 규칙)
    function selected() {
      return checkedVisible(items()).map(function (k) { return bubbles[k]; });
    }

    function setChecked(b, on) {
      b.querySelector(".sel").checked = on;
      b.classList.toggle("selected", on);
    }

    function updateCount() {
      $("sel-count").textContent = selected().length + "개 선택";
    }

    // 선택 (shift-클릭 범위 선택)
    tx.addEventListener("click", function (ev) {
      var t = ev.target;
      if (!t.classList || !t.classList.contains("sel")) return;
      var b = t.closest(".bubble"), k = bubbles.indexOf(b);
      if (ev.shiftKey && last !== null && last !== k) {
        var a = Math.min(last, k), z = Math.max(last, k);
        for (var j = a; j <= z; j++) if (!bubbles[j].hidden) setChecked(bubbles[j], t.checked);
      }
      setChecked(b, t.checked);
      last = k;
      updateCount();
    });

    $("select-all").addEventListener("click", function () {
      selectableIndices(items()).forEach(function (k) { setChecked(bubbles[k], true); });
      updateCount();
    });
    $("clear-sel").addEventListener("click", function () {
      bubbles.forEach(function (b) { setChecked(b, false); });
      last = null;
      updateCount();
    });

    // 범례: 이름 일괄 변경, 이 화자 발언 전체 선택
    legend.addEventListener("change", function (ev) {
      var t = ev.target;
      if (!t.classList.contains("rename")) return;
      state = applyRename(state, spOf(t.getAttribute("data-sp")), t.value);
      t.value = labelOf(state, spOf(t.getAttribute("data-sp")));
      regroup();
    });
    legend.addEventListener("click", function (ev) {
      var t = ev.target.closest(".pick");
      if (!t) return;
      var sp = t.getAttribute("data-sp");
      selectableIndices(items(), sp).forEach(function (k) { setChecked(bubbles[k], true); });
      updateCount();
    });

    // 화자 옮기기
    $("move-btn").addEventListener("click", function () {
      var sel = selected();
      if (!sel.length) { toast("옮길 발언을 먼저 선택하세요.", true); return; }
      var v = moveTo.value;
      var sp = v === "new" ? newSpeakerId(state) : Number(v);
      state = applyMove(state, sel.map(function (b) { return Number(b.getAttribute("data-i")); }), sp);
      ensureSpeakerUI(sp);
      sel.forEach(function (b) { setBubbleSpeaker(b, sp); setChecked(b, false); });
      regroup();
      moveTo.value = String(sp);
      updateCount();
      toast(sel.length + "개 발언을 " + labelOf(state, sp) + "(으)로 옮겼습니다.");
    });

    // 검색
    $("q").addEventListener("input", function () {
      var q = this.value.trim().toLowerCase();
      bubbles.forEach(function (b) {
        var s = (b.querySelector(".text").textContent + " " + b.querySelector(".who").textContent).toLowerCase();
        b.hidden = !!q && s.indexOf(q) < 0;
      });
      syncGroupHidden();
      updateCount();
    });

    // 보기 전환
    $("view-toggle").addEventListener("click", function () {
      var on = tx.classList.toggle("table");
      this.setAttribute("aria-pressed", on ? "true" : "false");
      this.textContent = on ? "말풍선으로 보기" : "표로 보기";
    });

    // 시각 클릭 → 오디오 이동
    document.addEventListener("click", function (ev) {
      var t = ev.target.closest && ev.target.closest("button.time, button.mtime");
      if (!t || !player) return;
      player.currentTime = Number(t.getAttribute("data-t")) || 0;
      var p = player.play();
      if (p && p.catch) p.catch(function () {});
    });

    // 회의 정보: 입력하면 바로 화면(제목·읽기 보기)과 편집 상태에 반영, 저장은 [저장]/[수정본 html 저장]
    var infoCard = $("info"), titleEl = $("title-text"), infoToggle = $("info-toggle");
    var INFO_IDS = { title: "info-title", location: "info-location", attendees: "info-attendees", memo: "info-memo" };

    function renderInfo() {
      var info = state.info || {};
      var title = info.title || titleEl.getAttribute("data-base") || "";
      titleEl.textContent = title;
      document.title = title;
      var any = false;
      infoCard.querySelectorAll("#info-view [data-k]").forEach(function (row) {
        var k = row.getAttribute("data-k"), v = info[k] || "";
        if (k === "attendees") v = parseAttendees(v).join(", ");
        row.querySelector("dd").textContent = v;
        row.hidden = !v;
        if (v) any = true;
      });
      $("info-empty").hidden = any;
    }

    function setInfoInputs(info) {
      Object.keys(INFO_IDS).forEach(function (k) { $(INFO_IDS[k]).value = (info || {})[k] || ""; });
    }

    function setEditing(card, on) {
      card.classList.toggle("editing", on);
      var t = card.querySelector("#info-toggle");
      t.setAttribute("aria-expanded", on ? "true" : "false");
      t.textContent = on ? "입력 닫기" : "회의 정보 수정";
    }

    infoCard.addEventListener("input", function () {
      var raw = {};
      Object.keys(INFO_IDS).forEach(function (k) { raw[k] = $(INFO_IDS[k]).value; });
      state = applyInfo(state, raw);
      renderInfo();
    });
    infoToggle.addEventListener("click", function () {
      setEditing(infoCard, !infoCard.classList.contains("editing"));
    });

    // 마크다운 복사
    function fallbackCopy(text) {
      var ta = document.createElement("textarea");
      ta.value = text;
      ta.setAttribute("readonly", "");
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      var ok = false;
      try { ok = document.execCommand("copy"); } catch (e) { ok = false; }
      document.body.removeChild(ta);
      toast(ok ? "마크다운을 복사했습니다." : "복사하지 못했습니다.", !ok);
    }
    $("copy-md").addEventListener("click", function () {
      // 검색으로 숨겨진 발언은 복사하지 않는다
      var text = bubbles.filter(function (b) { return !b.hidden; }).map(function (b) {
        return mdLine(b.querySelector(".who").textContent, b.querySelector(".time").textContent,
          b.querySelector(".text").textContent);
      }).join("\n\n") + "\n";
      if (navigator.clipboard && window.isSecureContext) {
        navigator.clipboard.writeText(text).then(function () {
          toast("마크다운을 복사했습니다.");
        }, function () { fallbackCopy(text); });
      } else {
        fallbackCopy(text);
      }
    });

    // 수정본 html 저장 (현재 화면 + 현재 편집 상태)
    $("save-edited").addEventListener("click", function () {
      stEl.textContent = safeJson(state);
      var clone = stripLocalOnly(document.documentElement.cloneNode(true));
      clone.querySelectorAll(".bubble").forEach(function (b) {
        b.hidden = false;
        b.classList.remove("selected");
      });
      clone.querySelectorAll(".grp").forEach(function (g) { g.hidden = false; });
      // 입력 칸의 현재 값은 복제되지 않으므로 상태 값을 속성·내용으로 옮기고, 사본은 읽기 상태로 연다
      var ci = clone.querySelector("#info");
      Object.keys(INFO_IDS).forEach(function (k) {
        var el = clone.querySelector("#" + INFO_IDS[k]), v = (state.info || {})[k] || "";
        if (el.tagName === "TEXTAREA") el.textContent = v; else el.setAttribute("value", v);
      });
      setEditing(ci, false);
      var ct = clone.querySelector("#toast");
      if (ct) { ct.hidden = true; ct.textContent = ""; }
      var html = "<!doctype html>\n" + clone.outerHTML;
      var url = URL.createObjectURL(new Blob([html], { type: "text/html;charset=utf-8" }));
      var a = document.createElement("a");
      a.href = url;
      a.download = "minutes-edited.html";
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      setTimeout(function () { URL.revokeObjectURL(url); }, 1000);
      toast("수정본을 내려받았습니다.");
    });

    // 되돌리기
    $("revert").addEventListener("click", function () {
      state = copyState(initial);
      bubbles.forEach(function (b, k) { setBubbleSpeaker(b, spOf(initSp[k])); setChecked(b, false); });
      document.querySelectorAll("[data-dyn]").forEach(function (el) { el.parentNode.removeChild(el); });
      stEl.textContent = safeJson(state);
      setInfoInputs(state.info);
      renderInfo();
      regroup();
      updateCount();
      toast("처음 상태로 되돌렸습니다.");
    });

    // 서버 저장 (로컬 화면에서 열린 경우만)
    var saveBtn = $("save");
    var urlMeta = document.querySelector('meta[name="eardrop-save-url"]');
    if (saveBtn && urlMeta) {
      saveBtn.addEventListener("click", function () {
        var headers = { "Content-Type": "application/json" };
        var csrf = document.querySelector('meta[name="eardrop-csrf"]');
        if (csrf) headers["X-Eardrop-CSRF"] = csrf.getAttribute("content");
        saveBtn.disabled = true;
        fetch(urlMeta.getAttribute("content"), {
          method: "POST", credentials: "same-origin", headers: headers, body: serializeState(state)
        }).then(function (r) {
          if (r.ok) toast("저장했습니다.");
          else toast("저장하지 못했습니다 (상태 " + r.status + ").", true);
        }, function () {
          toast("저장하지 못했습니다 (연결 오류).", true);
        }).then(function () { saveBtn.disabled = false; });
      });
    }
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
})();
"""
