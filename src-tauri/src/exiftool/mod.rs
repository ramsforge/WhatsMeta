use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::models::{MetadataTag, RiskLevel, TagSource};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

struct ExifToolWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    stderr_lines: Arc<Mutex<Vec<String>>>,
    seq: u64,
    exe_path: PathBuf,
    work_dir: PathBuf,
}

impl ExifToolWorker {
    fn spawn(exe_path: &Path, work_dir: &Path) -> Result<Self, String> {
        let mut cmd = Command::new(exe_path);
        cmd.args(["-stay_open", "True", "-@", "-"])
            .current_dir(work_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn ExifTool at {}: {e}", exe_path.display()))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed to acquire ExifTool stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed to acquire ExifTool stdout".to_string())?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| "Failed to acquire ExifTool stderr".to_string())?;

        let stderr_lines = Arc::new(Mutex::new(Vec::new()));
        let stderr_buf = Arc::clone(&stderr_lines);
        thread::spawn(move || {
            let mut reader = BufReader::new(stderr);
            let mut line = Vec::new();
            loop {
                line.clear();
                match reader.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let s = String::from_utf8_lossy(&line).trim().to_string();
                        if !s.is_empty() {
                            if let Ok(mut guard) = stderr_buf.lock() {
                                if guard.len() > 200 {
                                    guard.clear();
                                }
                                guard.push(s);
                            }
                        }
                    }
                }
            }
        });

        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            stderr_lines,
            seq: 1,
            exe_path: exe_path.to_path_buf(),
            work_dir: work_dir.to_path_buf(),
        })
    }

    fn respawn(&mut self) -> Result<(), String> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let fresh = Self::spawn(&self.exe_path, &self.work_dir)?;
        *self = fresh;
        Ok(())
    }

    fn execute_raw(&mut self, args: &[String]) -> Result<(Vec<u8>, Vec<String>), String> {
        if let Ok(Some(_)) = self.child.try_wait() {
            self.respawn()?;
        }

        if let Ok(mut guard) = self.stderr_lines.lock() {
            guard.clear();
        }

        let seq = self.seq;
        self.seq = self.seq.wrapping_add(1).max(1);
        let ready_marker = format!("{{ready{seq}}}");

        let mut payload = String::new();
        payload.push_str("-charset\nfilename=UTF8\n-charset\nutf8\n");
        for arg in args {
            // ExifTool argfile splits on newlines; callers must avoid raw newlines inside args.
            payload.push_str(arg);
            payload.push('\n');
        }
        payload.push_str(&format!("-execute{seq}\n"));

        if let Err(e) = self.stdin.write_all(payload.as_bytes()).and_then(|_| self.stdin.flush()) {
            self.respawn()?;
            self.stdin
                .write_all(payload.as_bytes())
                .and_then(|_| self.stdin.flush())
                .map_err(|err| format!("ExifTool stdin write failed after respawn: {err} ({e})"))?;
        }

        let mut out_bytes = Vec::new();
        let mut line_buf = Vec::new();
        let marker_bytes = ready_marker.as_bytes();

        loop {
            line_buf.clear();
            let n = self
                .stdout
                .read_until(b'\n', &mut line_buf)
                .map_err(|e| format!("ExifTool stdout read failed: {e}"))?;
            if n == 0 {
                return Err("ExifTool terminated unexpectedly while awaiting response".to_string());
            }

            let trimmed = trim_line_end(&line_buf);
            if trimmed == marker_bytes {
                break;
            }
            if let Some(prefix) = trimmed.strip_suffix(marker_bytes) {
                if !prefix.is_empty() {
                    out_bytes.extend_from_slice(prefix);
                }
                break;
            }
            out_bytes.extend_from_slice(&line_buf);
        }

        let errs = self
            .stderr_lines
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        Ok((out_bytes, errs))
    }

    fn execute(&mut self, args: &[String]) -> Result<(Vec<u8>, Vec<String>), String> {
        match self.execute_raw(args) {
            Ok(res) => Ok(res),
            Err(_) => {
                self.respawn()?;
                self.execute_raw(args)
            }
        }
    }
}

impl Drop for ExifToolWorker {
    fn drop(&mut self) {
        let _ = self.stdin.write_all(b"-stay_open\nFalse\n");
        let _ = self.stdin.flush();
        let _ = self.child.wait();
    }
}

