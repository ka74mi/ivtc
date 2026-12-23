mod args;
mod dump;
mod input;
mod run;
mod score;

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "\
使い方:
  ivtc-cli dump --width <幅> --height <高さ> --field-order <tff|bff> [--coring <0-255>]
  ivtc-cli run  --width <幅> --height <高さ> --field-order <tff|bff> [--trace <パス>] [--times <パス>] [--zones on|off]
  ivtc-cli score --width <幅> --height <高さ> --trace <パス> [--same-threshold <値>] [--list <パス>]

dump は標準入力から NV12 の raw フレームを読み、フレームごとの特徴量を CSV で標準出力へ書き出す。
run は標準入力から NV12 の raw フレームを読み、IVTC 後の NV12 を標準出力へ書き出す。
--trace は判定のトレース、--times は出力フレームの時刻 (100 ns 単位) の書き出し先。
--zones off は、テロップとロゴの領域を判定から除外しない (解析用。既定は on)。
score は標準入力から 3:2 テレシネ前の 24p 映像を gray の raw フレームで読み、
run のトレースを採点する。--list は問題があったフレームの CSV の書き出し先。

例:
  ffmpeg -ss <開始> -t <長さ> -i in.ts -an -fps_mode passthrough -pix_fmt nv12 -f rawvideo - \\
    | ivtc-cli dump --width 1440 --height 1080 --field-order tff > out.csv
  ffmpeg -i in.ts -an -fps_mode passthrough -pix_fmt nv12 -f rawvideo - \\
    | ivtc-cli run --width 1440 --height 1080 --field-order tff --trace trace.log > out.nv12";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.split_first() {
        Some((command, rest)) if command == "dump" => run_dump(rest),
        Some((command, rest)) if command == "run" => run_ivtc(rest),
        Some((command, rest)) if command == "score" => run_score(rest),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run_dump(args: &[String]) -> ExitCode {
    let config = match args::parse(args) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("ivtc-cli: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut writer = BufWriter::new(stdout.lock());
    let result = dump::run(stdin.lock(), &mut writer, &config).and_then(|frames| {
        writer
            .flush()
            .map(|()| frames)
            .map_err(|e| format!("出力に失敗しました: {e}"))
    });

    match result {
        Ok(frames) => {
            eprintln!("ivtc-cli: {frames} フレームを処理しました");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("ivtc-cli: {message}");
            ExitCode::FAILURE
        }
    }
}

fn create(path: Option<&Path>) -> Result<Option<BufWriter<File>>, String> {
    path.map(|path| {
        File::create(path)
            .map(BufWriter::new)
            .map_err(|e| format!("{} を作成できません: {e}", path.display()))
    })
    .transpose()
}

fn execute(config: &args::RunConfig) -> Result<run::Summary, String> {
    let mut trace = create(config.trace.as_deref())?;
    let mut times = create(config.times.as_deref())?;

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut video = BufWriter::new(stdout.lock());
    let summary = run::run(
        stdin.lock(),
        &mut video,
        trace.as_mut().map(|w| w as &mut dyn Write),
        times.as_mut().map(|w| w as &mut dyn Write),
        config,
    )?;

    let flush_error = |e: io::Error| format!("出力に失敗しました: {e}");
    video.flush().map_err(flush_error)?;
    if let Some(mut trace) = trace {
        trace.flush().map_err(flush_error)?;
    }
    if let Some(mut times) = times {
        times.flush().map_err(flush_error)?;
    }
    Ok(summary)
}

fn run_ivtc(args: &[String]) -> ExitCode {
    let config = match args::parse_run(args) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("ivtc-cli: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    match execute(&config) {
        Ok(run::Summary { input, output }) => {
            eprintln!("ivtc-cli: {input} フレームを処理し、{output} フレームを出力しました");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("ivtc-cli: {message}");
            ExitCode::FAILURE
        }
    }
}

fn score_trace(config: &args::ScoreConfig) -> Result<(), String> {
    let trace = std::fs::read_to_string(&config.trace)
        .map_err(|e| format!("{} を読み込めません: {e}", config.trace.display()))?;
    let choices = score::parse_trace(&trace)?;
    let sources = score::read_sources(
        io::stdin().lock(),
        config.width,
        config.height,
        config.threshold,
    )
    .map_err(|e| format!("入力の読み込みに失敗しました: {e}"))?;
    let report = score::score(&sources.pictures, &choices)?;

    if let Some(path) = config.list.as_deref() {
        std::fs::write(path, report.list())
            .map_err(|e| format!("{} に書き込めません: {e}", path.display()))?;
    }

    println!(
        "frames={} max_frames={}",
        choices.len(),
        score::telecined_frames(sources.pictures.len())
    );
    println!(
        "sources={} pictures={}",
        sources.pictures.len(),
        sources.pictures.last().map_or(0, |p| p + 1)
    );
    println!(
        "combed={} excess={} short={} lost={}",
        report.combed(),
        report.excess(),
        report.short(),
        report.lost()
    );
    println!(
        "difference <1,<2,<4,<8,<16,>=16: {}",
        sources.histogram.map(|n| n.to_string()).join(",")
    );
    Ok(())
}

fn run_score(args: &[String]) -> ExitCode {
    let config = match args::parse_score(args) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("ivtc-cli: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    match score_trace(&config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("ivtc-cli: {message}");
            ExitCode::FAILURE
        }
    }
}
