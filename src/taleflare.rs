use crate::settings::{TaleFlareRoute, TaleFlareSettings};
use serde::Deserialize;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
pub struct TaleFlareSpend {
    #[serde(default)]
    pub step: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub completion_tokens: u64,
    #[serde(default)]
    pub cost: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct TaleFlareOutput {
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub words: Option<usize>,
    #[serde(default)]
    pub route: Option<String>,
    #[serde(default)]
    pub planner: Option<String>,
    #[serde(default)]
    pub writer: Option<String>,
    #[serde(default)]
    pub attempts: Option<usize>,
    #[serde(default)]
    pub review_reasons: Vec<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub spent: Vec<TaleFlareSpend>,
    #[serde(default)]
    pub total_cost: Option<f64>,
}

impl TaleFlareOutput {
    pub fn summary_badge(&self) -> String {
        let mut parts = Vec::new();
        if let Some(route) = &self.route
            && !route.is_empty()
        {
            parts.push(route.clone());
        }
        if let Some(planner) = &self.planner
            && !planner.is_empty()
        {
            parts.push(format!("plan: {planner}"));
        }
        if let Some(writer) = &self.writer
            && !writer.is_empty()
        {
            parts.push(writer.clone());
        }
        if let Some(words) = self.words {
            parts.push(format!("{words} words"));
        }
        if let Some(attempts) = self.attempts
            && attempts > 1
        {
            parts.push(format!("{attempts} attempts"));
        }
        if let Some(cost) = self.total_cost {
            parts.push(format!("${cost:.4}"));
        }
        parts.join(" · ")
    }
}

#[derive(Clone, Debug)]
pub enum TaleFlareEvent {
    Progress(String),
    Done(TaleFlareOutput),
    Cancelled,
    Error(String),
}

struct TempFileGuard(Option<PathBuf>);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = fs::remove_file(path);
        }
    }
}

/// Strips Windows `\\?\` verbatim prefix produced by `fs::canonicalize` so CLI tools
/// receive a clean standard path.
pub fn clean_windows_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(stripped) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{stripped}"))
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

pub fn build_cli_args(
    input_path: &Path,
    settings: &TaleFlareSettings,
    brief_path: Option<&Path>,
) -> Vec<String> {
    let clean_input = clean_windows_path(input_path);
    let mut args = vec![
        "article".to_string(),
        "oneshot".to_string(),
        clean_input.to_string_lossy().into_owned(),
        "--route".to_string(),
        settings.route.as_cli_str().to_string(),
    ];

    let writer = settings.writer_model.trim();
    if !writer.is_empty() {
        args.push("--writer".to_string());
        args.push(writer.to_string());
    }

    if settings.route == TaleFlareRoute::Planned {
        let planner = settings.planner_model.trim();
        if !planner.is_empty() {
            args.push("--planner".to_string());
            args.push(planner.to_string());
        }
    }

    if let Some(bp) = brief_path {
        args.push("--brief".to_string());
        args.push(bp.to_string_lossy().into_owned());
    }

    args.push("--json".to_string());
    args
}

pub fn parse_taleflare_json(stdout: &str) -> Result<TaleFlareOutput, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err("TaleFlare returned empty output on stdout.".to_string());
    }
    serde_json::from_str::<TaleFlareOutput>(trimmed)
        .map_err(|e| format!("Could not parse TaleFlare JSON output: {e}"))
}

pub fn start_taleflare_oneshot(
    input_path: PathBuf,
    settings: TaleFlareSettings,
    cancel: Arc<AtomicBool>,
) -> async_channel::Receiver<TaleFlareEvent> {
    let (tx, rx) = async_channel::unbounded();

    std::thread::spawn(move || {
        let result = run_taleflare_blocking(&input_path, &settings, &cancel, &tx);
        match result {
            Ok(Some(out)) => {
                let _ = tx.send_blocking(TaleFlareEvent::Done(out));
            }
            Ok(None) => {
                let _ = tx.send_blocking(TaleFlareEvent::Cancelled);
            }
            Err(err) => {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send_blocking(TaleFlareEvent::Cancelled);
                } else {
                    let _ = tx.send_blocking(TaleFlareEvent::Error(err));
                }
            }
        }
    });

    rx
}

