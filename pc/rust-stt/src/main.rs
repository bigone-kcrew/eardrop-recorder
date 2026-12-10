use std::path::Path;
fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(2..=3).contains(&args.len()) {
        eprintln!("사용법: eardrop-whisper-experiment <GGML 모델> <음성 파일> [언어 코드]");
        std::process::exit(2);
    }
    let language = args.get(2).and_then(|s| s.to_str()).unwrap_or("ko");
    match eardrop_whisper_experiment::transcribe(
        Path::new(&args[0]),
        Path::new(&args[1]),
        language,
        4,
    ) {
        Ok(segments) => {
            for segment in segments {
                println!("[{:.2}–{:.2}] {}", segment.start, segment.end, segment.text)
            }
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
