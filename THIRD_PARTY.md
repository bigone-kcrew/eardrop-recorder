# 제3자 구성 요소와 라이선스 (Third-party notices)

eardrop 자체 코드는 MIT 라이선스입니다(`LICENSE`). 이 문서는 eardrop에 **들어 있거나**(소스에 포함), **빌드할 때 링크되거나**, **실행할 때 설치·다운로드되는** 제3자 구성 요소를 정리합니다.

- 확인 날짜: 2026-12-04. "확인 근거"는 실제로 읽은 파일·페이지입니다.
- **미확인**으로 표시한 항목은 확인하지 못한 것입니다. 법률 자문이 아닙니다.
- 펌웨어 바이너리(`firmware-vX.Y.Z`)나 eardrop-pc 압축본(`pc-vX.Y.Z`)을 배포할 때는 이 파일과 `LICENSE`를 함께 넣습니다.

## 1. 펌웨어 소스에 포함된 것 (`firmware/`)

| 구성 요소 | 위치 | 라이선스 | 확인 근거 | 비고 |
|---|---|---|---|---|
| Waveshare e-paper 드라이버 (`EPD_1in54g.*`, `DEV_Config.*`, `Debug.h`) | `firmware/recorder/src/vendor/` | 파일 머리말: MIT 형식 허가문(저작권자 표기 없음, "Waveshare team"). 원 저장소 `LICENSE`: Apache-2.0 | 파일 머리말; https://github.com/waveshareteam/ESP32-S3-ePaper-1.54G (GitHub API `license: Apache-2.0`, `LICENSE` 파일), `Example/Arduino_3.2.0/examples/08_E_paper_test/` | 원본과 비교해 줄바꿈 외 차이 없음(수정 없음). 머리말 유지. 저장소 라이선스와 파일 머리말이 다르므로 둘 다 지킨다(머리말 유지 + Apache-2.0 사본을 부록 B로 제공) |
| Espressif ES8311 코덱 드라이버 (`es8311.*`, `es8311_reg.h`) | `firmware/recorder/src/vendor/` | Apache-2.0 (`SPDX-FileCopyrightText: 2015-2022 Espressif Systems (Shanghai) CO LTD`) | 파일의 SPDX 머리말; 위 Waveshare 저장소 `Example/Arduino_3.2.0/examples/07_Audio_out/` | 원본과 비교해 수정 없음. 라이선스 사본: 부록 B |
| 한글 비트맵 글꼴 (`core/font_ko.h`) | `firmware/recorder/src/core/font_ko.h` | SIL Open Font License 1.1 | `tools/make_font.py`(원본 글꼴 = `NotoSansCJK-Bold.ttc` 의 index 1 = "Noto Sans CJK KR Bold", 버전 2.004); 글꼴 파일 name 테이블의 저작권·라이선스 문자열; https://github.com/notofonts/noto-cjk `Sans/LICENSE` | Noto Sans CJK KR Bold 에서 화면에 쓰는 글자만 골라 1비트 비트맵으로 바꾼 **파생 글꼴 데이터**입니다. 이 데이터는 eardrop의 MIT가 아니라 **OFL 1.1** 을 따릅니다. 저작권: © 2014-2021 Adobe (http://www.adobe.com/). "Noto"는 Google Inc.의 상표입니다. 고지와 전문: 부록 A |
| 보드 핀 배치·전원 유지(BAT_Control) 처리 | `firmware/recorder/src/hal/hw.h`, `hal/power_hal.cpp` | 사실(하드웨어 정보) | https://docs.waveshare.com/ESP32-S3-ePaper-1.54G (Peripheral Quick Reference, GPIO Allocation: EPD·I2S·PA_EN=GPIO42·PA_CTRL=GPIO46·SD·I2C·BOOT=GPIO0·BAT_KEY=GPIO18·BAT_Control=GPIO17·BAT_ADC=GPIO4, `VBAT = VADC × 2`); 위 Waveshare 저장소 `Example/Arduino_3.2.0/examples/02_I2C_PCF85063/user_config.h`·`board_power_bsp.cpp`(GPIO17 HIGH = 배터리 전원 유지), `07_Audio_out`, `04_SD_Card`, `01_ADC_Test` | 코드는 옮기지 않고 핀 번호와 동작만 따랐습니다. 잠자기 중 핀 유지는 ESP-IDF의 `gpio_hold_en`/`gpio_deep_sleep_hold_en` 일반 사용법입니다. 초록 LED(GPIO3)는 Waveshare 문서에 확장 헤더 핀으로만 나와 있고, LED 연결은 실제 보드에서 확인한 값입니다(`docs/FIELD_CHECKLIST.md`) |
| 배터리 전압→잔량 표, 버튼 시간 값 | `firmware/recorder/src/core/policy.cpp`, `core/gesture.*` | eardrop 설정값 | 리튬이온 단일 셀(만충 약 4.2 V, 방전 종지 약 3.0~3.3 V)의 일반적인 방전 곡선(일반 지식); 버튼 시간은 eardrop UI 설계값 | 특정 배터리 데이터시트로 보정한 표가 아닙니다(**미확인**). 실제 잔량과 차이가 날 수 있습니다 |