fn run_taleflare_blocking(
    input_path: &Path,
    settings: &TaleFlareSettings,
    cancel: &AtomicBool,
    tx: &async_channel::Sender<TaleFlareEvent>,
) -> Result<Option<TaleFlareOutput>, String> {
    let exe = settings.exe_path.trim();
    if exe.is_empty() || !Path::new(exe).is_file() {
        return Err(format!(
            "TaleFlare executable not found at `{exe}`. Check the path in Settings → TaleFlare."
        ));
    }

    // Write temporary brief file if any brief fields are filled in
    let mut temp_brief = TempFileGuard(None);
    let brief_path = if let Some(brief_md) = settings.build_brief_markdown() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let p = std::env::temp_dir().join(format!(
            "simplemd-tf-brief-{}-{stamp}.md",
            std::process::id()
        ));
        fs::write(&p, brief_md)
            .map_err(|e| format!("Failed to write temporary brief file: {e}"))?;
        temp_brief.0 = Some(p.clone());
        Some(p)
    } else {
        None
    };

    let args = build_cli_args(input_path, settings, brief_path.as_deref());
    let mut cmd = Command::new(exe);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to launch TaleFlare (`{exe}`): {e}"))?;

    let stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to capture TaleFlare stdout".to_string())?;
    let stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "Failed to capture TaleFlare stderr".to_string())?;

    let stdout_handle = std::thread::spawn(move || {
        let mut buf = String::new();
        let mut reader = BufReader::new(stdout_pipe);
        let _ = reader.read_to_string(&mut buf);
        buf
    });

    let tx_err = tx.clone();
    let stderr_handle = std::thread::spawn(move || {
        let mut all_err = String::new();
        let mut reader = BufReader::new(stderr_pipe);
        let mut line = String::new();
        while let Ok(n) = reader.read_line(&mut line) {
            if n == 0 {
                break;
            }
            all_err.push_str(&line);
            let clean = line.trim();
            if !clean.is_empty() {
                let _ = tx_err.send_blocking(TaleFlareEvent::Progress(clean.to_string()));
            }
            line.clear();
        }
        all_err
    });

    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_handle.join();
            let _ = stderr_handle.join();
            return Ok(None);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(60)),
            Err(e) => return Err(format!("Error waiting for TaleFlare: {e}")),
        }
    };

    let stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();

    if status.code() == Some(130) {
        return Ok(None);
    }

    if !status.success() {
        let msg = stderr.trim();
        let detail = if msg.is_empty() {
            format!("TaleFlare exited with status {status}.")
        } else {
            msg.to_string()
        };
        return Err(detail);
    }

    let parsed = parse_taleflare_json(&stdout)?;
    if parsed
        .text
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .is_empty()
    {
        return Err("TaleFlare succeeded but returned no rewritten article text.".to_string());
    }

    Ok(Some(parsed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_cli_args_for_classic_and_planned_routes() {
        let mut s = TaleFlareSettings::default();
        s.route = TaleFlareRoute::Classic;
        s.writer_model = "deepseek/deepseek-v4.1-flash".into();
        s.planner_model = "claude-opus-5-5".into(); // should be omitted on classic

        let args = build_cli_args(Path::new(r"\\?\C:\docs\post.md"), &s, None);
        assert_eq!(
            args,
            vec![
                "article",
                "oneshot",
                r"C:\docs\post.md",
                "--route",
                "classic",
                "--writer",
                "deepseek/deepseek-v4.1-flash",
                "--json"
            ]
        );

        s.route = TaleFlareRoute::Planned;
        let args_planned = build_cli_args(
            Path::new(r"C:\docs\post.md"),
            &s,
            Some(Path::new(r"C:\temp\brief.md")),
        );
        assert!(args_planned.contains(&"--planner".to_string()));
        assert!(args_planned.contains(&"claude-opus-5-5".to_string()));
        assert!(args_planned.contains(&"--brief".to_string()));
        assert!(args_planned.contains(&r"C:\temp\brief.md".to_string()));
    }

    #[test]
    fn parses_taleflare_json_and_review_reasons() {
        let raw = r##"{
            "text": "# Sales Title\n\nStrong copy.",
            "words": 152,
            "route": "classic",
            "planner": null,
            "writer": "amazon/ergo-1.0",
            "attempts": 2,
            "review_reasons": ["Draft strengthened claim about turnaround time"],
            "spent": [
                {
                    "step": "write (attempt 1)",
                    "model": "amazon/ergo-1.0",
                    "prompt_tokens": 620,
                    "completion_tokens": 210,
                    "cost": 0.0085
                },
                {
                    "step": "claims guard",
                    "model": "anthropic/claude-sonnet-5.5",
                    "prompt_tokens": 900,
                    "completion_tokens": 110,
                    "cost": 0.0100
                }
            ],
            "total_cost": 0.0185
        }"##;
        let out = parse_taleflare_json(raw).unwrap();
        assert_eq!(out.text.as_deref(), Some("# Sales Title\n\nStrong copy."));
        assert_eq!(out.words, Some(152));
        assert_eq!(out.attempts, Some(2));
        assert_eq!(out.review_reasons.len(), 1);
        assert_eq!(out.spent.len(), 2);
        assert_eq!(out.spent[0].step, "write (attempt 1)");
        assert!(out.summary_badge().contains("amazon/ergo-1.0"));
        assert!(out.summary_badge().contains("$0.0185"));
    }
}
