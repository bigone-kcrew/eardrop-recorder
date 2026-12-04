// 음성 녹음기 펌웨어. 개요: README.md, 빌드: docs/BUILD.md
#include "src/app/app.h"

void setup() { app::begin(); }

void loop() {
  app::tick();
  delay(5);
}
