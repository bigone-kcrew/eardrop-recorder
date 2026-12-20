#include "upload_reply.h"

#include <cctype>

static bool find_value(const std::string& b, const char* key, size_t& pos) {
  const std::string k = std::string("\"") + key + "\"";
  size_t p = 0;
  while ((p = b.find(k, p)) != std::string::npos) {
    size_t q = p + k.size();
    while (q < b.size() && std::isspace((unsigned char)b[q])) q++;
    if (q < b.size() && b[q] == ':') {
      q++;
      while (q < b.size() && std::isspace((unsigned char)b[q])) q++;
      pos = q;
      return true;
    }
    p++;
  }
  return false;
}

bool json_u64(const std::string& body, const char* key, uint64_t& out) {
  size_t p;
  if (!find_value(body, key, p) || p >= body.size() || !std::isdigit((unsigned char)body[p])) return false;
  uint64_t v = 0;
  while (p < body.size() && std::isdigit((unsigned char)body[p])) {
    v = v * 10 + (uint64_t)(body[p] - '0');
    p++;
  }
  out = v;
  return true;
}

bool json_bool(const std::string& body, const char* key, bool& out) {
  size_t p;
  if (!find_value(body, key, p)) return false;
  const bool t = body.compare(p, 4, "true") == 0, f = body.compare(p, 5, "false") == 0;
  if (!t && !f) return false;
  const size_t end = p + (t ? 4 : 5);
  if (end < body.size() && std::isalnum((unsigned char)body[end])) return false;
  out = t;
  return true;
}

bool json_str(const std::string& body, const char* key, std::string& out) {
  size_t p;
  if (!find_value(body, key, p) || p >= body.size() || body[p] != '"') return false;
  std::string s;
  for (p++; p < body.size(); p++) {
    const char c = body[p];
    if (c == '"') {
      out = s;
      return true;
    }
    if (c == '\\') {
      if (++p >= body.size()) return false;
      switch (body[p]) {
        case '"': s += '"'; break;
        case '\\': s += '\\'; break;
        case '/': s += '/'; break;
        case 'n': s += '\n'; break;
        case 'r': s += '\r'; break;
        case 't': s += '\t'; break;
        default: return false;  // \u 등은 지원하지 않는다
      }
    } else {
      s += c;
    }
  }
  return false;
}

static bool is_5xx(int c) { return c >= 500 && c < 600; }
static bool is_id_conflict(const std::string& body) {
  std::string e;
  return json_str(body, "error", e) && e == "id_conflict";
}

StartReply decide_start(int code, const std::string& body, uint64_t total) {
  StartReply r{Step::Fail, "", 0, false};
  if (code <= 0 || is_5xx(code)) { r.step = Step::Retry; return r; }
  if (code == 401 || code == 403) { r.step = Step::Auth; return r; }
  if (code == 409) { r.step = is_id_conflict(body) ? Step::Conflict : Step::Fail; return r; }
  if (code != 200) return r;
  std::string id;
  if (!json_str(body, "upload_id", id) || id.empty()) return r;
  uint64_t off = 0;
  json_u64(body, "offset", off);
  bool done = false;
  json_bool(body, "done", done);
  r.step = Step::Advance;
  r.uploadId = id;
  r.done = done;
  r.offset = done ? total : off;
  return r;
}

Decision decide_put(int code, const std::string& body, uint64_t tried, uint32_t len) {
  (void)len;
  if (code <= 0 || is_5xx(code)) return {Step::Retry, 0};
  if (code == 200) {
    uint64_t rec;
    if (!json_u64(body, "received", rec)) return {Step::Fail, 0};
    if (rec > tried) return {Step::Advance, rec};
    if (rec < tried) return {Step::Resync, rec};
    return {Step::Fail, 0};  // 진전이 없음
  }
  if (code == 409) {
    uint64_t off;
    if (json_u64(body, "offset", off) && off != tried) return {Step::Resync, off};
    if (is_id_conflict(body)) return {Step::Conflict, 0};
    return {Step::Fail, 0};
  }
  if (code == 410) return {Step::Restart, 0};
  if (code == 401 || code == 403) return {Step::Auth, 0};
  return {Step::Fail, 0};
}

Decision decide_finish(int code, const std::string& body, uint64_t total) {
  if (code <= 0 || is_5xx(code)) return {Step::Retry, 0};
  if (code == 200) {
    bool ok = false;
    if (json_bool(body, "ok", ok) && ok) return {Step::Done, 0};
    return {Step::Fail, 0};
  }
  if (code == 409) {
    uint64_t off;
    if (json_u64(body, "offset", off) && off < total) return {Step::Resync, off};
    if (is_id_conflict(body)) return {Step::Conflict, 0};
    return {Step::Fail, 0};
  }
  if (code == 410) return {Step::Restart, 0};
  if (code == 401 || code == 403) return {Step::Auth, 0};
  return {Step::Fail, 0};
}
