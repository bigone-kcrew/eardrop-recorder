(function () {
  "use strict";
  var meta = document.querySelector('meta[name="eardrop-csrf"]');
  var csrf = meta ? meta.content : "";
  var form = document.getElementById("device-server-form");
  function post(url, data) {
    return fetch(url, {method: "POST", credentials: "same-origin",
      headers: {"X-CSRF": csrf, "Content-Type": "application/x-www-form-urlencoded"},
      body: data || ""}).then(function (r) {
        return r.json().then(function (d) {
          if (!r.ok || d.ok === false) throw new Error(d.error || "처리하지 못했습니다.");
          return d;
        });
      });
  }
  if (form) form.addEventListener("submit", function (ev) {
    ev.preventDefault();
    var out = document.getElementById("device-server-result"), button = form.querySelector("button");
    button.disabled = true;
    out.textContent = "녹음기에 설정을 보내는 중…";
    post("/device/server", new URLSearchParams(new FormData(form)).toString()).then(function () {
      out.textContent = "기기에 저장했습니다. PC를 원래 Wi-Fi로 되돌리세요.";
      form.querySelector('[name="token"]').value = "";
    }).catch(function (err) {
      out.textContent = err.message;
      button.disabled = false;
    });
  });
  var download = document.getElementById("device-fw-download");
  var upload = document.getElementById("device-fw-upload");
  var result = document.getElementById("device-fw-result");
  if (!download) return;
  function poll() {
    fetch("/device/firmware", {credentials: "same-origin", cache: "no-store"}).then(function (r) {
      return r.json();
    }).then(function (st) {
      download.disabled = !!st.running;
      upload.disabled = !st.ready || !!st.running;
      result.textContent = st.error || (st.running ? "펌웨어를 내려받는 중…" :
        (st.ready ? st.tag + " 내려받기·SHA-256 확인 완료. PC를 녹음기 Wi-Fi로 바꾼 뒤 보내세요." : "아직 내려받은 펌웨어가 없습니다."));
      if (st.running) setTimeout(poll, 1500);
    }).catch(function () { result.textContent = "PC 프로그램과 연결하지 못했습니다."; });
  }
  download.addEventListener("click", function () {
    download.disabled = true;
    post("/device/firmware/download").then(poll).catch(function (err) {
      result.textContent = err.message; download.disabled = false;
    });
  });
  upload.addEventListener("click", function () {
    if (!window.confirm("녹음기의 펌웨어를 갱신하고 다시 시작합니다. 충분히 충전했고 EARDROP Wi-Fi에 연결했나요?")) return;
    upload.disabled = true; download.disabled = true;
    result.textContent = "기기에 펌웨어를 보내는 중입니다. 전원을 끄지 마세요…";
    post("/device/firmware/upload").then(function () {
      result.textContent = "갱신했습니다. 기기가 다시 시작하면 PC를 원래 Wi-Fi로 되돌리세요.";
      download.disabled = false;
    }).catch(function (err) {
      result.textContent = err.message; upload.disabled = false; download.disabled = false;
    });
  });
  poll();
}());
