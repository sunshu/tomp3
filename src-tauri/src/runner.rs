//! Runs the ffmpeg process. Independent of Tauri so it can be exercised by tests.

use crate::ffmpeg::{self, ProbeInfo};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

pub fn ffmpeg_path() -> PathBuf {
    if let Some(p) = std::env::var_os("TOMP3_FFMPEG") {
        return p.into();
    }
    let name = format!("tomp3-ffmpeg{}", std::env::consts::EXE_SUFFIX);
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        let candidate = dir.join(&name);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX))
}

fn ffmpeg_command() -> Command {
    let mut cmd = Command::new(ffmpeg_path());
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn spawn_error(e: std::io::Error) -> String {
    format!("无法启动 ffmpeg（{}）：{e}", ffmpeg_path().display())
}

pub fn version() -> Result<String, String> {
    let out = ffmpeg_command()
        .args(["-hide_banner", "-version"])
        .output()
        .map_err(spawn_error)?;
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text.lines().next().unwrap_or_default().to_string())
}

pub fn probe(path: &Path) -> Result<ProbeInfo, String> {
    let out = ffmpeg_command()
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(path)
        .output()
        .map_err(spawn_error)?;
    ffmpeg::parse_probe(&String::from_utf8_lossy(&out.stderr))
}

pub struct Request<'a> {
    pub input: &'a Path,
    pub target: &'a Path,
    pub track: u32,
    pub quality: &'a str,
    pub duration: Option<f64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Cancelled,
}

/// Converts `req.input` to MP3 at `req.target`. Output goes to a `.part` file first
/// so a failed or cancelled run never leaves a truncated MP3 behind.
pub fn convert(
    req: &Request,
    cancel: &AtomicBool,
    on_progress: impl Fn(f64) + Send + 'static,
) -> Result<Outcome, String> {
    if !req.input.is_file() {
        return Err("文件不存在".into());
    }
    if let Some(dir) = req.target.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("无法创建输出目录：{e}"))?;
    }
    let file_name = req.target.file_name().unwrap_or_default().to_string_lossy();
    let tmp = req.target.with_file_name(format!("{file_name}.part"));

    let mut child = ffmpeg_command()
        .args(["-hide_banner", "-nostdin", "-y", "-i"])
        .arg(req.input)
        .args(["-map", &format!("0:a:{}", req.track)])
        .args([
            "-vn",
            "-sn",
            "-dn",
            "-map_metadata",
            "0",
            "-c:a",
            "libmp3lame",
        ])
        .args(ffmpeg::quality_args(req.quality))
        .args([
            "-id3v2_version",
            "3",
            "-f",
            "mp3",
            "-progress",
            "pipe:1",
            "-nostats",
        ])
        .arg(&tmp)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(spawn_error)?;

    let mut stderr = child.stderr.take().expect("stderr is piped");
    let stderr_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });

    let stdout = child.stdout.take().expect("stdout is piped");
    let duration = req.duration.filter(|d| *d > 0.0);
    let stdout_thread = thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let (Some(us), Some(d)) = (ffmpeg::parse_out_time_us(&line), duration) {
                on_progress((us as f64 / 1e6 / d * 100.0).clamp(0.0, 100.0));
            }
        }
    });

    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            let _ = std::fs::remove_file(&tmp);
            return Ok(Outcome::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(e) => {
                let _ = child.kill();
                let _ = std::fs::remove_file(&tmp);
                return Err(e.to_string());
            }
        }
    };
    let _ = stdout_thread.join();
    let stderr_text = stderr_thread.join().unwrap_or_default();

    if !status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err(ffmpeg::summarize_error(&stderr_text));
    }
    std::fs::rename(&tmp, req.target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("无法写入 {}：{e}", req.target.display())
    })?;
    Ok(Outcome::Done)
}

