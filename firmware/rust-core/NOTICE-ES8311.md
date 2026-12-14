# ES8311 codec register sequence

`src/es8311.rs` is derived from `firmware/recorder/src/vendor/es8311.cpp`,
which carries `SPDX-FileCopyrightText: 2015-2022 Espressif Systems (Shanghai)
CO LTD` and `SPDX-License-Identifier: Apache-2.0`. The original file is also
available as [Waveshare ESP32-S3-ePaper-1.54G example ES8311 driver](https://github.com/waveshareteam/ESP32-S3-ePaper-1.54G/blob/main/Example/Arduino_3.2.0/examples/07_Audio_out/es8311.cpp).

The Rust version is a modified, partial translation for the recorder's 16-bit
analog microphone mode at 16, 32, or 48 kHz. It injects I/O, rejects unsupported
rates before I/O, and stops on every I/O error. The Apache-2.0 license text is
included in `LICENSE-ES8311-Apache-2.0`. Other repository components retain
their own stated licenses.
