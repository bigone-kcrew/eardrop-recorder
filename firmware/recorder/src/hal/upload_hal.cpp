#include "upload_hal.h"

#include <Arduino.h>
#include <ArduinoJson.h>
#include <HTTPClient.h>
#include <SD_MMC.h>
#include <WiFi.h>
#include <WiFiClientSecure.h>

#include "../core/upload_plan.h"
#include "../core/upload_reply.h"
#include "storage_hal.h"
#include "tls_client.h"

extern const uint8_t x509_crt_bundle_start[] asm("_binary_x509_crt_bundle_start");
extern const uint8_t x509_crt_bundle_end[] asm("_binary_x509_crt_bundle_end");

struct Reply {
  int code = 0;
  std::string body;
  bool tlsError = false;
  PinFailure pinFailure = PinFailure::None;
};

// 본문은 바이트 배열(body) 또는 스트림(stream, streamLen) 중 하나.
static Reply http_do(const char* method, const std::string& url, const std::string& token, const std::string& pin, const char* contentType, const uint8_t* body,
                     size_t bodyLen, Stream* stream, size_t streamLen) {
  Reply r;
  const bool https = url.compare(0, 8, "https://") == 0;
  HTTPClient http;
  TlsClient sc(pin, x509_crt_bundle_start, (size_t)(x509_crt_bundle_end - x509_crt_bundle_start));
  WiFiClient pc;
  if (https) {
    http.begin(sc, url.c_str());
  } else {
    if (!pin.empty()) { r.pinFailure = PinFailure::Invalid; return r; }
    http.begin(pc, url.c_str());
  }
  http.setTimeout(30000);
  http.addHeader("Authorization", String("Bearer ") + token.c_str());
  http.addHeader("Content-Type", contentType);
  if (stream) r.code = http.sendRequest(method, stream, streamLen);
  else r.code = http.sendRequest(method, (uint8_t*)body, bodyLen);
  if (r.code > 0) {
    String b = http.getString();
    r.body = b.c_str();
  } else if (https) {
    char err[64];
    r.tlsError = sc.lastError(err, sizeof(err)) != 0;
  }
  r.pinFailure = sc.pinFailure();
  http.end();
  return r;
}

static bool aborted(const volatile bool* f) { return f && *f; }

// 중단 요청을 확인하며 기다린다. 중단되면 false.
static bool wait_ms(uint32_t ms, const volatile bool* abortFlag) {
  const uint32_t t0 = millis();
  while (millis() - t0 < ms) {
    if (aborted(abortFlag)) return false;
    delay(50);
  }
  return true;
}

static UpResult net_failure(const Reply& r) {
  switch (r.pinFailure) {
    case PinFailure::Mismatch: return UpResult::PinMismatch;
    case PinFailure::Invalid: return UpResult::PinInvalid;
    case PinFailure::MissingCertificate: return UpResult::PinMissing;
    default: return r.tlsError ? UpResult::TlsFail : UpResult::NoNet;
  }
}