fn trim_line_end(bytes: &[u8]) -> &[u8] {
    let mut end = bytes.len();
    while end > 0 && (bytes[end - 1] == b'\n' || bytes[end - 1] == b'\r') {
        end -= 1;
    }
    &bytes[..end]
}

pub struct ExifToolPool {
    exe_path: Option<PathBuf>,
    workers: Vec<Mutex<ExifToolWorker>>,
    rr: AtomicU64,
}

impl ExifToolPool {
    pub fn discover_and_init(app: Option<&AppHandle>, pool_size: usize) -> Self {
        let exe_path = resolve_exiftool_exe(app);
        let Some(ref exe) = exe_path else {
            return Self {
                exe_path: None,
                workers: Vec::new(),
                rr: AtomicU64::new(0),
            };
        };

        let work_dir = exe
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));

        let mut workers = Vec::new();
        for _ in 0..pool_size.max(1) {
            if let Ok(w) = ExifToolWorker::spawn(exe, &work_dir) {
                workers.push(Mutex::new(w));
            }
        }

        Self {
            exe_path,
            workers,
            rr: AtomicU64::new(0),
        }
    }

    pub fn is_available(&self) -> bool {
        !self.workers.is_empty()
    }

    pub fn shutdown_all(&self) {
        for w_mutex in &self.workers {
            if let Ok(mut w) = w_mutex.lock() {
                let _ = w.stdin.write_all(b"-stay_open\nFalse\n");
                let _ = w.stdin.flush();
                let _ = w.child.wait();
            }
        }
    }

    pub fn exe_path_str(&self) -> Option<String> {
        self.exe_path.as_ref().map(|p| p.display().to_string())
    }

    fn run_on_worker(&self, args: &[String]) -> Result<(Vec<u8>, Vec<String>), String> {
        if self.workers.is_empty() {
            return Err("ExifTool binary is not available".to_string());
        }
        let idx = (self.rr.fetch_add(1, Ordering::Relaxed) as usize) % self.workers.len();
        let mut guard = self.workers[idx]
            .lock()
            .map_err(|_| "ExifTool worker mutex poisoned".to_string())?;
        guard.execute(args)
    }

    pub fn version(&self) -> Option<String> {
        let (bytes, _) = self.run_on_worker(&["-ver".to_string()]).ok()?;
        let s = String::from_utf8_lossy(&bytes).trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }

    pub fn read_all_tags(&self, path: &Path) -> Result<(Vec<MetadataTag>, Vec<String>), String> {
        let path_str = path.to_string_lossy().to_string();
        let args = vec![
            "-j".to_string(),
            "-G0:1:3".to_string(),
            "-a".to_string(),
            "-u".to_string(),
            "-s".to_string(),
            "-struct".to_string(),
            path_str,
        ];

        let (stdout, stderr) = self.run_on_worker(&args)?;
        let json_str = String::from_utf8_lossy(&stdout);
        let parsed: Value = serde_json::from_str(&json_str).map_err(|e| {
            format!(
                "Failed to parse ExifTool JSON output: {e}. stderr: {}",
                stderr.join("; ")
            )
        })?;

        let arr = parsed
            .as_array()
            .ok_or_else(|| "ExifTool JSON response was not an array".to_string())?;
        let obj = match arr.first().and_then(|v| v.as_object()) {
            Some(o) => o,
            None => return Ok((Vec::new(), stderr)),
        };

        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut tags = Vec::with_capacity(obj.len());

        for (full_key, val) in obj {
            if full_key == "SourceFile" {
                continue;
            }
            let (g0, g1, g3, tag_key) = split_group_key(full_key);

            // Skip ExifTool's internal version/warning clutter if needed, keep errors visible
            let count = counts.entry(format!("{g1}:{tag_key}")).or_insert(0);
            let idx = *count;
            *count += 1;

            let (val_str, val_type, byte_len) = format_json_value(val);
            let writable = is_group_writable(&g0, &g1, &tag_key);
            let (is_ai_related, is_privacy_sensitive, risk_level) =
                classify_tag(&g0, &g1, &tag_key, &val_str);

            let writable_key = if g1.is_empty() {
                tag_key.clone()
            } else {
                format!("{g1}:{tag_key}")
            };

            tags.push(MetadataTag {
                id: format!("{g1}:{tag_key}#{idx}"),
                group_family0: g0,
                group_family1: g1,
                group_family3: g3,
                tag_key: tag_key.clone(),
                writable_key,
                label: prettify_tag_name(&tag_key),
                value: val_str,
                raw_value_json: val.clone(),
                value_type: val_type,
                byte_len,
                writable,
                is_ai_related,
                is_privacy_sensitive,
                risk_level,
                source: TagSource::ExifTool,
            });
        }

        Ok((tags, stderr))
    }

    pub fn extract_binary_tag(&self, path: &Path, tag_name: &str) -> Option<Vec<u8>> {
        let args = vec![
            "-b".to_string(),
            format!("-{tag_name}"),
            path.to_string_lossy().to_string(),
        ];
        let (bytes, _) = self.run_on_worker(&args).ok()?;
        if bytes.is_empty() {
            None
        } else {
            Some(bytes)
        }
    }

    pub fn extract_binary_data_url(&self, path: &Path, tag_name: &str) -> Option<(String, Option<u32>, Option<u32>)> {
        let bytes = self.extract_binary_tag(path, tag_name)?;
        let mime = guess_image_mime(&bytes);
        let dims = image::load_from_memory(&bytes)
            .ok()
            .map(|img| (img.width(), img.height()));
        let (w, h) = match dims {
            Some((w, h)) => (Some(w), Some(h)),
            None => (None, None),
        };
        Some((format!("data:{mime};base64,{}", B64.encode(&bytes)), w, h))
    }

    pub fn copy_all_tags_from(&self, src: &Path, dst: &Path) -> Result<(), String> {
        let args = vec![
            "-overwrite_original_in_place".to_string(),
            "-tagsFromFile".to_string(),
            src.to_string_lossy().to_string(),
            "-all:all".to_string(),
            "-unsafe".to_string(),
            dst.to_string_lossy().to_string(),
        ];
        let (_out, stderr) = self.run_on_worker(&args)?;
        for err in stderr {
            if err.contains("Error:") {
                return Err(err);
            }
        }
        Ok(())
    }

    /// Applies writes/deletions or `-all=` stripping directly on `target_file` in-place
    /// (caller is responsible for copying source to a temp file first for atomic safety).
    pub fn apply_edits_in_place(
        &self,
        target_file: &Path,
        strip_all: bool,
        keep_icc: bool,
        delete_keys: &[String],
        write_ops: &[(String, String)],
    ) -> Result<Vec<String>, String> {
        let mut temp_value_files: Vec<PathBuf> = Vec::new();
        let mut args: Vec<String> = Vec::new();

        // Keep execution clean and fail loudly only on real errors
        args.push("-overwrite_original_in_place".to_string());

        if strip_all {
            args.push("-all=".to_string());
            if keep_icc {
                // Re-preserve ICC profile from the file itself when ExifTool strips all
                args.push("-tagsFromFile".to_string());
                args.push("@".to_string());
                args.push("-icc_profile:all".to_string());
            }
        }

        // Deduplicate delete keys
        let mut seen_deletes = HashSet::new();
        for key in delete_keys {
            let clean_key = sanitize_arg_line(key);
            if !clean_key.is_empty() && seen_deletes.insert(clean_key.clone()) {
                args.push(format!("-{clean_key}="));
            }
        }

        // Write ops using `<=TEMP_FILE` so multi-line strings, quotes, JSON, and Unicode never break argfile lines
        let temp_dir = std::env::temp_dir();
        for (key, value) in write_ops {
            let clean_key = sanitize_arg_line(key);
            if clean_key.is_empty() {
                continue;
            }
            if value.contains('\n') || value.contains('\r') || value.len() > 256 {
                let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
                let val_path = temp_dir.join(format!("whatsmeta_val_{}_{}.txt", std::process::id(), id));
                fs::write(&val_path, value.as_bytes())
                    .map_err(|e| format!("Failed writing temp value file: {e}"))?;
                args.push(format!("-{clean_key}<={}", val_path.to_string_lossy()));
                temp_value_files.push(val_path);
            } else {
                args.push(format!("-{clean_key}={value}"));
            }
        }

        args.push(target_file.to_string_lossy().to_string());

        let result = self.run_on_worker(&args);

        for tf in temp_value_files {
            let _ = fs::remove_file(tf);
        }

        let (stdout, stderr) = result?;
        let out_str = String::from_utf8_lossy(&stdout);
        let mut warnings = Vec::new();
        for err in stderr {
            if err.contains("Error:") && !err.contains("0 image files updated") {
                return Err(format!("ExifTool error: {err}"));
            } else if !err.trim().is_empty() {
                warnings.push(err);
            }
        }
        if out_str.contains("0 image files updated") && !write_ops.is_empty() {
            warnings.push("ExifTool reported 0 image files updated for some tags.".to_string());
        }
        Ok(warnings)
    }
}