`tools/make_font.py`, `tools/mockup.py` 는 실행하는 컴퓨터에 설치된 Noto Sans CJK 글꼴(OFL 1.1)을 읽습니다. 글꼴 파일 자체는 저장소에 넣지 않습니다.

## 2. 펌웨어 빌드 때 링크되는 것 (저장소에 소스 없음)

| 구성 요소 | 라이선스 | 확인 근거 | 비고 |
|---|---|---|---|
| ArduinoJson 7.x (Benoit Blanchon) | MIT (Copyright © 2014-2026, Benoit BLANCHON) | https://github.com/bblanchon/ArduinoJson `LICENSE.txt`, GitHub API `MIT` | `arduino-cli lib install ArduinoJson` 로 설치. 헤더 전용 라이브러리라 펌웨어 바이너리에 들어갑니다 |
| ESP32 Arduino core `esp32:esp32@3.2.0` (WiFi, WiFiClientSecure, HTTPClient, WebServer, DNSServer, SD_MMC, Update, ESP_I2S, Wire 등) | LGPL-2.1 | https://github.com/espressif/arduino-esp32 (GitHub API `LGPL-2.1`) | 이 저장소에는 코어 소스를 넣지 않고 **재배포하지 않습니다**. 빌드할 때 링크되어 펌웨어 바이너리 안에 들어갑니다. 바이너리를 배포할 때는 LGPL-2.1 조건(사용한 코어 버전 명시, 사용자가 코어를 바꿔 다시 빌드할 수 있게 함)을 지킵니다. eardrop 소스와 빌드 방법(`docs/BUILD.md`)이 모두 공개되어 있어 다시 빌드할 수 있습니다 |
| ESP-IDF (코어 안의 미리 빌드된 라이브러리: FreeRTOS, mbedTLS, 드라이버 등) | Apache-2.0 (구성 요소별로 MIT 등 섞임) | https://github.com/espressif/esp-idf (GitHub API `Apache-2.0`) | 구성 요소별 세부 라이선스는 **미확인** |
| ESP-IDF 인증서 묶음(`x509_crt_bundle`, `setCACertBundle` 로 사용) | Mozilla CA 목록 기반으로 알려져 있음 — **미확인** | — | 펌웨어 바이너리에 들어갑니다 |

## 3. eardrop-pc 실행에 쓰는 Python 패키지 (저장소에 소스 없음)

`pip install -r pc/requirements.txt` 로 설치합니다. 윈도우 압축본(`pc-vX.Y.Z`, PyInstaller)에는 아래 패키지가 **함께 들어갑니다**.
버전은 2026-12-04 PyPI 최신판 기준이며, 라이선스는 PyPI 메타데이터(`license_expression`/분류자)와 GitHub 저장소 정보로 확인했습니다.

