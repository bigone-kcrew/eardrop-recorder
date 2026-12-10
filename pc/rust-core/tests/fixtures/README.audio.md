# Synthetic AAC fixture

`synthetic-sine-aac.m4a` contains a generated 440 Hz sine wave, not speech or a recording. It was generated with FFmpeg:

```sh
ffmpeg -f lavfi -i 'sine=frequency=440:sample_rate=48000:duration=1' -ac 2 -c:a aac -b:a 96k -map_metadata -1 synthetic-sine-aac.m4a
```
