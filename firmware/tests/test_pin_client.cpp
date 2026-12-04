#include "check.h"
#include "../recorder/src/hal/tls_client.h"

static size_t secret(WiFiClientSecure& c) {
  const std::string request = "Authorization: Bearer secret\r\n\r\nrecording";
  return c.write((const uint8_t*)request.data(), request.size());
}
int main() {
  const uint8_t bundle[] = {1};
  TlsClient c(std::string(64, '0'), bundle, sizeof(bundle));
  WiFiClientSecure& http = c;
  CHECK(c.insecure && !c.bundle);
  CHECK_EQ(secret(http), 0u);
  CHECK(http.connect("pc", 8443, 8000));
  CHECK(secret(http) > 0);
  http.stop();
  c.sent.clear();
  c.digest[0] = 1;  // A substituted certificate after reconnect must block token/body.
  CHECK(!http.connect("pc", 8443, 8000));
  CHECK_EQ(c.pinFailure(), PinFailure::Mismatch);
  CHECK_EQ(secret(http), 0u);
  CHECK(c.sent.empty());
  CHECK(!c.live);
  CHECK(!http.connect(IPAddress{}, 8443));
  CHECK_EQ(http.write((uint8_t)'x'), 0u);
  c.digest[0] = 0;
  CHECK(http.connect(IPAddress{}, 8443, 8000));
  http.stop();
  CHECK_EQ(secret(http), 0u);
  c.peer = false;
  CHECK(!http.connect("pc", 8443));
  CHECK_EQ(c.pinFailure(), PinFailure::MissingCertificate);
  c.peer = true;
  CHECK(http.connect("pc", 8443, 8000));
  c.handshake = false;
  CHECK(!http.connect("pc", 8443, 8000));
  CHECK_EQ(secret(http), 0u); // A failed reconnect must clear the old authorization gate.
  const std::string digestHex = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
  TlsClient nonzero(digestHex, bundle, sizeof(bundle));
  for (int i = 0; i < 32; ++i) nonzero.digest[i] = (uint8_t)i;
  CHECK(nonzero.connect("pc", 8443));
  for (int i = 0; i < 32; ++i) {
    nonzero.digest[i] ^= 1;
    CHECK(!nonzero.connect("pc", 8443, 8000));
    CHECK_EQ(secret(nonzero), 0u);
    nonzero.digest[i] ^= 1;
  }
  TlsClient bad("malformed", bundle, sizeof(bundle));
  CHECK(!bad.connect("pc", 8443, 8000));
  CHECK_EQ(bad.handshakes, 0);
  CHECK_EQ(secret(bad), 0u);
  TlsClient ca("", bundle, sizeof(bundle));
  CHECK(ca.bundle && !ca.insecure);
  CHECK(ca.connect("pc", 443, 8000));
  CHECK(secret(ca) > 0);
  TlsClient failed(std::string(64, '0'), bundle, sizeof(bundle));
  failed.handshake = false;
  CHECK(!failed.connect("pc", 8443, 8000));
  CHECK_EQ(secret(failed), 0u);
  return g_failures ? 1 : 0;
}
