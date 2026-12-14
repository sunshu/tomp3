//! Pure helpers for driving the ffmpeg command line: parsing its output and
//! deciding where converted files go. Kept free of Tauri so it can be unit tested.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioStream {
    pub codec: String,
    pub language: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProbeInfo {
    pub duration: Option<f64>,
    pub audio_streams: Vec<AudioStream>,
}

/// Parses the stderr of `ffmpeg -i <file>` (run without an output).
pub fn parse_probe(stderr: &str) -> Result<ProbeInfo, String> {
    if !stderr.lines().any(|l| l.starts_with("Input #0")) {
        return Err(summarize_error(stderr));
    }
    Ok(ProbeInfo {
        duration: parse_duration(stderr),
        audio_streams: parse_audio_streams(stderr),
    })
}

pub fn parse_duration(stderr: &str) -> Option<f64> {
    stderr.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("Duration: ")?;
        parse_hms(rest.split(',').next()?.trim())
    })
}

fn parse_hms(s: &str) -> Option<f64> {
    let mut parts = s.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let sec: f64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(h * 3600.0 + m * 60.0 + sec)
}

pub fn parse_audio_streams(stderr: &str) -> Vec<AudioStream> {
    stderr
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if !line.starts_with("Stream #0:") {
                return None;
            }
            let (header, rest) = line.split_once(": Audio: ")?;
            let language = header
                .strip_suffix(')')
                .and_then(|h| h.rsplit_once('('))
                .map(|(_, lang)| lang.to_string())
                .filter(|l| l != "und");
            let mut fields = rest.split(", ");
            let codec_field = fields.next().unwrap_or_default();
            let codec = codec_field
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string();
            let detail = fields.take(2).collect::<Vec<_>>().join(", ");
            Some(AudioStream {
                codec,
                language,
                detail,
            })
        })
        .collect()
}

/// Value of `out_time_us` from a `-progress` line, in microseconds.
pub fn parse_out_time_us(line: &str) -> Option<i64> {
    line.trim().strip_prefix("out_time_us=")?.parse().ok()
}

/// Picks the lines of ffmpeg's stderr that explain why it failed.
pub fn summarize_error(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let keywords = [
        "Error",
        "error",
        "Invalid",
        "matches no streams",
        "No such file",
        "does not contain",
        "not supported",
        "Unsupported",
        "Permission denied",
    ];
    let mut picked: Vec<&str> = Vec::new();
    for l in &lines {
        if keywords.iter().any(|k| l.contains(k)) && !picked.contains(l) {
            picked.push(l);
        }
    }
    if picked.is_empty() {
        picked.extend(lines.last());
    }
    let start = picked.len().saturating_sub(3);
    let msg = picked[start..].join("\n");
    if msg.is_empty() {
        "ffmpeg 执行失败".to_string()
    } else {
        msg
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Conflict {
    Skip,
    Overwrite,
    Rename,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    Skip(PathBuf),
    Write(PathBuf),
}

/// Decides the output path for `input`.
///
/// `on_disk` reports files that already exist; `reserved` reports paths that
/// another job in the same batch is about to write. The source file itself is
/// never overwritten, whatever the policy.
pub fn plan_output(
    input: &Path,
    out_dir: &Path,
    conflict: Conflict,
    on_disk: impl Fn(&Path) -> bool,
    reserved: impl Fn(&Path) -> bool,
) -> Plan {
    let base = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "audio".into());
    let first = out_dir.join(format!("{base}.mp3"));
    let is_input = |p: &Path| same_path(p, input);
    let taken = |p: &Path| reserved(p) || is_input(p);

    if !taken(&first) {
        if !on_disk(&first) {
            return Plan::Write(first);
        }
        match conflict {
            Conflict::Skip => return Plan::Skip(first),
            Conflict::Overwrite => return Plan::Write(first),
            Conflict::Rename => {}
        }
    } else if conflict == Conflict::Skip && !is_input(&first) {
        return Plan::Skip(first);
    }

    (1u32..)
        .map(|n| out_dir.join(format!("{base} ({n}).mp3")))
        .find(|c| !taken(c) && !on_disk(c))
        .map(Plan::Write)
        .expect("unbounded search always finds a free name")
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        // Compare per component so "/" vs "\\" doesn't matter, and ignore case like NTFS does.
        let norm = |p: &Path| {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
                .collect::<Vec<_>>()
        };
        norm(a) == norm(b)
    } else {
        a == b
    }
}