| 패키지 | 라이선스 | 확인 근거 | 비고 |
|---|---|---|---|
| faster-whisper | MIT | PyPI 1.2.1; GitHub SYSTRAN/faster-whisper `MIT` | |
| Silero VAD 모델(`faster_whisper/assets/silero_vad_v6.onnx`, faster-whisper 안에 포함) | MIT | GitHub SYSTRAN/faster-whisper `faster_whisper/assets/`; GitHub snakers4/silero-vad `MIT` | eardrop-pc는 `vad_filter=True` 로 사용 |
| CTranslate2 | MIT | PyPI 4.9.1 `MIT`; GitHub OpenNMT/CTranslate2 `MIT` | |
| huggingface_hub | Apache-2.0 | PyPI 2.5.0 | 의존(PyPI `requires_dist`): click(BSD-3-Clause), filelock(MIT), fsspec(BSD-3-Clause), hf-xet(Apache-2.0), httpx2(BSD-3-Clause), packaging(Apache-2.0 OR BSD-2-Clause), pyyaml(MIT), tqdm(MPL-2.0 AND MIT, faster-whisper도 사용), typing-extensions(PSF-2.0). httpx2의 하위 의존(anyio, httpcore2, idna, truststore)의 라이선스는 **미확인** |
| tokenizers | Apache-2.0 | PyPI 0.23.3 분류자 | |
| onnxruntime | MIT | PyPI 1.32.0; GitHub microsoft/onnxruntime `MIT` | |
| av (PyAV) | BSD-3-Clause | PyPI 19.0.2 | **윈도우 휠에 FFmpeg 9.0.2 DLL이 함께 들어 있습니다**(아래 참고) |
| FFmpeg (PyAV 휠에 포함) | `libavcodec license: LGPL version 3 or later` (`--enable-version3`, `--enable-gpl` 없음) | `av-19.0.2-cp312-abi3-win_amd64.whl` 을 받아 `av.libs/avcodec-*.dll` 의 구성 문자열 확인 | 같은 휠에 **libx264, libx265 DLL(GPL-2.0-or-later)**, libdav1d(BSD-2), libvpx(BSD-3), libopus(BSD-3), SVT-AV1, libwebp, libvmaf, libvpl, zlib, libiconv(LGPL), MinGW 런타임(libgcc_s/libstdc++/libwinpthread) 등이 들어 있습니다. 각 라이브러리의 정확한 라이선스·소스 제공 조건은 **미확인**. **PyAV(av) 공식 윈도우 휠에는 GPL 라이선스의 libx264/libx265 DLL이 들어 있고 avcodec이 이를 직접 링크한다. 이 휠로 만든 exe를 배포하면 GPL 조건이 붙으므로 exe 배포 전에 결정이 필요하다(소스 배포에는 해당 없음).** |
| cryptography | Apache-2.0 OR BSD-3-Clause | PyPI 51.0.1 | 의존: cffi(MIT-0), pycparser(BSD-3-Clause). 윈도우 휠에 OpenSSL(Apache-2.0)이 정적으로 들어 있는 것으로 알려져 있음(**미확인**) |
| certifi | MPL-2.0 | PyPI 2026.11.20 | 수정하지 않고 그대로 포함 |
| Python 런타임 (PyInstaller 압축본에 포함) | PSF-2.0 | python.org 라이선스(일반 지식, 이번에 원문 재확인 안 함 — **미확인**) | |
| PyInstaller (빌드 도구, 부트로더가 exe에 들어감) | GPL-2.0-or-later + 부트로더 예외 | PyPI 6.22.3 | 예외 조항으로 exe 배포는 GPL을 따르지 않아도 됨 |

빌드 도구(배포하지 않음):

| 패키지 | 라이선스 | 확인 근거 | 비고 |
|---|---|---|---|
| Pillow | MIT-CMU (HPND 계열의 허가형 라이선스) | PyPI 13.0.0 `license_expression: MIT-CMU` (`LICENSE` 원문은 **미확인**) | `tools/make_font.py`(글꼴 비트맵)와 `tools/mockup.py`(화면 시안)가 쓰는 빌드·개발용 도구입니다. 압축본·펌웨어에 들어가지 않고 재배포하지 않습니다. `tools/make_icon.py`는 표준 라이브러리만 씁니다 |