pub fn resolve_exiftool_exe(app: Option<&AppHandle>) -> Option<PathBuf> {
    if let Some(handle) = app {
        if let Ok(p) = handle
            .path()
            .resolve("resources/exiftool/exiftool.exe", tauri::path::BaseDirectory::Resource)
        {
            if p.exists() {
                return Some(p);
            }
        }
        if let Ok(p) = handle
            .path()
            .resolve("exiftool/exiftool.exe", tauri::path::BaseDirectory::Resource)
        {
            if p.exists() {
                return Some(p);
            }
        }
    }

    // Cargo manifest fallback for `cargo test` and dev builds
    let manifest_candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("exiftool")
        .join("exiftool.exe");
    if manifest_candidate.exists() {
        return Some(manifest_candidate);
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p1 = dir.join("resources").join("exiftool").join("exiftool.exe");
            if p1.exists() {
                return Some(p1);
            }
            let p2 = dir.join("exiftool").join("exiftool.exe");
            if p2.exists() {
                return Some(p2);
            }
        }
    }

    // Global PATH fallback
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("exiftool.exe");
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }

    None
}

fn sanitize_arg_line(s: &str) -> String {
    s.replace(['\r', '\n'], "").trim().to_string()
}

fn split_group_key(full_key: &str) -> (String, String, String, String) {
    let parts: Vec<&str> = full_key.splitn(4, ':').collect();
    match parts.len() {
        4 => (
            parts[0].to_string(),
            parts[1].to_string(),
            parts[2].to_string(),
            parts[3].to_string(),
        ),
        3 => (
            parts[0].to_string(),
            parts[1].to_string(),
            "Main".to_string(),
            parts[2].to_string(),
        ),
        2 => (
            parts[0].to_string(),
            parts[0].to_string(),
            "Main".to_string(),
            parts[1].to_string(),
        ),
        _ => (
            "Other".to_string(),
            "Other".to_string(),
            "Main".to_string(),
            full_key.to_string(),
        ),
    }
}

