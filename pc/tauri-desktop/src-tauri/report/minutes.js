"use strict";
(function () {
  // ---- 순수 로직 (edits.py 와 같은 의미) ----
  var MAX_NAME = 40;

  // edits.trim 과 같은 문자 집합(Python str.strip() 의 공백 ∪ JS trim() 의 공백, 즉 U+0085·U+FEFF 포함)
  var TRIM_RE = /^[\t\n\v\f\r\x1c-\x1f \x85\xa0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000\ufeff]+|[\t\n\v\f\r\x1c-\x1f \x85\xa0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000\ufeff]+$/g;
  function trim(v) { return String(v).replace(TRIM_RE, ""); }

  function has(o, k) { return Object.prototype.hasOwnProperty.call(o, k); }

  function copyState(s) {
    var roles = {};
    Object.keys(s.roles || {}).forEach(function (k) { roles[k] = Object.assign({}, s.roles[k]); });
    return {
      names: Object.assign({}, s.names || {}),
      moves: Object.assign({}, s.moves || {}),
      speakers: (s.speakers || []).slice(),
      base: Object.assign({}, s.base || {}),
      info: Object.assign({}, s.info || {}),
      texts: Object.assign({}, s.texts || {}),
      mode: s.mode || "meeting", personal_style: s.personal_style || "memo",
      groups: (s.groups || []).map(function (g) { return Object.assign({}, g); }),
      roles: roles
    };
  }

  // ---- 소속·간사·팔레트 (edits.py 와 같은 규칙) ----
  var PALETTE = { red: "#dc2626", orange: "#ea580c", yellow: "#facc15", green: "#16a34a", blue: "#2563eb",
    indigo: "#4338ca", violet: "#7c3aed", black: "#18181b", white: "#ffffff", gray: "#6b7280" };
  var PALETTE_KO = { red: "빨강", orange: "주황", yellow: "노랑", green: "초록", blue: "파랑",
    indigo: "남색", violet: "보라", black: "검정", white: "흰색", gray: "회색" };
  var TEXT_DARK = "#18181b", TEXT_LIGHT = "#ffffff", GROUP_COLOR = "gray", FACILITATOR_COLOR = "violet";
  var MAX_GROUPS = 20, MAX_GROUP_NAME = 40, MAX_GROUP_SHORT = 8, MAX_SPEAKER = 1000, TAG_CHARS = 4;
  var GID_RE = /^[A-Za-z0-9_-]{1,16}$/, SPK_RE = /^[0-9]{1,7}$/;
  // 새 소속에 차례로 주는 색
  var GROUP_CYCLE = ["blue", "red", "green", "orange", "violet", "indigo", "yellow", "gray", "black", "white"];

  function isPalette(c) { return typeof c === "string" && has(PALETTE, c); }

  function luminance(hx) {
    var c = [1, 3, 5].map(function (i) {
      var v = parseInt(hx.slice(i, i + 2), 16) / 255;
      return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
    });
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
  }

  function contrast(a, b) {
    var x = luminance(a), y = luminance(b);
    return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
  }

  // 팔레트 색 위 글자색: 어두운 글자·흰 글자 중 대비가 큰 쪽
  function textOn(color) {
    var hx = PALETTE[color];
    return contrast(hx, TEXT_DARK) >= contrast(hx, TEXT_LIGHT) ? TEXT_DARK : TEXT_LIGHT;
  }

  function oneLine(v, n) {
    v = trim(v.replace(/[\r\n\t]/g, " ").replace(/[\x00-\x08\x0b-\x1f\x7f]/g, ""));
    return trim(Array.from(v).slice(0, n).join(""));
  }

  // edits.clean_groups
  function cleanGroups(raw) {
    var out = [], seen = Object.create(null);
    if (!Array.isArray(raw)) return out;
    for (var j = 0; j < raw.length && out.length < MAX_GROUPS; j++) {
      var g = raw[j];
      if (!g || typeof g !== "object" || Array.isArray(g)) continue;
      var gid = g.id, name = g.name, short = g.short;
      if (typeof gid !== "string" || !GID_RE.test(gid) || seen[gid] || typeof name !== "string") continue;
      name = oneLine(name, MAX_GROUP_NAME);
      if (!name) continue;
      seen[gid] = true;
      out.push({ id: gid, name: name, short: typeof short === "string" ? oneLine(short, MAX_GROUP_SHORT) : "",
        color: isPalette(g.color) ? g.color : GROUP_COLOR });
    }
    return out;
  }

  // edits.clean_roles (키는 문자열). groups 가 null 이면 소속 id 는 형식만 본다.
  function cleanRoles(raw, groups) {
    var out = {};
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) return out;
    var ids = null;
    if (groups != null) {
      ids = Object.create(null);
      groups.forEach(function (g) { ids[g.id] = true; });
    }
    Object.keys(raw).forEach(function (k) {
      var v = raw[k];
      if (!v || typeof v !== "object" || Array.isArray(v) || !SPK_RE.test(k)) return;
      var n = Number(k);
      if (n > MAX_SPEAKER) return;
      var gid = v.group;
      var okGid = typeof gid === "string" && (ids === null ? GID_RE.test(gid) : !!ids[gid]);
      var r = { group: okGid ? gid : null, color: isPalette(v.color) ? v.color : null,
        facilitator: v.facilitator === true };
      if (r.group || r.color || r.facilitator) out[String(n)] = r;
    });
    return out;
  }

  // edits.group_tag: 약칭, 없으면 이름(길면 앞 4글자 + "…")
  function groupTag(g) {
    if (g.short) return g.short;
    var a = Array.from(g.name || "");
    return a.length <= TAG_CHARS + 1 ? a.join("") : a.slice(0, TAG_CHARS).join("") + "…";
  }

  // edits.effective_color: 고른 색, 없으면 간사 기본색, 아니면 null(화자 번호 색)
  function effectiveColor(role) {
    role = role || {};
    return role.color || (role.facilitator ? FACILITATOR_COLOR : null);
  }

  function addGroup(state) {
    var s = copyState(state);
    if (s.groups.length >= MAX_GROUPS) return s;
    var max = 0;
    s.groups.forEach(function (g) {
      var m = /^g([0-9]{1,6})$/.exec(g.id);
      if (m) max = Math.max(max, Number(m[1]));
    });
    s.groups.push({ id: "g" + (max + 1), name: "소속 " + (max + 1), short: "",
      color: GROUP_CYCLE[s.groups.length % GROUP_CYCLE.length] });
    return s;
  }

  // 이름을 비우면 이름은 바꾸지 않는다(소속이 사라지지 않게)
  function updateGroup(state, id, patch) {
    var s = copyState(state);
    s.groups = cleanGroups(s.groups.map(function (g) {
      if (g.id !== id) return g;
      var p = Object.assign({}, patch);
      if (has(p, "name") && !(typeof p.name === "string" && oneLine(p.name, MAX_GROUP_NAME))) delete p.name;
      return Object.assign({}, g, p);
    }));
    s.roles = cleanRoles(s.roles, s.groups);
    return s;
  }

  function moveGroup(state, id, delta) {
    var s = copyState(state);
    var k = s.groups.map(function (g) { return g.id; }).indexOf(id), j = k + delta;
    if (k < 0 || j < 0 || j >= s.groups.length) return s;
    var t = s.groups[k]; s.groups[k] = s.groups[j]; s.groups[j] = t;
    return s;
  }

  // 소속을 지우면 그 소속을 가리키던 화자 소속도 빠진다
  function removeGroup(state, id) {
    var s = copyState(state);
    s.groups = s.groups.filter(function (g) { return g.id !== id; });
    s.roles = cleanRoles(s.roles, s.groups);
    return s;
  }

  function setRole(state, speaker, patch) {
    var s = copyState(state), k = String(speaker);
    s.roles[k] = Object.assign({ group: null, color: null, facilitator: false }, s.roles[k] || {}, patch);
    s.roles = cleanRoles(s.roles, s.groups);
    return s;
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

  // render_html.group_utterances 와 같은 알고리즘: 같은 화자의 연이은 발언을 한 묶음으로.
  // 소속이 있는 화자는 소속 순서로 왼쪽·오른쪽 번갈아(1번째 왼쪽), 소속 없는 간사는 가운데,
  // 그 밖의 화자는 그들끼리 처음 나온 순서대로 왼쪽·오른쪽 번갈아, 화자 미상(null)은 늘 왼쪽(순서 셈에서 뺌).
  // items: [{i, sp}], groups: [{id,...}], roles: {"sp": {group, facilitator}} → [{sp, side, items: [i...]}]
  function groupUtterances(items, groups, roles) {
    var order = {}, n = 0, out = [], gidx = Object.create(null);
    (groups || []).forEach(function (g, k) { gidx[g.id] = k; });
    roles = roles || {};
    (items || []).forEach(function (it) {
      var sp = it.sp === undefined || it.sp === "" ? null : it.sp;
      var last = out[out.length - 1];
      if (last && last.sp === sp) { last.items.push(it.i); return; }
      var r = sp === null ? {} : (has(roles, String(sp)) && roles[String(sp)]) || {};
      var side = "left";
      if (sp === null) side = "left";
      else if (typeof r.group === "string" && r.group in gidx) side = gidx[r.group] % 2 === 0 ? "left" : "right";
      else if (r.facilitator) side = "center";
      else {
        if (!has(order, String(sp))) order[String(sp)] = n++;
        side = order[String(sp)] % 2 === 0 ? "left" : "right";
      }
      out.push({ sp: sp, side: side, items: [it.i] });
    });
    return out;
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

  // 공유용 "수정본 html" 에 남으면 안 되는 요소 (CSRF 토큰, 저장 주소, 저장 버튼, [저장] 안내,
  // 그리고 사본에서는 쓸모없는 [수정본 html 저장] 버튼)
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
    if (Array.isArray(state.groups)) out.groups = cleanGroups(state.groups);
    if (state.roles) out.speakers = cleanRoles(state.roles, out.groups || null);
    if (state.texts) out.texts = Object.assign({}, state.texts);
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

  function mdLine(name, time, text, personal) {
    return (personal ? "" : "**" + mdEscape(name) + "** ") + "[" + time + "] " + mdEscape(text);
  }

  var api = {
    copyState: copyState, applyRename: applyRename, applyMove: applyMove,
    newSpeakerId: newSpeakerId, colorIndex: colorIndex, spClass: spClass,
    labelOf: labelOf, fmtTime: fmtTime, serializeState: serializeState,
    safeJson: safeJson, mdEscape: mdEscape, mdLine: mdLine,
    checkedVisible: checkedVisible, selectableIndices: selectableIndices,
    INFO_CAPS: INFO_CAPS, cleanInfo: cleanInfo, applyInfo: applyInfo,
    parseAttendees: parseAttendees, groupUtterances: groupUtterances,
    PALETTE: PALETTE, PALETTE_KO: PALETTE_KO, contrast: contrast, textOn: textOn,
    cleanGroups: cleanGroups, cleanRoles: cleanRoles, groupTag: groupTag, effectiveColor: effectiveColor,
    addGroup: addGroup, updateGroup: updateGroup, moveGroup: moveGroup, removeGroup: removeGroup,
    setRole: setRole
  };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  if (typeof document === "undefined") return;

  // ---- DOM (서버가 그린 화면을 고치기만 한다; 데이터는 textContent 로만 넣는다) ----
  function init() {
    var stEl = document.getElementById("eardrop-state");
    var tx = document.getElementById("transcript");
    if (!stEl || !tx) return;
    var initial = JSON.parse(stEl.textContent);
    var personal = initial.mode === "personal";
    var state = copyState(initial);
    var $ = function (id) { return document.getElementById(id); };
    var bubbles = Array.prototype.slice.call(tx.querySelectorAll(".bubble"));
    // 발언 줄과 ★ 의 화면 순서(처음 그린 그대로). 다시 묶을 때 이 순서를 지킨다.
    var seq = Array.prototype.slice.call(tx.querySelectorAll(".bubble, .marker"));
    var initSp = bubbles.map(function (b) { return b.getAttribute("data-sp"); });
    var initText = bubbles.map(function (b) { return b.querySelector(".text").textContent; });
    var legend = $("legend"), moveTo = $("move-to"), player = $("player"), groupList = $("group-list");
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

    // 팔레트 색 클래스(pc-*) 바꾸기
    function setPcClass(el, color) {
      Array.prototype.slice.call(el.classList).forEach(function (c) {
        if (c.indexOf("pc-") === 0) el.classList.remove(c);
      });
      if (color) el.classList.add("pc-" + color);
    }

    function roleOf(sp) { return sp === null ? {} : (state.roles[String(sp)] || {}); }

    function groupById(id) {
      return state.groups.filter(function (g) { return g.id === id; })[0] || null;
    }

    function el(tag, cls, text) {
      var x = document.createElement(tag);
      if (cls) x.className = cls;
      if (text !== undefined) x.textContent = text;
      return x;
    }

    function tagEl(g) {
      var t = el("span", "gtag pc-" + g.color, groupTag(g));
      t.setAttribute("title", g.name);
      return t;
    }

    function setBubbleSpeaker(b, sp) {
      b.setAttribute("data-sp", sp === null ? "" : String(sp));
      setSpClass(b, sp);
      var w = b.querySelector(".who");
      if (w) w.setAttribute("data-sp", sp === null ? "" : String(sp));
    }

    function groupEl(g) {
      var spv = g.sp === null ? "" : String(g.sp), r = roleOf(g.sp), grp = r.group ? groupById(r.group) : null;
      var box = el("div", "grp " + g.side + " " + spClass(g.sp));
      setPcClass(box, effectiveColor(r));
      if (r.facilitator) box.classList.add("fac");
      box.setAttribute("data-sp", spv);
      var head = el("div", "ghead");
      if (grp) head.appendChild(tagEl(grp));
      var av = el("span", "av");
      av.setAttribute("aria-hidden", "true");
      var who = el("span", "gwho");
      who.setAttribute("data-sp", spv);
      head.appendChild(av); head.appendChild(who);
      if (r.facilitator) head.appendChild(el("span", "fac-badge", "간사"));
      box.appendChild(head); box.appendChild(el("div", "stack"));
      return box;
    }

    // 편집(이름 바꾸기·옮기기·되돌리기) 뒤 묶음과 좌우를 지금 데이터로 다시 계산한다(서버와 같은 알고리즘)
    function regroup() {
      if (personal) return;
      if (!bubbles.length) return;
      var groups = groupUtterances(bubbles.map(function (b) {
        var sp = spOf(b.getAttribute("data-sp"));
        setPcClass(b, effectiveColor(roleOf(sp)));
        return { i: Number(b.getAttribute("data-i")), sp: sp };
      }), state.groups, state.roles);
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

    function paletteSelect(cls, sp, empty, label) {
      var sel = el("select", cls);
      if (sp !== null) sel.setAttribute("data-sp", String(sp));
      sel.setAttribute("aria-label", label);
      if (empty) { var o0 = el("option", "", empty); o0.value = ""; sel.appendChild(o0); }
      Object.keys(PALETTE).forEach(function (k) {
        var o = el("option", "", PALETTE_KO[k]);
        o.value = k;
        sel.appendChild(o);
      });
      return sel;
    }

    function legendRow(sp) {
      var li = el("li", "leg " + spClass(sp));
      li.setAttribute("data-sp", String(sp));
      li.setAttribute("data-dyn", "1");
      var dot = el("i", "dot");
      dot.setAttribute("aria-hidden", "true");
      var inp = el("input", "rename");
      inp.setAttribute("data-sp", String(sp));
      inp.setAttribute("maxlength", "40");
      inp.setAttribute("aria-label", "화자 " + sp + " 이름");
      var gsel = el("select", "role-group");
      gsel.setAttribute("data-sp", String(sp));
      gsel.setAttribute("aria-label", "화자 " + sp + " 소속");
      var lbl = el("label", "fac-lbl");
      var cb = el("input", "role-fac");
      cb.type = "checkbox";
      cb.setAttribute("data-sp", String(sp));
      cb.setAttribute("aria-label", "화자 " + sp + " 간사");
      lbl.appendChild(cb); lbl.appendChild(document.createTextNode("간사"));
      var btn = el("button", "pick", "전체 선택");
      btn.type = "button";
      btn.setAttribute("data-sp", String(sp));
      btn.setAttribute("aria-label", "이 화자 발언 전체 선택");
      [dot, inp, gsel, paletteSelect("role-color", sp, "기본 색", "화자 " + sp + " 색"), lbl, btn]
        .forEach(function (x) { li.appendChild(x); });
      return li;
    }

    // 화자 목록을 소속별 칸(소속 순서, 소속 없음은 마지막)으로 다시 나누고, 칸 안 입력값을 상태에 맞춘다
    function layoutLegend() {
      if (personal) return;
      var rows = Array.prototype.slice.call(legend.querySelectorAll(".leg"));
      rows.sort(function (a, b) { return Number(a.getAttribute("data-sp")) - Number(b.getAttribute("data-sp")); });
      while (legend.firstChild) legend.removeChild(legend.firstChild);
      var lists = Object.create(null);
      state.groups.concat([null]).forEach(function (g) {
        var sec = el("section", "leg-sec"), head = el("div", "leg-h"), ul = el("ul", "leg-list");
        sec.setAttribute("data-g", g ? g.id : "");
        head.appendChild(g ? tagEl(g) : el("span", "none", "소속 없음"));
        head.hidden = !state.groups.length;
        sec.appendChild(head); sec.appendChild(ul);
        legend.appendChild(sec);
        lists[g ? g.id : ""] = ul;
      });
      rows.forEach(function (li) {
        var sp = Number(li.getAttribute("data-sp")), r = roleOf(sp);
        var gid = r.group && lists[r.group] ? r.group : "";
        lists[gid].appendChild(li);
        var gsel = li.querySelector(".role-group");
        while (gsel.firstChild) gsel.removeChild(gsel.firstChild);
        var o0 = el("option", "", "소속 없음");
        o0.value = "";
        gsel.appendChild(o0);
        state.groups.forEach(function (g) {
          var o = el("option", "", g.name);
          o.value = g.id;
          gsel.appendChild(o);
        });
        gsel.value = gid;
        li.querySelector(".role-color").value = r.color || "";
        li.querySelector(".role-fac").checked = !!r.facilitator;
        setPcClass(li, effectiveColor(r));
      });
    }

    function groupRow(g, k) {
      var li = el("li", "grow");
      li.setAttribute("data-g", g.id);
      var name = el("input", "g-name");
      name.setAttribute("maxlength", String(MAX_GROUP_NAME));
      name.setAttribute("aria-label", "소속 이름");
      name.value = g.name;
      var short = el("input", "g-short");
      short.setAttribute("maxlength", String(MAX_GROUP_SHORT));
      short.setAttribute("placeholder", "약칭");
      short.setAttribute("aria-label", "소속 약칭");
      short.value = g.short;
      var color = paletteSelect("g-color", null, "", "소속 색");
      color.value = g.color;
      li.appendChild(tagEl(g));
      [name, short, color, el("span", "g-side", k % 2 === 0 ? "왼쪽" : "오른쪽")]
        .forEach(function (x) { li.appendChild(x); });
      [["g-up", "↑", "위로"], ["g-down", "↓", "아래로"], ["g-del", "삭제", "소속 삭제"]].forEach(function (b) {
        var x = el("button", b[0], b[1]);
        x.type = "button";
        x.setAttribute("aria-label", b[2]);
        li.appendChild(x);
      });
      return li;
    }

    function renderGroupList() {
      if (personal) return;
      while (groupList.firstChild) groupList.removeChild(groupList.firstChild);
      state.groups.forEach(function (g, k) { groupList.appendChild(groupRow(g, k)); });
    }

    function refreshLayout() {
      layoutLegend();
      regroup();
    }

    function ensureSpeakerUI(sp) {
      if (!legend.querySelector('.leg[data-sp="' + sp + '"]')) {
        legend.querySelector('.leg-sec[data-g=""] .leg-list').appendChild(legendRow(sp));
        layoutLegend();
      }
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
      var t = ev.target, sp = spOf(t.getAttribute("data-sp"));
      if (sp !== null && !t.classList.contains("rename")) {
        if (t.classList.contains("role-group")) state = setRole(state, sp, { group: t.value || null });
        else if (t.classList.contains("role-color")) state = setRole(state, sp, { color: t.value || null });
        else if (t.classList.contains("role-fac")) state = setRole(state, sp, { facilitator: t.checked });
        else return;
        refreshLayout();
        return;
      }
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

    // 소속 편집: 이름·약칭·색은 그 줄만 고치고, 추가·순서·삭제는 목록을 다시 그린다
    groupList.addEventListener("change", function (ev) {
      var t = ev.target, li = t.closest(".grow");
      if (!li) return;
      var id = li.getAttribute("data-g"), patch = {};
      if (t.classList.contains("g-name")) patch.name = t.value;
      else if (t.classList.contains("g-short")) patch.short = t.value;
      else if (t.classList.contains("g-color")) patch.color = t.value;
      else return;
      state = updateGroup(state, id, patch);
      var g = groupById(id);
      li.querySelector(".g-name").value = g.name;
      li.querySelector(".g-short").value = g.short;
      li.replaceChild(tagEl(g), li.querySelector(".gtag"));
      refreshLayout();
    });
    groupList.addEventListener("click", function (ev) {
      var b = ev.target.closest && ev.target.closest("button"), li = b && b.closest(".grow");
      if (!li) return;
      var id = li.getAttribute("data-g");
      if (b.classList.contains("g-up")) state = moveGroup(state, id, -1);
      else if (b.classList.contains("g-down")) state = moveGroup(state, id, 1);
      else if (b.classList.contains("g-del")) state = removeGroup(state, id);
      else return;
      renderGroupList();
      refreshLayout();
    });
    $("group-add").addEventListener("click", function () {
      if (state.groups.length >= MAX_GROUPS) { toast("소속은 " + MAX_GROUPS + "개까지 만들 수 있습니다.", true); return; }
      state = addGroup(state);
      renderGroupList();
      refreshLayout();
      var rows = groupList.querySelectorAll(".g-name");
      if (rows.length) { rows[rows.length - 1].focus(); rows[rows.length - 1].select(); }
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
        var who = b.querySelector(".who");
        var s = (b.querySelector(".text").textContent + " " + (who ? who.textContent : "")).toLowerCase();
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

    var audioInput = $("audio-source"), audioUrl;
    var defaultAudio = player && player.getAttribute("src");
    var toggle = $("click-play");
    function updateClickPlay() {
      document.body.classList.toggle("click-play-enabled", toggle.checked);
      tx.querySelectorAll(".bubble .text").forEach(function (text) {
        if (toggle.checked) {
          text.setAttribute("role", "button");
          text.tabIndex = 0;
        } else {
          text.removeAttribute("role");
          text.removeAttribute("tabindex");
        }
        if (text.closest(".paragraph")) {
          text.contentEditable = String(!toggle.checked);
          if (!toggle.checked) text.setAttribute("role", "textbox");
        }
      });
    }
    toggle.addEventListener("change", updateClickPlay);
    updateClickPlay();
    if (audioInput && player) audioInput.addEventListener("change", function () {
      if (audioUrl) URL.revokeObjectURL(audioUrl);
      var file = audioInput.files[0];
      audioUrl = file ? URL.createObjectURL(file) : null;
      if (audioUrl) {
        player.src = audioUrl;
        toggle.checked = true;
        updateClickPlay();
      }
      else if (defaultAudio) player.src = defaultAudio;
      else { player.removeAttribute("src"); player.load(); }
    });
    if (player) player.addEventListener("error", function () { $("audio-picker").open = true; });
    tx.addEventListener("keydown", function (event) {
      if (toggle.checked && (event.key === "Enter" || event.key === " ") && event.target.matches(".bubble .text")) {
        event.preventDefault();
        event.target.click();
      }
    });

    // 발언 클릭 재생은 그 발언의 끝에서 멈춘다. 시각 버튼은 기존처럼 계속 재생한다.
    var playUntil = null;
    if (player) player.addEventListener("timeupdate", function () {
      if (playUntil !== null && player.currentTime >= playUntil) {
        player.pause();
        playUntil = null;
      }
    });
    document.addEventListener("click", function (ev) {
      var t = ev.target.closest && ev.target.closest("button.time, button.mtime");
      if (!t && toggle && toggle.checked && ev.target.closest && ev.target.closest(".bubble .text")) {
        if (window.getSelection && String(window.getSelection())) return;
        t = ev.target.closest(".bubble");
      }
      if (!t || !player) return;
      if (!player.getAttribute("src")) { toast("원본 녹음을 먼저 선택하세요.", true); return; }
      var start = Number(t.getAttribute("data-t")) || 0;
      var end = t.classList.contains("bubble") ? Number(t.getAttribute("data-end")) : 0;
      playUntil = end > start ? end : null;
      player.currentTime = start;
      var p = player.play();
      if (p && p.catch) p.catch(function (error) {
        if (error.name !== "AbortError") toast("녹음을 재생하지 못했습니다. 원본 녹음 파일을 확인하세요.", true);
      });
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
      t.textContent = on ? "입력 닫기" : (personal ? "기록 정보 수정" : "회의 정보 수정");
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

    // 개인 전사 교정: 원본과 분리해 저장하고 HTML 사본에도 현재 글을 남긴다.
    if (personal) tx.addEventListener("input", function (ev) {
      var text = ev.target.closest && ev.target.closest(".text");
      if (!text) return;
      var value = text.textContent;
      if (value.length > 20000) {
        value = value.slice(0, 20000);
        text.textContent = value;
        toast("한 구간은 20000자까지 교정할 수 있습니다.", true);
      }
      state.texts[text.closest(".bubble").getAttribute("data-i")] = value;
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
        var who = b.querySelector(".who");
        return mdLine(who ? who.textContent : "", b.querySelector(".time").textContent,
          b.querySelector(".text").textContent, personal);
      }).join("\n\n") + "\n";
      if (navigator.clipboard && window.isSecureContext) {
        navigator.clipboard.writeText(text).then(function () {
          toast("마크다운을 복사했습니다.");
        }, function () { fallbackCopy(text); });
      } else {
        fallbackCopy(text);
      }
    });

    var saveDocument = $("save-document");
    if (saveDocument) {
      saveDocument.addEventListener("click", function () {
        saveDocument.disabled = true;
        window.parent.postMessage({ type: "eardrop-save-edits", edits: JSON.parse(serializeState(state)) }, "*");
      });
      window.addEventListener("message", function (event) {
        if (event.source !== window.parent || !event.data || event.data.type !== "eardrop-edits-saved") return;
        saveDocument.disabled = false;
        toast(event.data.error || "편집을 저장했습니다.", Boolean(event.data.error));
      });
    }

    // 수정본 html 저장 (현재 화면 + 현재 편집 상태)
    var saveEdited = $("save-edited");
    if (saveEdited) saveEdited.addEventListener("click", function () {
      stEl.textContent = safeJson(state);
      var clone = document.documentElement.cloneNode(true);
      clone.querySelectorAll(".bubble").forEach(function (b) {
        b.hidden = false;
        b.classList.remove("selected");
      });
      clone.querySelectorAll(".grp").forEach(function (g) { g.hidden = false; });
      clone.querySelector("#transcript").classList.remove("table");
      clone.querySelector("#q").removeAttribute("value");
      clone.querySelector("#sel-count").textContent = "0개 선택";
      clone.querySelector("#view-toggle").setAttribute("aria-pressed", "false");
      clone.querySelector("#view-toggle").textContent = "표로 보기";
      // 입력 칸의 현재 값은 복제되지 않으므로 상태 값을 속성·내용으로 옮기고, 사본은 읽기 상태로 연다
      var ci = clone.querySelector("#info");
      Object.keys(INFO_IDS).forEach(function (k) {
        var el = clone.querySelector("#" + INFO_IDS[k]), v = (state.info || {})[k] || "";
        if (el.tagName === "TEXTAREA") el.textContent = v; else el.setAttribute("value", v);
      });
      setEditing(ci, false);
      var savedAudio = clone.querySelector("#player");
      if (savedAudio) {
        if (defaultAudio && !document.body.hasAttribute("data-in-app")) savedAudio.setAttribute("src", defaultAudio);
        else {
          savedAudio.removeAttribute("src");
          clone.querySelector("#click-play").removeAttribute("checked");
          clone.querySelector("#audio-picker").setAttribute("open", "");
        }
      }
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
      bubbles.forEach(function (b, k) {
        setBubbleSpeaker(b, spOf(initSp[k])); setChecked(b, false);
        if (personal) b.querySelector(".text").textContent = initText[k];
      });
      document.querySelectorAll("[data-dyn]").forEach(function (el) { el.parentNode.removeChild(el); });
      layoutLegend();
      state.speakers.forEach(ensureSpeakerUI);
      stEl.textContent = safeJson(state);
      setInfoInputs(state.info);
      renderInfo();
      renderGroupList();
      layoutLegend();
      regroup();
      updateCount();
      toast("처음 상태로 되돌렸습니다.");
    });

    // 소속 편집 줄과 화자 목록 입력값을 상태에 맞춘다(내려받은 사본은 입력값이 복제되지 않으므로 필요)
    renderGroupList();
    layoutLegend();
    state.speakers.forEach(ensureSpeakerUI);
    setInfoInputs(state.info);
    renderInfo();
    regroup();
    refreshLabels();
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
})();