선택 설치(`pc/requirements-diar.txt`, 압축본에는 들어가지 않음):

| 패키지 | 라이선스 | 확인 근거 |
|---|---|---|
| torch (CPU 휠) | BSD-3-Clause 계열 (PyPI `license_expression`: Apache-2.0 AND Apache-2.0 WITH LLVM-exception AND BSD-2-Clause AND BSD-3-Clause AND BSL-1.0 AND ISC AND MIT AND Zlib) | PyPI 2.15.0 |
| transformers (main 압축본) | Apache-2.0 | PyPI 5.26.0 |
| numpy | BSD-3-Clause (AND 0BSD AND MIT AND Zlib AND CC0-1.0) | PyPI 2.5.5 |

## 4. 실행할 때 내려받는 모델 (저장소·압축본에 들어가지 않음)

eardrop-pc는 사용자가 고른 모델을 처음 쓸 때 Hugging Face에서 내려받습니다. eardrop은 모델 파일을 **재배포하지 않습니다**.

| 모델 저장소 | 라이선스 | 확인 근거 |
|---|---|---|
| `Systran/faster-whisper-tiny`, `-base`, `-small`, `-medium`, `-large-v3` | MIT | Hugging Face API 태그 `license:mit` |
| `dropbox-dash/faster-whisper-large-v3-turbo` | MIT | Hugging Face API 태그 `license:mit` |
| (원본) `openai/whisper-large-v3` | Apache-2.0 | Hugging Face API 태그 `license:apache-2.0`. 위 변환본들의 원본 가중치 라이선스와 변환본 표기가 다를 수 있음 — 참고 |
| `nvidia/Nemotron-3-Diarization` (선택) | OpenMDW-1.1 | Hugging Face API 태그 `license:openmdw-1.1`, 모델 카드 `license: openmdw-1.1`. 조건은 사용자가 모델 카드에서 직접 확인 |

## 5. 출처 표시 (Credits)

