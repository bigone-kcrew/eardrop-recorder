// eardrop 로컬 화면 스크립트 (프레임워크 없음)
(function () {
  "use strict";
  var meta = document.querySelector('meta[name="eardrop-csrf"]');
  var csrf = meta ? meta.getAttribute("content") : "";

  function $(id) { return document.getElementById(id); }

  // ---- 상태 폴링: 처리·내려받기가 진행 중일 때만 1.5초마다 ----
  var timer = null, wasBusy = null;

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
        if (busy) timer = setTimeout(poll, 1500);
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
      fetch(action, { method: "POST", credentials: "same-origin", headers: { "X-CSRF": csrf } })
        .then(function (r) {
          if (!r.ok) alert("요청을 처리하지 못했습니다 (상태 " + r.status + ").");
          startPolling();
        }, function () { alert("프로그램에 연결하지 못했습니다."); })
        .then(function () { if (btn) btn.disabled = false; });
    });
  });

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
