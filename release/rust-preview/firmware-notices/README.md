# Firmware dependency notices

The notice directory supplements the ESP-IDF, Rust runtime and Cargo notices
included by the firmware build. The source reference for each additional copy is
in its directory. The Cargo manifest also lists host build dependencies.
`build-time` expands the timestamp at compile time and `fs_at` is used by
`remove_dir_all` on the build host.