- **Waveshare** ESP32-S3-ePaper-1.54G 공식 문서(https://docs.waveshare.com/ESP32-S3-ePaper-1.54G): 보드 핀 배치, 배터리 전압 측정(`VBAT = VADC × 2`), 전원 유지 핀.
- **Waveshare** ESP32-S3-ePaper-1.54G 공식 예제: e-paper·코덱 드라이버, 핀 배치.
- 한글 비트맵 글꼴: `tools/make_font.py` 가 Pillow(`ImageFont`/`ImageDraw`)로 Noto Sans CJK KR Bold 글자를 그려 1비트로 바꾸는 일반적인 방법을 씁니다.

---

## 부록 A. Noto Sans CJK KR — SIL Open Font License 1.1

`firmware/recorder/src/core/font_ko.h` 의 글꼴 데이터는 아래 글꼴에서 만들었습니다.

```
Noto Sans CJK KR Bold (Version 2.004)
Copyright © 2014-2021 Adobe (http://www.adobe.com/).
Noto is a trademark of Google Inc.

This Font Software is licensed under the SIL Open Font License,
Version 1.1.

This license is copied below, and is also available with a FAQ at:
http://scripts.sil.org/OFL

-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font
creation efforts of academic and linguistic communities, and to
provide a free and open framework in which fonts may be shared and
improved in partnership with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply to
any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software
components as distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to,
deleting, or substituting -- in part or in whole -- any of the
components of the Original Version, by changing formats or by porting
the Font Software to a new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed,
modify, redistribute, and sell modified and unmodified copies of the
Font Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components, in
Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the
corresponding Copyright Holder. This restriction only applies to the
primary font name as presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created using
the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.
```

## 부록 B. Apache License 2.0 (Waveshare 저장소, Espressif ES8311 드라이버)

```

                                 Apache License
                           Version 2.0, January 2004
                        http://www.apache.org/licenses/

   TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

   1. Definitions.

      "License" shall mean the terms and conditions for use, reproduction,
      and distribution as defined by Sections 1 through 9 of this document.

      "Licensor" shall mean the copyright owner or entity authorized by
      the copyright owner that is granting the License.

      "Legal Entity" shall mean the union of the acting entity and all
      other entities that control, are controlled by, or are under common
      control with that entity. For the purposes of this definition,
      "control" means (i) the power, direct or indirect, to cause the
      direction or management of such entity, whether by contract or
      otherwise, or (ii) ownership of fifty percent (50%) or more of the
      outstanding shares, or (iii) beneficial ownership of such entity.

      "You" (or "Your") shall mean an individual or Legal Entity
      exercising permissions granted by this License.

      "Source" form shall mean the preferred form for making modifications,
      including but not limited to software source code, documentation
      source, and configuration files.

      "Object" form shall mean any form resulting from mechanical
      transformation or translation of a Source form, including but
      not limited to compiled object code, generated documentation,
      and conversions to other media types.

      "Work" shall mean the work of authorship, whether in Source or
      Object form, made available under the License, as indicated by a
      copyright notice that is included in or attached to the work
      (an example is provided in the Appendix below).

      "Derivative Works" shall mean any work, whether in Source or Object
      form, that is based on (or derived from) the Work and for which the
      editorial revisions, annotations, elaborations, or other modifications
      represent, as a whole, an original work of authorship. For the purposes
      of this License, Derivative Works shall not include works that remain
      separable from, or merely link (or bind by name) to the interfaces of,
      the Work and Derivative Works thereof.

      "Contribution" shall mean any work of authorship, including
      the original version of the Work and any modifications or additions
      to that Work or Derivative Works thereof, that is intentionally
      submitted to Licensor for inclusion in the Work by the copyright owner
      or by an individual or Legal Entity authorized to submit on behalf of
      the copyright owner. For the purposes of this definition, "submitted"
      means any form of electronic, verbal, or written communication sent
      to the Licensor or its representatives, including but not limited to
      communication on electronic mailing lists, source code control systems,
      and issue tracking systems that are managed by, or on behalf of, the
      Licensor for the purpose of discussing and improving the Work, but
      excluding communication that is conspicuously marked or otherwise
      designated in writing by the copyright owner as "Not a Contribution."

      "Contributor" shall mean Licensor and any individual or Legal Entity
      on behalf of whom a Contribution has been received by Licensor and
      subsequently incorporated within the Work.

   2. Grant of Copyright License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      copyright license to reproduce, prepare Derivative Works of,
      publicly display, publicly perform, sublicense, and distribute the
      Work and such Derivative Works in Source or Object form.

   3. Grant of Patent License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      (except as stated in this section) patent license to make, have made,
      use, offer to sell, sell, import, and otherwise transfer the Work,
      where such license applies only to those patent claims licensable
      by such Contributor that are necessarily infringed by their
      Contribution(s) alone or by combination of their Contribution(s)
      with the Work to which such Contribution(s) was submitted. If You
      institute patent litigation against any entity (including a
      cross-claim or counterclaim in a lawsuit) alleging that the Work
      or a Contribution incorporated within the Work constitutes direct
      or contributory patent infringement, then any patent licenses
      granted to You under this License for that Work shall terminate
      as of the date such litigation is filed.

   4. Redistribution. You may reproduce and distribute copies of the
      Work or Derivative Works thereof in any medium, with or without
      modifications, and in Source or Object form, provided that You
      meet the following conditions:

      (a) You must give any other recipients of the Work or
          Derivative Works a copy of this License; and

      (b) You must cause any modified files to carry prominent notices
          stating that You changed the files; and

      (c) You must retain, in the Source form of any Derivative Works
          that You distribute, all copyright, patent, trademark, and
          attribution notices from the Source form of the Work,
          excluding those notices that do not pertain to any part of
          the Derivative Works; and

      (d) If the Work includes a "NOTICE" text file as part of its
          distribution, then any Derivative Works that You distribute must
          include a readable copy of the attribution notices contained
          within such NOTICE file, excluding those notices that do not
          pertain to any part of the Derivative Works, in at least one
          of the following places: within a NOTICE text file distributed
          as part of the Derivative Works; within the Source form or
          documentation, if provided along with the Derivative Works; or,
          within a display generated by the Derivative Works, if and
          wherever such third-party notices normally appear. The contents
          of the NOTICE file are for informational purposes only and
          do not modify the License. You may add Your own attribution
          notices within Derivative Works that You distribute, alongside
          or as an addendum to the NOTICE text from the Work, provided
          that such additional attribution notices cannot be construed
          as modifying the License.

      You may add Your own copyright statement to Your modifications and
      may provide additional or different license terms and conditions
      for use, reproduction, or distribution of Your modifications, or
      for any such Derivative Works as a whole, provided Your use,
      reproduction, and distribution of the Work otherwise complies with
      the conditions stated in this License.

   5. Submission of Contributions. Unless You explicitly state otherwise,
      any Contribution intentionally submitted for inclusion in the Work
      by You to the Licensor shall be under the terms and conditions of
      this License, without any additional terms or conditions.
      Notwithstanding the above, nothing herein shall supersede or modify
      the terms of any separate license agreement you may have executed
      with Licensor regarding such Contributions.

   6. Trademarks. This License does not grant permission to use the trade
      names, trademarks, service marks, or product names of the Licensor,
      except as required for reasonable and customary use in describing the
      origin of the Work and reproducing the content of the NOTICE file.

   7. Disclaimer of Warranty. Unless required by applicable law or
      agreed to in writing, Licensor provides the Work (and each
      Contributor provides its Contributions) on an "AS IS" BASIS,
      WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
      implied, including, without limitation, any warranties or conditions
      of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
      PARTICULAR PURPOSE. You are solely responsible for determining the
      appropriateness of using or redistributing the Work and assume any
      risks associated with Your exercise of permissions under this License.

   8. Limitation of Liability. In no event and under no legal theory,
      whether in tort (including negligence), contract, or otherwise,
      unless required by applicable law (such as deliberate and grossly
      negligent acts) or agreed to in writing, shall any Contributor be
      liable to You for damages, including any direct, indirect, special,
      incidental, or consequential damages of any character arising as a
      result of this License or out of the use or inability to use the
      Work (including but not limited to damages for loss of goodwill,
      work stoppage, computer failure or malfunction, or any and all
      other commercial damages or losses), even if such Contributor
      has been advised of the possibility of such damages.

   9. Accepting Warranty or Additional Liability. While redistributing
      the Work or Derivative Works thereof, You may choose to offer,
      and charge a fee for, acceptance of support, warranty, indemnity,
      or other liability obligations and/or rights consistent with this
      License. However, in accepting such obligations, You may act only
      on Your own behalf and on Your sole responsibility, not on behalf
      of any other Contributor, and only if You agree to indemnify,
      defend, and hold each Contributor harmless for any liability
      incurred by, or claims asserted against, such Contributor by reason
      of your accepting any such warranty or additional liability.

   END OF TERMS AND CONDITIONS

   APPENDIX: How to apply the Apache License to your work.

      To apply the Apache License to your work, attach the following
      boilerplate notice, with the fields enclosed by brackets "[]"
      replaced with your own identifying information. (Don't include
      the brackets!)  The text should be enclosed in the appropriate
      comment syntax for the file format. We also recommend that a
      file or class name and description of purpose be included on the
      same "printed page" as the copyright notice for easier
      identification within third-party archives.

   Copyright [yyyy] [name of copyright owner]

   Licensed under the Apache License, Version 2.0 (the "License");
   you may not use this file except in compliance with the License.
   You may obtain a copy of the License at

       http://www.apache.org/licenses/LICENSE-2.0

   Unless required by applicable law or agreed to in writing, software
   distributed under the License is distributed on an "AS IS" BASIS,
   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
   See the License for the specific language governing permissions and
   limitations under the License.
```