UpResult upload_recording(const ServerCfg& srv, const char* mode, const std::string& wavPath, bool devHttp, const volatile bool* abortFlag,
                          const std::function<void(uint64_t, uint64_t)>& progress) {
  (void)devHttp;
  const std::string base = storage_hal::base_of(wavPath);
  std::string metaText;
  if (!storage_hal::read_text(base + ".json", metaText)) return UpResult::ServerFail;
  const std::string sha = storage_hal::compute_sha256(wavPath, abortFlag);
  if (aborted(abortFlag)) return UpResult::Aborted;
  if (sha.empty()) return UpResult::ServerFail;
  File probe = SD_MMC.open(wavPath.c_str(), FILE_READ);
  if (!probe) return UpResult::ServerFail;
  const uint64_t total = probe.size();
  probe.close();

  String startBody;
  {  // JsonDocument는 이 블록 안에서만 쓴다
    JsonDocument meta;
    if (deserializeJson(meta, metaText)) return UpResult::ServerFail;
    meta["sha256"] = sha.c_str();
    meta["total_bytes"] = (uint64_t)total;
    serializeJson(meta, startBody);
  }

  const std::string root = srv.url + "/ingest/" + mode;
  std::string uploadId;
  uint64_t offset = 0;
  bool restarted = false;

  auto start = [&]() -> UpResult {
    for (int a = 0; a < 4; a++) {
      if (aborted(abortFlag)) return UpResult::Aborted;
      const Reply r = http_do("POST", root + "/start", srv.token, srv.pin, "application/json", (const uint8_t*)startBody.c_str(), startBody.length(), nullptr, 0);
      if (r.pinFailure != PinFailure::None) return net_failure(r);
      const StartReply sr = decide_start(r.code, r.body, total);
      switch (sr.step) {
        case Step::Advance: uploadId = sr.uploadId; offset = sr.offset; return UpResult::Ok;
        case Step::Conflict: return UpResult::Conflict;
        case Step::Auth: return UpResult::AuthFail;
        case Step::Retry:
          if (a == 3) return net_failure(r);
          if (!wait_ms(retry_delay_ms(a), abortFlag)) return UpResult::Aborted;
          break;
        default: return UpResult::ServerFail;
      }
    }
    return UpResult::NoNet;
  };

  UpResult st = start();
  if (st != UpResult::Ok) return st;
  if (progress) progress(offset, total);  // 이어올리기 시작 위치를 알려 속도·남은 시간 계산에서 이미 올린 양을 뺀다

  int attempt = 0, resyncs = 0;
  ChunkSizer sizer;  // 끊기는 망에서는 조각을 줄인다
  for (;;) {
    if (aborted(abortFlag)) return UpResult::Aborted;
    if (offset > total) return UpResult::ServerFail;
    const Chunk c = next_chunk(total, offset, sizer.bytes());
    Reply r;
    Decision d;
    const bool finishing = c.len == 0;
    if (finishing) {
      const std::string body = std::string("{\"sha256\":\"") + sha + "\"}";
      r = http_do("POST", root + "/" + uploadId + "/finish", srv.token, srv.pin, "application/json", (const uint8_t*)body.c_str(), body.size(), nullptr, 0);
      d = decide_finish(r.code, r.body, total);
    } else {
      File f = SD_MMC.open(wavPath.c_str(), FILE_READ);
      if (!f) return UpResult::ServerFail;
      f.seek(c.offset);
      r = http_do("PUT", root + "/" + uploadId + "?offset=" + std::to_string(c.offset), srv.token, srv.pin, "application/octet-stream", nullptr, 0, &f, c.len);
      f.close();
      d = decide_put(r.code, r.body, c.offset, c.len);
    }
    if (r.pinFailure != PinFailure::None) return net_failure(r);
    switch (d.step) {
      case Step::Done:
        storage_hal::mark_sent(wavPath);  // ack({"ok":true})를 받았을 때만
        if (progress) progress(total, total);
        return UpResult::Ok;
      case Step::Advance:
        offset = d.offset;
        attempt = 0;
        sizer.onSuccess();
        if (progress) progress(offset, total);
        break;
      case Step::Resync:
        if (++resyncs > 8) return UpResult::ServerFail;  // 서버와 위치가 계속 어긋나면 포기(무한 반복 방지)
        offset = d.offset;
        break;
      case Step::Restart:
        if (restarted) return UpResult::ServerFail;
        restarted = true;
        st = start();
        if (st != UpResult::Ok) return st;
        break;
      case Step::Retry:
        sizer.onFailure();
        if (++attempt > 5) return net_failure(r);
        if (!wait_ms(retry_delay_ms(attempt - 1), abortFlag)) return UpResult::Aborted;
        break;
      case Step::Conflict: return UpResult::Conflict;
      case Step::Auth: return UpResult::AuthFail;
      case Step::Fail:
        if (finishing) storage_hal::clear_sha_cache(wavPath);  // 해시가 틀렸을 가능성에 대비해 다음에 다시 계산
        return UpResult::ServerFail;
    }
  }
}