fn format_json_value(v: &Value) -> (String, String, usize) {
    match v {
        Value::Null => ("null".to_string(), "null".to_string(), 0),
        Value::Bool(b) => {
            let s = b.to_string();
            let len = s.len();
            (s, "boolean".to_string(), len)
        }
        Value::Number(n) => {
            let s = n.to_string();
            let len = s.len();
            (s, "number".to_string(), len)
        }
        Value::String(s) => {
            let len = s.len();
            let ty = if s.starts_with("(Binary data ") {
                "binary".to_string()
            } else {
                "string".to_string()
            };
            (s.clone(), ty, len)
        }
        Value::Array(_) => {
            let s = serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string());
            let len = s.len();
            (s, "array".to_string(), len)
        }
        Value::Object(_) => {
            let s = serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string());
            let len = s.len();
            (s, "object".to_string(), len)
        }
    }
}

pub fn is_structural_header_tag(g0: &str, tag_key: &str) -> bool {
    if matches!(g0, "File" | "Composite" | "ExifTool" | "System") {
        return true;
    }
    if g0 == "GIF"
        && matches!(
            tag_key,
            "GIFVersion"
                | "HasColorMap"
                | "ColorResolutionDepth"
                | "BitsPerPixel"
                | "BackgroundColor"
                | "AnimationIterations"
        )
    {
        return true;
    }
    matches!(
        tag_key,
        "ImageWidth"
            | "ImageHeight"
            | "BitDepth"
            | "ColorType"
            | "Compression"
            | "Filter"
            | "Interlace"
            | "EncodingProcess"
            | "BitsPerSample"
            | "ColorComponents"
            | "YCbCrSubSampling"
            | "AnimationFrames"
            | "AnimationPlays"
            | "FrameCount"
            | "Duration"
            | "VP8Version"
            | "ImageSize"
            | "Megapixels"
    )
}