#[cfg(test)]
mod tests {
    //! End-to-end checks against the sample videos from scripts/gen-testdata.ps1.
    //! Skipped when testdata/ is missing. Set TOMP3_FFMPEG to choose the binary.
    use super::*;
    use std::sync::Arc;
    use std::sync::Mutex;

    fn testdata() -> Option<PathBuf> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata");
        dir.is_dir().then_some(dir)
    }

    #[test]
    fn converts_all_sample_videos() {
        let Some(dir) = testdata() else { return };
        let out = std::env::temp_dir().join(format!("tomp3-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out).unwrap();

        let mut failures = Vec::new();
        let mut entries: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for input in entries {
            let name = input.file_name().unwrap().to_string_lossy().into_owned();
            let expect_fail = name == "broken.mp4" || name == "no_audio.mp4";
            let probed = probe(&input);
            let (duration, tracks) = match &probed {
                Ok(p) => (p.duration, p.audio_streams.len()),
                Err(_) => (None, 0),
            };
            if expect_fail {
                assert!(
                    probed.is_err() || tracks == 0,
                    "{name}: expected no usable audio"
                );
                continue;
            }
            if tracks == 0 {
                failures.push(format!("{name}: probe found no audio ({probed:?})"));
                continue;
            }
            for track in 0..tracks as u32 {
                let stem = input.file_stem().unwrap().to_string_lossy();
                let target = out.join(format!("{stem}.t{track}.mp3"));
                let last = Arc::new(Mutex::new(0.0f64));
                let l2 = last.clone();
                let req = Request {
                    input: &input,
                    target: &target,
                    track,
                    quality: "v2",
                    duration,
                };
                match convert(&req, &AtomicBool::new(false), move |p| {
                    *l2.lock().unwrap() = p
                }) {
                    Ok(Outcome::Done) => {
                        let size = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
                        let re = probe(&target);
                        let ok_mp3 = re.as_ref().map(|p| {
                            p.audio_streams.first().map(|s| s.codec.as_str()) == Some("mp3")
                                && p.duration.unwrap_or(0.0) > 2.0
                        });
                        if size < 1000 || ok_mp3 != Ok(true) {
                            failures.push(format!(
                                "{name} track {track}: bad output size={size} probe={re:?}"
                            ));
                        }
                        let progress = *last.lock().unwrap();
                        println!(
                            "ok  {name} track {track}: {size} bytes, last progress {progress:.0}%"
                        );
                    }
                    other => failures.push(format!("{name} track {track}: {other:?}")),
                }
                assert!(
                    !target
                        .with_file_name(format!("{stem}.t{track}.mp3.part"))
                        .exists()
                );
            }
        }
        let _ = std::fs::remove_dir_all(&out);
        assert!(failures.is_empty(), "failures:\n{}", failures.join("\n"));
    }

    #[test]
    fn missing_track_is_an_error_and_leaves_no_file() {
        let Some(dir) = testdata() else { return };
        let input = dir.join("h264_aac.mp4");
        let target = std::env::temp_dir().join(format!("tomp3-missing-{}.mp3", std::process::id()));
        let req = Request {
            input: &input,
            target: &target,
            track: 5,
            quality: "v2",
            duration: None,
        };
        let err = convert(&req, &AtomicBool::new(false), |_| {}).unwrap_err();
        // Wording differs between ffmpeg versions.
        assert!(
            err.contains("matches no streams") || err.contains("0:a:5"),
            "{err}"
        );
        assert!(!target.exists());
    }

    #[test]
    fn cancel_stops_and_cleans_up() {
        let Some(dir) = testdata() else { return };
        let input = dir.join("h264_aac.mp4");
        let target = std::env::temp_dir().join(format!("tomp3-cancel-{}.mp3", std::process::id()));
        let req = Request {
            input: &input,
            target: &target,
            track: 0,
            quality: "v2",
            duration: None,
        };
        let res = convert(&req, &AtomicBool::new(true), |_| {}).unwrap();
        assert_eq!(res, Outcome::Cancelled);
        assert!(!target.exists());
    }
}
