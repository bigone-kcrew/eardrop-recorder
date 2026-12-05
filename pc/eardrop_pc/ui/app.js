// eardrop 로컬 화면 스크립트 (프레임워크 없음)
(function () {
  "use strict";
  var meta = document.querySelector('meta[name="eardrop-csrf"]');
  var csrf = meta ? meta.getAttribute("content") : "";

  function $(id) { return document.getElementById(id); }

  // ---- 상태 폴링: 처리·내려받기가 진행 중일 때만 1.5초마다 ----
  var timer = null, wasBusy = null, previousReceived = null;

  function statusText(st) {
    if (!st.running) return "대기 중";
    var pct = Math.round((Number(st.progress) || 0) * 100);
    return "처리 중: " + st.rid + " · " + (st.stage || "준비") + " " + pct + "%";
  }

  function dlText(d) {
    if (!d) return "";
    if (d.running) return "내려받는 중: " + d.model + " …";
    if (d.error) return "내려받기 실패(" + d.model + "): " + d.error;
    if (d.model) return "내려받기 완료: " + d.model;
    return "";
  }

  function poll() {
    timer = null;
    fetch("/status", { credentials: "same-origin", cache: "no-store" })
      .then(function (r) { return r.json(); })
      .then(function (st) {
        var busy = !!(st.running || (st.download && st.download.running));
        var rs = $("receive-status"), incoming = st.receive || [];
        // Refresh the recording list once an upload finishes while this page is open.
        var receivedCount = incoming.filter(function (r) { return r.state === "done"; }).length;
        if (rs && previousReceived !== null && receivedCount > previousReceived) { location.reload(); return; }
        previousReceived = receivedCount;
        if (rs) {
          rs.textContent = incoming.length ? incoming.slice(0, 3).map(function (r) {
            var label = r.mode === "meeting" ? "회의" : "음성 메모";
            var state = {receiving: "수신 중", interrupted: "전송 중단됨 · 재전송 대기", done: "수신 완료", failed: "수신 실패"}[r.state] || "대기";
            return label + " · " + state + " · " + Math.round((r.received || 0) / 1048576 * 10) / 10 + " / " + Math.round((r.total || 0) / 1048576 * 10) / 10 + " MB";
          }).join(" / ") : "수신 대기 중";
        }
        var ws = $("worker-status"), bar = $("worker-bar");
        if (ws) ws.textContent = statusText(st);
        if (bar) bar.style.width = (st.running ? Math.round((Number(st.progress) || 0) * 100) : 0) + "%";
        // 내려받기 상태는 그 모델이 있는 카드(data-dl 목록)에만 보인다
        document.querySelectorAll("[data-dl]").forEach(function (ds) {
          var mine = st.download && (" " + ds.getAttribute("data-dl") + " ").indexOf(" " + st.download.model + " ") >= 0;
          ds.textContent = mine ? dlText(st.download) : "";
        });
        // 끝나면 목록(상태·버튼)을 새로 그리기 위해 다시 불러온다
        if (wasBusy && !busy) { location.reload(); return; }
        wasBusy = busy;
        if (busy || rs) timer = setTimeout(poll, 1500);
      }, function () {
        timer = setTimeout(poll, 5000);
      });
  }

  function startPolling() {
    if (timer) clearTimeout(timer);
    wasBusy = true;
    timer = setTimeout(poll, 300);
  }

  if (document.querySelector("[data-poll]")) poll();

  // ---- 처리 시작·취소·내려받기 버튼: 새로 고침 없이 보내고 폴링 ----
  document.querySelectorAll("form.js-post").forEach(function (f) {
    var action = f.getAttribute("action") || "";
    if (!/^\/(process|cancel|models\/)/.test(action)) return;  // 토큰 폐기 등은 일반 폼 제출
    f.addEventListener("submit", function (ev) {
      ev.preventDefault();
      var btn = f.querySelector("button");
      if (btn) btn.disabled = true;
      fetch(action, { method: "POST", credentials: "same-origin", headers: { "X-CSRF": csrf },
        body: new URLSearchParams(new FormData(f)) })
        .then(function (r) {
          if (!r.ok) alert("요청을 처리하지 못했습니다 (상태 " + r.status + ").");
          startPolling();
        }, function () { alert("프로그램에 연결하지 못했습니다."); })
        .then(function () { if (btn) btn.disabled = false; });
    });
  });

  // ---- 요약 공급자: 고르면 주소·모델을 채운다(공급자 주소는 고정, 모델은 바꿀 수 있음) ----
  var llmUrl = $("llm-url"), llmModel = $("llm-model");
  var provs = document.querySelectorAll('input[name="llm_provider"]');
  provs.forEach(function (r) {
    r.addEventListener("change", function () {
      if (!r.checked || !llmUrl || !llmModel) return;
      // 입력 중인 이전 공급자의 인증값도 다른 공급자에 보내지 않는다.
      document.querySelectorAll('input[name="llm_key"], input[name="llm_header_value"]').forEach(function (s) {
        s.value = "";
      });
      var url = r.getAttribute("data-url") || "";
      if (url) {
        llmUrl.value = url;
        llmUrl.readOnly = true;
        llmModel.value = r.getAttribute("data-model") || "";
      } else {
        // 직접 지정: 공급자 주소가 남아 있으면 비운다
        var wasPreset = false;
        provs.forEach(function (o) { if (o.getAttribute("data-url") && o.getAttribute("data-url") === llmUrl.value) wasPreset = true; });
        if (wasPreset) { llmUrl.value = ""; llmModel.value = ""; }
        llmUrl.readOnly = false;
        llmUrl.focus();
      }
    });
  });

  // ---- 연결 시험: 화면에 적힌 값(저장 전)으로 한 번 보내 본다 ----
  var testBtn = $("llm-test");
  if (testBtn) {
    testBtn.addEventListener("click", function () {
      var form = testBtn.form, msg = $("llm-test-msg");
      if (!form) return;
      testBtn.disabled = true;
      if (msg) msg.textContent = "시험하는 중…";
      var body = new URLSearchParams(new FormData(form)).toString();
      fetch("/settings/llm-test", {
        method: "POST", credentials: "same-origin",
        headers: { "X-CSRF": csrf, "Content-Type": "application/x-www-form-urlencoded" }, body: body
      })
        .then(function (r) { return r.json(); })
        .then(function (d) {
          if (msg) msg.textContent = d.ok ? d.message : ("실패: " + d.error);
        }, function () { if (msg) msg.textContent = "프로그램에 연결하지 못했습니다."; })
        .then(function () { testBtn.disabled = false; });
    });
  }

  // ---- 기기 설정값 복사 (클립보드가 안 되면 글을 선택해 두고 안내) ----
  document.querySelectorAll("[data-copy]").forEach(function (b) {
    b.addEventListener("click", function () {
      var ta = $(b.getAttribute("data-copy")), msg = $("copy-msg");
      if (!ta) return;
      function fallback() {
        ta.focus();
        ta.select();
        var ok = false;
        try { ok = document.execCommand("copy"); } catch (e) { ok = false; }
        if (msg) msg.textContent = ok ? "복사했습니다." : "자동 복사가 안 됩니다. 선택된 글을 Ctrl+C로 복사하세요.";
      }
      if (navigator.clipboard && window.isSecureContext) {
        navigator.clipboard.writeText(ta.value).then(function () {
          if (msg) msg.textContent = "복사했습니다.";
        }, fallback);
      } else {
        fallback();
      }
    });
  });
})();