fn is_group_writable(g0: &str, g1: &str, tag_key: &str) -> bool {
    if is_structural_header_tag(g0, tag_key) || g0 == "JUMBF" {
        return false;
    }
    if matches!(
        tag_key,
        "ThumbnailImage"
            | "PreviewImage"
            | "JpgFromRaw"
            | "ICC_Profile"
            | "ExifByteOrder"
    ) {
        return false;
    }
    if g1 == "MakerNotes" || g0 == "ICC_Profile" {
        return false;
    }
    true
}

pub fn classify_tag(g0: &str, g1: &str, tag_key: &str, value: &str) -> (bool, bool, RiskLevel) {
    let key_l = tag_key.to_ascii_lowercase();
    let val_l = value.to_ascii_lowercase();
    let g1_l = g1.to_ascii_lowercase();

    // Critical: GPS location
    if g1_l == "gps"
        || key_l.starts_with("gps")
        || matches!(
            key_l.as_str(),
            "location" | "geolocationcity" | "geolocationposition"
        )
    {
        return (false, true, RiskLevel::Critical);
    }

    // AI detection
    let is_ai_key = matches!(
        key_l.as_str(),
        "parameters"
            | "prompt"
            | "workflow"
            | "invokeai_metadata"
            | "invokeai_workflow"
            | "sd-metadata"
            | "dream"
            | "digitalsourcetype"
    ) || g0 == "JUMBF"
        || g1_l.contains("c2pa")
        || g1_l.contains("jumbf");

    let is_ai_val = val_l.contains("trainedalgorithmicmedia")
        || val_l.contains("negative prompt:")
        || (val_l.contains("steps:") && val_l.contains("sampler:"))
        || val_l.contains("\"class_type\"")
        || val_l.contains("comfyui")
        || val_l.contains("novelai")
        || val_l.contains("automatic1111")
        || val_l.contains("invokeai")
        || val_l.contains("midjourney")
        || val_l.contains("dall-e")
        || val_l.contains("chatgpt")
        || val_l.contains("made with google ai")
        || val_l.contains("adobe firefly")
        || val_l.contains("c2pa");

    if is_ai_key || is_ai_val {
        return (true, true, RiskLevel::High);
    }

    // High: embedded thumbnails, device serials, owner/host, edit history
    if key_l.contains("thumbnail")
        || key_l.contains("serialnumber")
        || key_l.contains("uniqueid")
        || matches!(
            key_l.as_str(),
            "ownername"
                | "cameraownername"
                | "artist"
                | "author"
                | "creator"
                | "by-line"
                | "xpauthor"
                | "hostcomputer"
                | "documentancestors"
                | "history"
        )
    {
        return (false, true, RiskLevel::High);
    }

    // Medium: timestamps, software, model, lens, maker notes, XMP/IPTC
    if key_l.contains("date")
        || key_l.contains("time")
        || matches!(
            key_l.as_str(),
            "software" | "creatortool" | "make" | "model" | "lensmodel" | "usercomment" | "imagedescription" | "comment" | "copyright"
        )
        || g0 == "MakerNotes"
        || g0 == "XMP"
        || g0 == "IPTC"
    {
        return (false, true, RiskLevel::Medium);
    }

    if is_structural_header_tag(g0, tag_key) || g0 == "ICC_Profile" {
        return (false, false, RiskLevel::None);
    }

    (false, false, RiskLevel::Low)
}

fn prettify_tag_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 6);
    let chars: Vec<char> = raw.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if i > 0
            && c.is_uppercase()
            && chars[i - 1].is_lowercase()
        {
            out.push(' ');
        }
        out.push(if c == '_' || c == '-' { ' ' } else { c });
    }
    out
}

fn guess_image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        "image/png"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else {
        "application/octet-stream"
    }
}