pub fn quality_args(quality: &str) -> [&'static str; 2] {
    match quality {
        "v0" => ["-q:a", "0"],
        "v4" => ["-q:a", "4"],
        "cbr128" => ["-b:a", "128k"],
        "cbr192" => ["-b:a", "192k"],
        "cbr320" => ["-b:a", "320k"],
        _ => ["-q:a", "2"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const PROBE: &str = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'C:\\v\\a&b.mp4':
  Metadata:
    major_brand     : isom
  Duration: 00:01:02.50, start: 0.000000, bitrate: 120 kb/s
  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p, 176x144, 15 fps
  Stream #0:1[0x2](eng): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 130 kb/s (default)
  Stream #0:2[0x3](und): Audio: ac3, 44100 Hz, 5.1(side), fltp, 384 kb/s
At least one output file must be specified
";

    #[test]
    fn parses_probe_output() {
        let info = parse_probe(PROBE).unwrap();
        assert_eq!(info.duration, Some(62.5));
        assert_eq!(
            info.audio_streams,
            vec![
                AudioStream {
                    codec: "aac".into(),
                    language: Some("eng".into()),
                    detail: "48000 Hz, stereo".into()
                },
                AudioStream {
                    codec: "ac3".into(),
                    language: None,
                    detail: "44100 Hz, 5.1(side)".into()
                },
            ]
        );
    }

    #[test]
    fn probe_failure_reports_reason() {
        let err = parse_probe("C:\\x\\broken.mp4: Invalid data found when processing input\n")
            .unwrap_err();
        assert!(err.contains("Invalid data"));
    }

    #[test]
    fn duration_na_is_none() {
        assert_eq!(parse_duration("  Duration: N/A, bitrate: N/A"), None);
    }

    #[test]
    fn parses_progress() {
        assert_eq!(parse_out_time_us("out_time_us=1500000"), Some(1_500_000));
        assert_eq!(parse_out_time_us("out_time_us=N/A"), None);
        assert_eq!(parse_out_time_us("progress=continue"), None);
    }

    #[test]
    fn summarizes_missing_stream() {
        let e = summarize_error(
            "Input #0 ...\nStream map '0:a:0' matches no streams.\nTo ignore this, add a trailing '?' to the map.\nError opening output file x.\n",
        );
        assert!(e.contains("matches no streams"));
    }

    fn plan(conflict: Conflict, disk: &[&str], reserved: &[&str]) -> Plan {
        let disk: HashSet<PathBuf> = disk.iter().map(|s| Path::new("/o").join(s)).collect();
        let res: HashSet<PathBuf> = reserved.iter().map(|s| Path::new("/o").join(s)).collect();
        plan_output(
            Path::new("/v/clip.mp4"),
            Path::new("/o"),
            conflict,
            |p| disk.contains(p),
            |p| res.contains(p),
        )
    }

    #[test]
    fn plans_output_paths() {
        let w = |s: &str| Plan::Write(Path::new("/o").join(s));
        let s = |s: &str| Plan::Skip(Path::new("/o").join(s));
        assert_eq!(plan(Conflict::Skip, &[], &[]), w("clip.mp3"));
        assert_eq!(plan(Conflict::Skip, &["clip.mp3"], &[]), s("clip.mp3"));
        assert_eq!(plan(Conflict::Overwrite, &["clip.mp3"], &[]), w("clip.mp3"));
        assert_eq!(
            plan(Conflict::Rename, &["clip.mp3", "clip (1).mp3"], &[]),
            w("clip (2).mp3")
        );
        // Two inputs with the same stem in one batch must not clobber each other.
        assert_eq!(
            plan(Conflict::Overwrite, &[], &["clip.mp3"]),
            w("clip (1).mp3")
        );
        assert_eq!(plan(Conflict::Skip, &[], &["clip.mp3"]), s("clip.mp3"));
    }

    #[test]
    fn never_overwrites_source_mp3() {
        let disk: HashSet<PathBuf> = [PathBuf::from("/v/song.mp3")].into();
        let p = plan_output(
            Path::new("/v/song.mp3"),
            Path::new("/v"),
            Conflict::Overwrite,
            |p| disk.contains(p),
            |_| false,
        );
        assert_eq!(p, Plan::Write(PathBuf::from("/v/song (1).mp3")));
    }
}
