#!/usr/bin/env python3
"""기기 코드(src/hal, src/app) 구문 점검: Arduino/ESP-IDF 헤더를 직접 만든 모형으로 대신해 g++ -fsyntax-only 로 확인한다.
실제 코어와 시그니처가 같은지는 확인하지 못한다(진짜 컴파일은 arduino-cli). 사용: python3 -I tools/syntax_check.py"""
import glob, os, subprocess, sys, tempfile

STUBS = {
"Arduino.h": '''#pragma once
#include <cmath>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <string>
#define HIGH 1
#define LOW 0
#define INPUT 0
#define OUTPUT 1
#define INPUT_PULLUP 2
#define RTC_DATA_ATTR
void pinMode(int, int); void digitalWrite(int, int); int digitalRead(int);
uint32_t millis(); void delay(uint32_t); uint32_t analogReadMilliVolts(int);
void setCpuFrequencyMhz(int);
void configTzTime(const char*, const char*, const char* = nullptr); bool getLocalTime(struct tm*, uint32_t = 5000);
class String {
 public:
  String(); String(const char*); String(int);
  const char* c_str() const; unsigned length() const; String substring(int) const; bool startsWith(const char*) const; int toInt() const;
  String& operator+=(char); String operator+(const char*) const; bool operator==(const char*) const;
};
class Stream { public: virtual ~Stream() {} };
class HardwareSerial : public Stream {
 public:
  void begin(int); void println(const char*); void println(const String&); void print(const char*); void flush(); int available(); int read();
  size_t write(uint8_t); int printf(const char*, ...) __attribute__((format(printf, 2, 3))); explicit operator bool() const;
};
extern HardwareSerial Serial;
struct EspClass { uint64_t getEfuseMac(); void restart(); };
extern EspClass ESP;
#include <Wire.h>
''',
"Wire.h": '''#pragma once
#include <cstdint>
class TwoWire { public: bool begin(int, int); void beginTransmission(uint8_t); int write(uint8_t); int endTransmission(bool = true); int requestFrom(int, int); int read(); };
extern TwoWire Wire;
''',
"SD_MMC.h": '''#pragma once
#include <Arduino.h>
#define FILE_READ "r"
#define FILE_WRITE "w"
#define FILE_APPEND "a"
class File : public Stream {
 public:
  File(); explicit operator bool() const;
  size_t read(uint8_t*, size_t); int read(); size_t write(const uint8_t*, size_t); size_t print(const char*); size_t println(const char*); size_t printf(const char*, ...);
  bool seek(uint32_t); size_t position() const; void flush(); void close(); size_t size() const; int available(); bool isDirectory() const;
  File openNextFile(); const char* path() const;
};
class SDMMCFS {
 public:
  bool setPins(int, int, int); bool begin(const char*, bool); void end(); bool exists(const char*); bool mkdir(const char*); bool remove(const char*); bool rename(const char*, const char*);
  File open(const char*, const char* = FILE_READ); uint64_t totalBytes(); uint64_t usedBytes();
};
extern SDMMCFS SD_MMC;
''',
"ESP_I2S.h": '''#pragma once
#include <cstddef>
#include <cstdint>
#define I2S_MODE_STD 0
#define I2S_DATA_BIT_WIDTH_16BIT 16
#define I2S_SLOT_MODE_MONO 1
#define I2S_STD_SLOT_LEFT 1
class I2SClass { public: bool setPins(int, int, int, int, int); bool begin(int, uint32_t, int, int, int); void end(); size_t readBytes(char*, size_t); size_t write(const uint8_t*, size_t); };
''',
"esp_types.h": "#pragma once\n", "esp_heap_caps.h": "#pragma once\n",
"esp_random.h": "#pragma once\n#include <cstdint>\nuint32_t esp_random();\n",
"esp_err.h": "#pragma once\ntypedef int esp_err_t;\n#define ESP_OK 0\n",
"driver/i2c.h": "#pragma once\ntypedef int i2c_port_t;\n#define I2C_NUM_0 0\n",
"driver/gpio.h": "#pragma once\ntypedef int gpio_num_t;\n#define GPIO_FLOATING 0\nvoid gpio_hold_en(gpio_num_t); void gpio_hold_dis(gpio_num_t); void gpio_deep_sleep_hold_en(); void gpio_deep_sleep_hold_dis(); void gpio_set_pull_mode(gpio_num_t, int);\n",
"driver/rtc_io.h": "#pragma once\n#include \"gpio.h\"\nvoid rtc_gpio_pullup_en(gpio_num_t); void rtc_gpio_pulldown_dis(gpio_num_t);\n",
"esp_sleep.h": "#pragma once\n#include <cstdint>\ntypedef int esp_sleep_wakeup_cause_t;\n#define ESP_SLEEP_WAKEUP_EXT1 3\n#define ESP_SLEEP_WAKEUP_TIMER 4\n#define ESP_EXT1_WAKEUP_ANY_LOW 0\nesp_sleep_wakeup_cause_t esp_sleep_get_wakeup_cause(); uint64_t esp_sleep_get_ext1_wakeup_status();\nvoid esp_sleep_enable_ext1_wakeup(uint64_t, int); void esp_sleep_enable_timer_wakeup(uint64_t); void esp_deep_sleep_start();\n",
"freertos/FreeRTOS.h": "#pragma once\n#include <cstddef>\n#include <cstdint>\ntypedef int BaseType_t;\ntypedef void* TaskHandle_t;\n#define pdTRUE 1\n#define pdFALSE 0\n#define pdPASS 1\n#define pdMS_TO_TICKS(x) (x)\ntypedef int portMUX_TYPE;\n#define portMUX_INITIALIZER_UNLOCKED 0\n#define portENTER_CRITICAL(m) (void)(m)\n#define portEXIT_CRITICAL(m) (void)(m)\n#define MALLOC_CAP_SPIRAM 1\n",
"freertos/task.h": "#pragma once\n#include \"FreeRTOS.h\"\nBaseType_t xTaskCreatePinnedToCore(void (*)(void*), const char*, uint32_t, void*, int, TaskHandle_t*, int);\nvoid vTaskDelete(TaskHandle_t); void vTaskDelay(uint32_t);\n",
"freertos/ringbuf.h": "#pragma once\n#include \"FreeRTOS.h\"\ntypedef void* RingbufHandle_t;\n#define RINGBUF_TYPE_BYTEBUF 2\nRingbufHandle_t xRingbufferCreateWithCaps(size_t, int, int); void vRingbufferDeleteWithCaps(RingbufHandle_t);\nBaseType_t xRingbufferSend(RingbufHandle_t, const void*, size_t, uint32_t); void* xRingbufferReceiveUpTo(RingbufHandle_t, size_t*, uint32_t, size_t);\nvoid vRingbufferReturnItem(RingbufHandle_t, void*); size_t xRingbufferGetCurFreeSize(RingbufHandle_t);\n",
"freertos/timers.h": "#pragma once\n#include \"FreeRTOS.h\"\ntypedef void* TimerHandle_t;\nTimerHandle_t xTimerCreate(const char*, uint32_t, int, void*, void (*)(TimerHandle_t)); BaseType_t xTimerStart(TimerHandle_t, uint32_t); BaseType_t xTimerStop(TimerHandle_t, uint32_t); BaseType_t xTimerChangePeriod(TimerHandle_t, uint32_t, uint32_t); BaseType_t xTimerIsTimerActive(TimerHandle_t);\n",
"ArduinoJson.h": '''#pragma once
#include <Arduino.h>
struct DeserializationError { const char* c_str() const; explicit operator bool() const; };
class JsonObject; class JsonArray;
class JsonVariant {
 public:
  JsonVariant operator[](const char*) const; template <class T> T as() const; template <class T> JsonVariant& operator=(const T&);
  int operator|(int) const; uint64_t operator|(uint64_t) const; bool operator|(bool) const; const char* operator|(const char*) const;
};
class JsonObject : public JsonVariant {};
class JsonArray { public: struct It { JsonObject operator*() const; It& operator++(); bool operator!=(const It&) const; }; It begin() const; It end() const; };
template <> JsonArray JsonVariant::as<JsonArray>() const;
class JsonDocument : public JsonVariant {};
template <class T> DeserializationError deserializeJson(JsonDocument&, T&);
template <class T> DeserializationError deserializeJson(JsonDocument&, const T&);
void serializeJson(const JsonDocument&, String&);
''',
"WiFi.h": '''#pragma once
#include <Arduino.h>
#define WIFI_STA 1
#define WIFI_AP 2
#define WIFI_OFF 0
#define WL_CONNECTED 3
typedef enum { WIFI_AUTH_OPEN = 0, WIFI_AUTH_WEP, WIFI_AUTH_WPA_PSK, WIFI_AUTH_WPA2_PSK } wifi_auth_mode_t;
struct IPAddress { String toString() const; };
struct WiFiClass { void mode(int); void setSleep(bool); void begin(const char*, const char*); int status(); void disconnect(bool = false, bool = false);
  bool softAP(const char*, const char*); IPAddress softAPIP(); bool softAPdisconnect(bool = false);
  int16_t scanNetworks(bool = false, bool = false); String SSID(uint8_t); int32_t RSSI(uint8_t); wifi_auth_mode_t encryptionType(uint8_t); void scanDelete(); };
extern WiFiClass WiFi;
class WiFiClient : public Stream { public:
  virtual int connect(const char*, uint16_t); virtual int connect(const char*, uint16_t, int32_t);
  virtual int connect(IPAddress, uint16_t); virtual int connect(IPAddress, uint16_t, int32_t);
  virtual void stop(); virtual size_t write(uint8_t); virtual size_t write(const uint8_t*, size_t);
};
''',
"esp_system.h": "#pragma once\n[[noreturn]] void esp_restart();\n",
"Update.h": '''#pragma once
#include <Arduino.h>
#define UPDATE_SIZE_UNKNOWN 0xFFFFFFFF
class UpdateClass { public: bool begin(size_t); size_t writeStream(Stream&); size_t write(uint8_t*, size_t); void abort(); bool end(bool = false); const char* errorString(); };
extern UpdateClass Update;
''',
"WiFiClientSecure.h": "#pragma once\n#include \"WiFi.h\"\nclass WiFiClientSecure : public WiFiClient { public: void setCACertBundle(const uint8_t*, size_t); void setInsecure(); bool getFingerprintSHA256(uint8_t[32]); int lastError(char*, size_t); };\n",
"HTTPClient.h": '''#pragma once
#include "WiFiClientSecure.h"
class HTTPClient {
 public:
  bool begin(WiFiClient&, const char*); void setTimeout(uint32_t); void addHeader(const char*, const String&); void collectHeaders(const char**, size_t);
  int sendRequest(const char*); int sendRequest(const char*, uint8_t*, size_t); int sendRequest(const char*, Stream*, size_t);
  String getString(); String header(const char*); void end();
};
''',
"DNSServer.h": '''#pragma once
#include <Arduino.h>
#include <WiFi.h>
class DNSServer { public: DNSServer(); bool start(uint16_t, const char*, const IPAddress&); void processNextRequest(); void stop(); };
''',
"WebServer.h": '''#pragma once
#include <functional>
#include <Arduino.h>
enum HTTPMethod { HTTP_GET, HTTP_POST };
enum HTTPUploadStatus { UPLOAD_FILE_START, UPLOAD_FILE_WRITE, UPLOAD_FILE_END, UPLOAD_FILE_ABORTED };
struct HTTPUpload { HTTPUploadStatus status; uint8_t* buf; size_t currentSize; size_t totalSize; };
class WebServer {
 public:
  WebServer(int); void on(const char*, HTTPMethod, std::function<void()>); void on(const char*, HTTPMethod, std::function<void()>, std::function<void()>); HTTPUpload& upload(); template <class T> size_t streamFile(T&, const char*); void onNotFound(std::function<void()>); void begin(); void stop(); void handleClient();
  String arg(const char*) const; String arg(int) const; String argName(int) const; int args() const; void sendHeader(const char*, const char*); bool hasArg(const char*) const; void send(int, const char*, const char*);
};
''',
}

def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    d = tempfile.mkdtemp()
    for name, body in STUBS.items():
        p = os.path.join(d, name)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        open(p, "w").write(body)
    src = os.path.join(root, "firmware", "recorder", "src")
    files = sorted(glob.glob(os.path.join(src, "hal", "*.cpp")) + glob.glob(os.path.join(src, "app", "*.cpp")))
    bad = 0
    for f in files:
        r = subprocess.run(["g++", "-std=c++17", "-fsyntax-only", "-Wall", "-Wextra", "-Wno-macro-redefined", "-I" + d, f], capture_output=True, text=True)
        errs = [l for l in r.stderr.splitlines() if "error" in l]
        print(("FAIL " if errs else "ok   ") + os.path.relpath(f, src))
        for l in errs[:6]:
            print("   ", l)
        bad += bool(errs)
    sys.exit(1 if bad else 0)

main()
