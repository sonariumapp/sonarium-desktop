use std::collections::HashSet;
use std::f32::consts::PI;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use ort::session::Session;
use ort::value::Tensor;
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use tauri::{AppHandle, Emitter, Manager};

const TARGET_SAMPLE_RATE: u32 = 44_100;
const ORT_VERSION: &str = "1.22.0";
const MAX_CACHE_BYTES: u64 = 500 * 1024 * 1024;
const MAX_CACHE_FILES: usize = 15;
const CHUNK_OVERLAP: f64 = 0.25;
const PROGRESS_EVENT_NAME: &str = "karaoke-ai-progress";

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeModelInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub size_bytes: f64,
    pub installed: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeAiStatus {
    pub runtime_installed: bool,
    pub runtime_path: Option<String>,
    pub models: Vec<KaraokeModelInfo>,
    pub cache_count: u32,
    pub cache_bytes: f64,
    pub active_job_track_key: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeSeparateResult {
    pub filename: String,
    pub url_path: String,
    pub cached: bool,
    pub model_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeProgressEvent {
    pub track_key: String,
    pub model_id: String,
    pub stage: String,
    pub percent: u32,
    pub message: String,
}

#[derive(Clone, Copy)]
struct ModelSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    filename: &'static str,
    url: &'static str,
    size_bytes: u64,
    n_fft: usize,
    dim_f: usize,
    dim_t: usize,
    hop_length: usize,
}

const MODEL_SPECS: &[ModelSpec] = &[
    ModelSpec {
        id: "hq",
        name: "HQ Vocal Removal (Inst_HQ_3)",
        description: "Highest instrumental fidelity across bass, drums, and stereo width",
        filename: "UVR-MDX-NET-Inst_HQ_3.onnx",
        url: "https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR-MDX-NET-Inst_HQ_3.onnx",
        size_bytes: 66_759_214,
        n_fft: 6144,
        dim_f: 3072,
        dim_t: 256,
        hop_length: 1024,
    },
    ModelSpec {
        id: "fast",
        name: "Fast Karaoke (KARA_2)",
        description: "Smaller & faster download focused on clean lead vocal suppression",
        filename: "UVR_MDXNET_KARA_2.onnx",
        url: "https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR_MDXNET_KARA_2.onnx",
        size_bytes: 52_786_726,
        n_fft: 5120,
        dim_f: 2048,
        dim_t: 256,
        hop_length: 1024,
    },
];

fn find_model_spec(model_id: &str) -> Result<&'static ModelSpec, String> {
    MODEL_SPECS
        .iter()
        .find(|spec| spec.id == model_id)
        .ok_or_else(|| format!("Unknown Karaoke AI model id: {model_id}"))
}

#[derive(Clone)]
struct ActiveJob {
    id: u64,
    track_key: String,
    cancel: Arc<AtomicBool>,
}

struct CachedSession {
    model_id: String,
    session: Session,
}

static ACTIVE_JOB: OnceLock<Mutex<Option<ActiveJob>>> = OnceLock::new();
static NEXT_JOB_ID: AtomicU64 = AtomicU64::new(1);
static INITIALIZED_ORT_PATH: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
static CACHED_SESSION: OnceLock<Mutex<Option<CachedSession>>> = OnceLock::new();
static RUNTIME_SETUP_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

fn active_job_lock() -> &'static Mutex<Option<ActiveJob>> {
    ACTIVE_JOB.get_or_init(|| Mutex::new(None))
}

fn ort_init_lock() -> &'static Mutex<Option<PathBuf>> {
    INITIALIZED_ORT_PATH.get_or_init(|| Mutex::new(None))
}

fn session_cache_lock() -> &'static Mutex<Option<CachedSession>> {
    CACHED_SESSION.get_or_init(|| Mutex::new(None))
}

fn runtime_setup_lock() -> &'static tokio::sync::Mutex<()> {
    RUNTIME_SETUP_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

struct ActiveJobGuard {
    id: u64,
}

impl Drop for ActiveJobGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = active_job_lock().lock() {
            if guard.as_ref().is_some_and(|job| job.id == self.id) {
                *guard = None;
            }
        }
    }
}

fn begin_active_job(track_key: &str) -> (Arc<AtomicBool>, ActiveJobGuard) {
    let cancel = Arc::new(AtomicBool::new(false));
    let id = NEXT_JOB_ID.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut guard) = active_job_lock().lock() {
        if let Some(prev) = guard.take() {
            prev.cancel.store(true, Ordering::SeqCst);
        }
        *guard = Some(ActiveJob {
            id,
            track_key: track_key.to_string(),
            cancel: Arc::clone(&cancel),
        });
    }
    (cancel, ActiveJobGuard { id })
}

fn is_cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::SeqCst) {
        Err("Cancelled".to_string())
    } else {
        Ok(())
    }
}

fn app_data_root(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("com.sonarium.desktop"))
}

fn karaoke_ai_dir(app: &AppHandle) -> PathBuf {
    app_data_root(app).join("karaoke_ai")
}

fn karaoke_models_dir(app: &AppHandle) -> PathBuf {
    karaoke_ai_dir(app).join("models")
}

fn karaoke_runtime_dir(app: &AppHandle) -> PathBuf {
    karaoke_ai_dir(app).join(format!("ort-{ORT_VERSION}"))
}

fn karaoke_cache_dir(app: &AppHandle) -> PathBuf {
    app_data_root(app).join("karaoke_cache")
}

fn downloads_dir(app: &AppHandle) -> PathBuf {
    app_data_root(app).join("downloads")
}

pub(crate) fn cache_filename(track_key: &str, model_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(track_key.as_bytes());
    hasher.update(b"::");
    hasher.update(model_id.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(32);
    for byte in &digest[..16] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    format!("{hex}.wav")
}

fn emit_progress(
    app: &AppHandle,
    track_key: &str,
    model_id: &str,
    stage: &str,
    percent: u32,
    message: &str,
) {
    let _ = app.emit(
        PROGRESS_EVENT_NAME,
        KaraokeProgressEvent {
            track_key: track_key.to_string(),
            model_id: model_id.to_string(),
            stage: stage.to_string(),
            percent: percent.min(100),
            message: message.to_string(),
        },
    );
}

#[cfg(not(target_os = "android"))]
struct OrtWheelSpec {
    wheel_url: &'static str,
    wheel_sha256: &'static str,
    main_zip_entry: &'static str,
    main_filename: &'static str,
    extra_entries: &'static [(&'static str, &'static str)],
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn ort_wheel_spec() -> Result<OrtWheelSpec, String> {
    Ok(OrtWheelSpec {
        wheel_url: "https://files.pythonhosted.org/packages/8c/60/16d219b8868cc8e8e51a68519873bdb9f5f24af080b62e917a13fff9989b/onnxruntime-1.22.0-cp312-cp312-manylinux_2_27_x86_64.manylinux_2_28_x86_64.whl",
        wheel_sha256: "6964a975731afc19dc3418fad8d4e08c48920144ff590149429a5ebe0d15fb3c",
        main_zip_entry: "onnxruntime/capi/libonnxruntime.so.1.22.0",
        main_filename: "libonnxruntime.so.1.22.0",
        extra_entries: &[(
            "onnxruntime/capi/libonnxruntime_providers_shared.so",
            "libonnxruntime_providers_shared.so",
        )],
    })
}

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn ort_wheel_spec() -> Result<OrtWheelSpec, String> {
    Ok(OrtWheelSpec {
        wheel_url: "https://files.pythonhosted.org/packages/03/79/36f910cd9fc96b444b0e728bba14607016079786adf032dae61f7c63b4aa/onnxruntime-1.22.0-cp312-cp312-manylinux_2_27_aarch64.manylinux_2_28_aarch64.whl",
        wheel_sha256: "c8601128eaef79b636152aea76ae6981b7c9fc81a618f584c15d78d42b310f1c",
        main_zip_entry: "onnxruntime/capi/libonnxruntime.so.1.22.0",
        main_filename: "libonnxruntime.so.1.22.0",
        extra_entries: &[(
            "onnxruntime/capi/libonnxruntime_providers_shared.so",
            "libonnxruntime_providers_shared.so",
        )],
    })
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn ort_wheel_spec() -> Result<OrtWheelSpec, String> {
    Ok(OrtWheelSpec {
        wheel_url: "https://files.pythonhosted.org/packages/36/b4/3f1c71ce1d3d21078a6a74c5483bfa2b07e41a8d2b8fb1e9993e6a26d8d3/onnxruntime-1.22.0-cp312-cp312-win_amd64.whl",
        wheel_sha256: "c0d534a43d1264d1273c2d4f00a5a588fa98d21117a3345b7104fa0bbcaadb9a",
        main_zip_entry: "onnxruntime/capi/onnxruntime.dll",
        main_filename: "onnxruntime.dll",
        extra_entries: &[(
            "onnxruntime/capi/onnxruntime_providers_shared.dll",
            "onnxruntime_providers_shared.dll",
        )],
    })
}

#[cfg(target_os = "macos")]
fn ort_wheel_spec() -> Result<OrtWheelSpec, String> {
    Ok(OrtWheelSpec {
        wheel_url: "https://files.pythonhosted.org/packages/4d/de/9162872c6e502e9ac8c99a98a8738b2fab408123d11de55022ac4f92562a/onnxruntime-1.22.0-cp312-cp312-macosx_13_0_universal2.whl",
        wheel_sha256: "f3c0380f53c1e72a41b3f4d6af2ccc01df2c17844072233442c3a7e74851ab97",
        main_zip_entry: "onnxruntime/capi/libonnxruntime.1.22.0.dylib",
        main_filename: "libonnxruntime.1.22.0.dylib",
        extra_entries: &[],
    })
}

#[cfg(not(any(
    target_os = "android",
    target_os = "macos",
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ),
    all(target_os = "windows", target_arch = "x86_64"),
)))]
fn ort_wheel_spec() -> Result<OrtWheelSpec, String> {
    Err("AI Karaoke ONNX Runtime is not supported on this CPU architecture".to_string())
}

fn resolved_ort_path(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "android")]
    {
        let _ = app;
        Ok(Some(PathBuf::from("libonnxruntime.so")))
    }
    #[cfg(not(target_os = "android"))]
    {
        let spec = ort_wheel_spec()?;
        let path = karaoke_runtime_dir(app).join(spec.main_filename);
        if path.is_file() && fs::metadata(&path).map_or(false, |m| m.len() > 1024 * 1024) {
            Ok(Some(path))
        } else {
            Ok(None)
        }
    }
}

async fn stream_download_to_file(
    app: &AppHandle,
    url: &str,
    dest_path: &Path,
    expected_bytes: Option<u64>,
    user_agent: Option<&str>,
    track_key: &str,
    model_id: &str,
    stage: &str,
    label: &str,
    cancel: &AtomicBool,
) -> Result<(), String> {
    is_cancelled(cancel)?;
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating directory: {e}"))?;
    }

    let client = crate::net::http_client_builder()
        .read_timeout(std::time::Duration::from_secs(120))
        .connect_timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Failed creating HTTP client: {e}"))?;

    let mut req = client.get(url);
    if let Some(ua) = user_agent {
        req = req.header(reqwest::header::USER_AGENT, ua);
    }

    let mut resp = req
        .send()
        .await
        .map_err(|e| format!("Download failed for {label}: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Download returned HTTP {} for {label}",
            resp.status()
        ));
    }

    let total_bytes = resp.content_length().or(expected_bytes).unwrap_or(0);
    let tmp_path = dest_path.with_extension("tmp");
    let mut file = tokio::fs::File::create(&tmp_path)
        .await
        .map_err(|e| format!("Failed creating temp file {}: {e}", tmp_path.display()))?;

    let mut downloaded: u64 = 0;
    let mut last_percent: u32 = u32::MAX;
    let mut last_emit = Instant::now();

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Stream read error for {label}: {e}"))?
    {
        if cancel.load(Ordering::SeqCst) {
            drop(file);
            let _ = fs::remove_file(&tmp_path);
            return Err("Cancelled".to_string());
        }
        tokio::io::AsyncWriteExt::write_all(&mut file, &chunk)
            .await
            .map_err(|e| format!("Failed writing {}: {e}", tmp_path.display()))?;
        downloaded += chunk.len() as u64;

        let percent = if total_bytes > 0 {
            ((downloaded * 100) / total_bytes).min(100) as u32
        } else {
            0
        };

        if !stage.is_empty()
            && (percent != last_percent
                && (percent % 2 == 0 || last_emit.elapsed().as_millis() >= 250))
        {
            last_percent = percent;
            last_emit = Instant::now();
            let mb_done = downloaded as f64 / (1024.0 * 1024.0);
            let msg = if total_bytes > 0 {
                let mb_total = total_bytes as f64 / (1024.0 * 1024.0);
                format!("{label} ({mb_done:.1} / {mb_total:.1} MB)")
            } else {
                format!("{label} ({mb_done:.1} MB)")
            };
            emit_progress(app, track_key, model_id, stage, percent, &msg);
        }
    }

    tokio::io::AsyncWriteExt::flush(&mut file)
        .await
        .map_err(|e| format!("Flush error for {label}: {e}"))?;
    drop(file);

    fs::rename(&tmp_path, dest_path)
        .map_err(|e| format!("Failed committing {}: {e}", dest_path.display()))?;
    Ok(())
}

async fn ensure_ort_runtime(
    app: &AppHandle,
    track_key: &str,
    model_id: &str,
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    {
        let _ = (app, track_key, model_id, cancel);
        return Ok(PathBuf::from("libonnxruntime.so"));
    }

    #[cfg(not(target_os = "android"))]
    {
        if let Some(existing) = resolved_ort_path(app)? {
            return Ok(existing);
        }

        let _setup_guard = runtime_setup_lock().lock().await;
        if let Some(existing) = resolved_ort_path(app)? {
            return Ok(existing);
        }

        let spec = ort_wheel_spec()?;
        let runtime_dir = karaoke_runtime_dir(app);
        fs::create_dir_all(&runtime_dir)
            .map_err(|e| format!("Failed creating runtime dir: {e}"))?;

        let wheel_tmp = runtime_dir.join("ort.whl");
        emit_progress(
            app,
            track_key,
            model_id,
            "downloading_runtime",
            0,
            "Downloading ONNX Runtime 1.22.0...",
        );

        let dl_result = stream_download_to_file(
            app,
            spec.wheel_url,
            &wheel_tmp,
            None,
            Some("nuclear-karaoke-ai/1.0"),
            track_key,
            model_id,
            "downloading_runtime",
            "Downloading ONNX Runtime 1.22.0",
            cancel,
        )
        .await;

        if let Err(err) = dl_result {
            let _ = fs::remove_file(&wheel_tmp);
            return Err(err);
        }

        // The runtime is a native library loaded into this process, so
        // verify it against the PyPI-published SHA-256 before extracting.
        let actual = sha256_hex_file(&wheel_tmp)?;
        if !actual.eq_ignore_ascii_case(spec.wheel_sha256) {
            let _ = fs::remove_file(&wheel_tmp);
            return Err(format!(
                "ONNX Runtime download failed integrity check (expected {}, got {actual})",
                spec.wheel_sha256
            ));
        }

        let wheel_extract_path = wheel_tmp.clone();
        let runtime_dir_clone = runtime_dir.clone();
        let extract_result = tokio::task::spawn_blocking(move || -> Result<PathBuf, String> {
            let file = File::open(&wheel_extract_path)
                .map_err(|e| format!("Failed opening ORT wheel: {e}"))?;
            let mut archive = zip::ZipArchive::new(file)
                .map_err(|e| format!("Invalid ORT wheel archive: {e}"))?;

            let mut entries = vec![(spec.main_zip_entry, spec.main_filename, true)];
            for &(zip_entry, out_name) in spec.extra_entries {
                entries.push((zip_entry, out_name, false));
            }

            let mut extracted_main: Option<PathBuf> = None;
            for (zip_entry, out_name, required) in entries {
                let Ok(mut entry) = archive.by_name(zip_entry) else {
                    if required {
                        return Err(format!("Missing {zip_entry} in ONNX Runtime wheel"));
                    }
                    continue;
                };
                let out_path = runtime_dir_clone.join(out_name);
                let tmp_out = runtime_dir_clone.join(format!("{out_name}.tmp"));
                let mut out_file = File::create(&tmp_out)
                    .map_err(|e| format!("Failed creating {}: {e}", tmp_out.display()))?;
                std::io::copy(&mut entry, &mut out_file)
                    .map_err(|e| format!("Failed extracting {out_name}: {e}"))?;
                out_file
                    .flush()
                    .map_err(|e| format!("Flush error for {out_name}: {e}"))?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&tmp_out, fs::Permissions::from_mode(0o755));
                }
                fs::rename(&tmp_out, &out_path)
                    .map_err(|e| format!("Failed placing {out_name}: {e}"))?;
                if required {
                    extracted_main = Some(out_path);
                }
            }

            extracted_main.ok_or_else(|| "ONNX Runtime library was not extracted".to_string())
        })
        .await
        .map_err(|e| format!("Runtime extraction task panicked: {e}"))?;

        let _ = fs::remove_file(&wheel_tmp);
        extract_result
    }
}

async fn ensure_model_file(
    app: &AppHandle,
    spec: &ModelSpec,
    track_key: &str,
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    let model_path = karaoke_models_dir(app).join(spec.filename);
    if model_path.is_file()
        && fs::metadata(&model_path).map_or(false, |m| m.len() >= spec.size_bytes)
    {
        return Ok(model_path);
    }

    let _setup_guard = runtime_setup_lock().lock().await;
    if model_path.is_file()
        && fs::metadata(&model_path).map_or(false, |m| m.len() >= spec.size_bytes)
    {
        return Ok(model_path);
    }

    emit_progress(
        app,
        track_key,
        spec.id,
        "downloading_model",
        0,
        &format!("Downloading {}...", spec.name),
    );

    stream_download_to_file(
        app,
        spec.url,
        &model_path,
        Some(spec.size_bytes),
        Some("nuclear-karaoke-ai/1.0"),
        track_key,
        spec.id,
        "downloading_model",
        &format!("Downloading {}", spec.name),
        cancel,
    )
    .await?;

    Ok(model_path)
}

fn sha256_hex_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("Failed opening {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("Read error: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn ensure_ort_initialized(runtime_path: &Path) -> Result<(), String> {
    let mut guard = ort_init_lock()
        .lock()
        .map_err(|_| "ORT init mutex poisoned".to_string())?;
    if guard.is_some() {
        return Ok(());
    }

    let path_str = runtime_path.to_string_lossy().into_owned();
    ort::init_from(path_str)
        .commit()
        .map_err(|e| format!("Failed initializing ONNX Runtime: {e}"))?;
    *guard = Some(runtime_path.to_path_buf());
    Ok(())
}

enum InputAudioSource {
    ExistingFile(PathBuf),
    TempFile(tempfile::NamedTempFile),
}

impl InputAudioSource {
    fn path(&self) -> &Path {
        match self {
            Self::ExistingFile(path) => path,
            Self::TempFile(tmp) => tmp.path(),
        }
    }
}

async fn acquire_audio_input(
    app: &AppHandle,
    source_url: &str,
    track_key: &str,
    model_id: &str,
    cancel: &AtomicBool,
) -> Result<InputAudioSource, String> {
    is_cancelled(cancel)?;

    if let Some(local_tail) = source_url.strip_prefix("http://127.0.0.1:") {
        if let Some(idx) = local_tail.find("/local/") {
            let raw_name = &local_tail[idx + "/local/".len()..];
            let encoded_name = raw_name.split(['?', '#']).next().unwrap_or("");
            let decoded_name =
                percent_encoding::percent_decode_str(encoded_name).decode_utf8_lossy();
            let safe_name = Path::new(decoded_name.as_ref())
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if !safe_name.is_empty() {
                let candidate = downloads_dir(app).join(safe_name);
                if candidate.is_file() {
                    return Ok(InputAudioSource::ExistingFile(candidate));
                }
            }
        }
    }

    if let Some(raw_file) = source_url.strip_prefix("file://") {
        let decoded = percent_encoding::percent_decode_str(
            raw_file.split(['?', '#']).next().unwrap_or(raw_file),
        )
        .decode_utf8()
        .map_err(|e| format!("Invalid local audio path encoding: {e}"))?;
        let candidate = PathBuf::from(decoded.as_ref());
        const AUDIO_EXTS: &[&str] = &[
            "mp3", "flac", "m4a", "aac", "ogg", "oga", "opus", "wav", "webm",
        ];
        let is_audio = candidate
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| AUDIO_EXTS.contains(&e.to_ascii_lowercase().as_str()));
        if !is_audio {
            return Err("Only local audio files can be used for Karaoke AI".to_string());
        }
        if candidate.is_file() {
            return Ok(InputAudioSource::ExistingFile(candidate));
        }
        return Err(format!(
            "Local audio file not found: {}",
            candidate.display()
        ));
    }

    let tmp = tempfile::NamedTempFile::new()
        .map_err(|e| format!("Failed allocating temp audio file: {e}"))?;
    let tmp_path = tmp.path().to_path_buf();

    let ua = crate::stream_server::user_agent_for_url(source_url);
    stream_download_to_file(
        app,
        source_url,
        &tmp_path,
        None,
        Some(ua),
        track_key,
        model_id,
        "decoding",
        "Downloading track audio",
        cancel,
    )
    .await?;

    Ok(InputAudioSource::TempFile(tmp))
}

fn decode_with_symphonia(
    path: &Path,
    cancel: &AtomicBool,
) -> Result<(Vec<f32>, Vec<f32>, u32), String> {
    let file = File::open(path).map_err(|e| format!("Failed opening audio file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("Unsupported or unreadable audio container: {e}"))?;

    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| "No playable audio track found".to_string())?;
    let track_id = track.id;
    let initial_sample_rate = track.codec_params.sample_rate;

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Unsupported audio codec: {e}"))?;

    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut detected_rate = initial_sample_rate.unwrap_or(TARGET_SAMPLE_RATE);
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        is_cancelled(cancel)?;
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(err) => {
                if left.is_empty() {
                    return Err(format!("Failed reading audio stream: {err}"));
                }
                break;
            }
        };

        if packet.track_id() != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(err) => return Err(format!("Audio decode error: {err}")),
        };

        let spec = *decoded.spec();
        detected_rate = spec.rate;
        let channels = spec.channels.count();
        if channels == 0 {
            continue;
        }

        let buf = sample_buf
            .get_or_insert_with(|| SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
        if buf.capacity() < decoded.capacity() * channels {
            *buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        let samples = buf.samples();

        for frame in samples.chunks_exact(channels) {
            let l = frame[0];
            let r = if channels >= 2 { frame[1] } else { frame[0] };
            left.push(l);
            right.push(r);
        }
    }

    if left.is_empty() {
        return Err("Decoded audio contained 0 samples".to_string());
    }

    Ok((left, right, detected_rate))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn decode_with_ffmpeg(
    path: &Path,
    cancel: &AtomicBool,
) -> Result<(Vec<f32>, Vec<f32>, u32), String> {
    use std::process::{Command, Stdio};

    is_cancelled(cancel)?;
    let mut child = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-i",
            &path.to_string_lossy(),
            "-f",
            "f32le",
            "-ac",
            "2",
            "-ar",
            "44100",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed launching ffmpeg fallback: {e}"))?;

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Missing ffmpeg stdout".to_string())?;
    let mut raw_bytes = Vec::new();
    let mut chunk = [0u8; 65_536];

    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cancelled".to_string());
        }
        let n = stdout
            .read(&mut chunk)
            .map_err(|e| format!("Failed reading ffmpeg output: {e}"))?;
        if n == 0 {
            break;
        }
        raw_bytes.extend_from_slice(&chunk[..n]);
    }

    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for ffmpeg: {e}"))?;
    if !status.success() {
        return Err(format!("ffmpeg decode exited with {status}"));
    }

    let frame_count = raw_bytes.len() / 8;
    if frame_count == 0 {
        return Err("ffmpeg produced empty audio".to_string());
    }

    let mut left = Vec::with_capacity(frame_count);
    let mut right = Vec::with_capacity(frame_count);
    for frame in raw_bytes.chunks_exact(8) {
        left.push(f32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]));
        right.push(f32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]));
    }

    Ok((left, right, TARGET_SAMPLE_RATE))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn decode_with_ffmpeg(
    _path: &Path,
    _cancel: &AtomicBool,
) -> Result<(Vec<f32>, Vec<f32>, u32), String> {
    Err("Audio format is not supported by symphonia on this platform".to_string())
}

fn cubic_sample(samples: &[f32], pos: f64) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let max_idx = (samples.len() - 1) as isize;
    let i1 = pos.floor() as isize;
    let t = (pos - i1 as f64) as f32;
    let get = |idx: isize| samples[idx.clamp(0, max_idx) as usize];

    let y0 = get(i1 - 1);
    let y1 = get(i1);
    let y2 = get(i1 + 1);
    let y3 = get(i1 + 2);

    // Catmull-Rom 4-point cubic interpolation
    let a0 = -0.5 * y0 + 1.5 * y1 - 1.5 * y2 + 0.5 * y3;
    let a1 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let a2 = -0.5 * y0 + 0.5 * y2;
    let a3 = y1;
    ((a0 * t + a1) * t + a2) * t + a3
}

pub(crate) fn resample_cubic_planar(
    left: &[f32],
    right: &[f32],
    src_rate: u32,
    dst_rate: u32,
) -> (Vec<f32>, Vec<f32>) {
    if src_rate == dst_rate || src_rate == 0 || left.is_empty() {
        return (left.to_vec(), right.to_vec());
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((left.len() as f64) * (dst_rate as f64 / src_rate as f64))
        .round()
        .max(1.0) as usize;
    let mut out_l = Vec::with_capacity(out_len);
    let mut out_r = Vec::with_capacity(out_len);

    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        out_l.push(cubic_sample(left, src_pos));
        out_r.push(cubic_sample(right, src_pos));
    }
    (out_l, out_r)
}

fn reflect_index(idx: isize, len: usize) -> usize {
    if len <= 1 {
        return 0;
    }
    let period = (len - 1) as isize;
    let mut k = idx;
    while k < 0 || k >= len as isize {
        if k < 0 {
            k = -k;
        }
        if k >= len as isize {
            k = 2 * period - k;
        }
    }
    k as usize
}

struct MdxProcessor {
    n_fft: usize,
    dim_f: usize,
    dim_t: usize,
    hop_length: usize,
    trim: usize,
    chunk_size: usize,
    gen_size: usize,
    hann_periodic: Vec<f32>,
    fft_forward: Arc<dyn Fft<f32>>,
    fft_inverse: Arc<dyn Fft<f32>>,
}

impl MdxProcessor {
    fn new(n_fft: usize, dim_f: usize, dim_t: usize, hop_length: usize) -> Self {
        let trim = n_fft / 2;
        let chunk_size = hop_length * (dim_t - 1);
        let gen_size = chunk_size - 2 * trim;
        let hann_periodic = (0..n_fft)
            .map(|k| 0.5 * (1.0 - (2.0 * PI * k as f32 / n_fft as f32).cos()))
            .collect();
        let mut planner = FftPlanner::<f32>::new();
        let fft_forward = planner.plan_fft_forward(n_fft);
        let fft_inverse = planner.plan_fft_inverse(n_fft);

        Self {
            n_fft,
            dim_f,
            dim_t,
            hop_length,
            trim,
            chunk_size,
            gen_size,
            hann_periodic,
            fft_forward,
            fft_inverse,
        }
    }

    fn stft_channel_into(&self, chunk: &[f32], re_out: &mut [f32], im_out: &mut [f32]) {
        let padded_len = self.chunk_size + self.n_fft;
        let mut padded = vec![0.0f32; padded_len];
        for i in 0..padded_len {
            let src_idx = reflect_index(i as isize - self.trim as isize, chunk.len());
            padded[i] = chunk[src_idx];
        }

        let mut buf = vec![Complex::new(0.0f32, 0.0f32); self.n_fft];
        for t in 0..self.dim_t {
            let offset = t * self.hop_length;
            for k in 0..self.n_fft {
                buf[k] = Complex::new(padded[offset + k] * self.hann_periodic[k], 0.0);
            }
            self.fft_forward.process(&mut buf);

            for f in 0..self.dim_f {
                let dst = f * self.dim_t + t;
                if f < 3 {
                    re_out[dst] = 0.0;
                    im_out[dst] = 0.0;
                } else {
                    re_out[dst] = buf[f].re;
                    im_out[dst] = buf[f].im;
                }
            }
        }
    }

    fn istft_channel(&self, re_in: &[f32], im_in: &[f32]) -> Vec<f32> {
        let out_total = self.chunk_size + self.n_fft;
        let mut out_acc = vec![0.0f32; out_total];
        let mut wsum_acc = vec![0.0f32; out_total];
        let mut buf = vec![Complex::new(0.0f32, 0.0f32); self.n_fft];
        let half = self.n_fft / 2;
        let inv_n = 1.0 / self.n_fft as f32;

        for t in 0..self.dim_t {
            buf[0] = if self.dim_f > 0 {
                Complex::new(re_in[t], 0.0)
            } else {
                Complex::new(0.0, 0.0)
            };

            for f in 1..half {
                let c = if f < self.dim_f {
                    let idx = f * self.dim_t + t;
                    Complex::new(re_in[idx], im_in[idx])
                } else {
                    Complex::new(0.0, 0.0)
                };
                buf[f] = c;
                buf[self.n_fft - f] = c.conj();
            }

            buf[half] = if half < self.dim_f {
                let idx = half * self.dim_t + t;
                Complex::new(re_in[idx], 0.0)
            } else {
                Complex::new(0.0, 0.0)
            };

            self.fft_inverse.process(&mut buf);

            let offset = t * self.hop_length;
            for k in 0..self.n_fft {
                let win = self.hann_periodic[k];
                out_acc[offset + k] += buf[k].re * inv_n * win;
                wsum_acc[offset + k] += win * win;
            }
        }

        let mut out = Vec::with_capacity(self.chunk_size);
        for i in 0..self.chunk_size {
            let idx = self.trim + i;
            let denom = wsum_acc[idx];
            out.push(if denom > 1e-8 {
                out_acc[idx] / denom
            } else {
                0.0
            });
        }
        out
    }

    fn build_input_tensor(&self, chunk_l: &[f32], chunk_r: &[f32]) -> Vec<f32> {
        let plane_len = self.dim_f * self.dim_t;
        let mut tensor = vec![0.0f32; 4 * plane_len];
        let (l_planes, r_planes) = tensor.split_at_mut(2 * plane_len);
        let (l_re, l_im) = l_planes.split_at_mut(plane_len);
        let (r_re, r_im) = r_planes.split_at_mut(plane_len);
        self.stft_channel_into(chunk_l, l_re, l_im);
        self.stft_channel_into(chunk_r, r_re, r_im);
        tensor
    }

    fn decode_output_tensor(&self, output_data: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let plane_len = self.dim_f * self.dim_t;
        let l_re = &output_data[0..plane_len];
        let l_im = &output_data[plane_len..2 * plane_len];
        let r_re = &output_data[2 * plane_len..3 * plane_len];
        let r_im = &output_data[3 * plane_len..4 * plane_len];
        (
            self.istft_channel(l_re, l_im),
            self.istft_channel(r_re, r_im),
        )
    }

    fn demix_stereo<F>(
        &self,
        left_in: &[f32],
        right_in: &[f32],
        cancel: &AtomicBool,
        mut run_model: F,
    ) -> Result<(Vec<f32>, Vec<f32>), String>
    where
        F: FnMut(Vec<f32>, usize, usize) -> Result<Vec<f32>, String>,
    {
        let mix_len = left_in.len().min(right_in.len());
        if mix_len == 0 {
            return Ok((Vec::new(), Vec::new()));
        }

        let peak = left_in[..mix_len]
            .iter()
            .chain(right_in[..mix_len].iter())
            .fold(0.0f32, |acc, &v| acc.max(v.abs()));
        let norm_scale = if peak > 1e-6 { 1.0 / peak } else { 1.0 };
        let inv_scale = if peak > 1e-6 { peak } else { 1.0 };

        let pad = self.gen_size + self.trim - (mix_len % self.gen_size);
        let mixture_len = self.trim + mix_len + pad;

        let mut mix_l = Vec::with_capacity(mixture_len);
        let mut mix_r = Vec::with_capacity(mixture_len);
        mix_l.resize(self.trim, 0.0);
        mix_r.resize(self.trim, 0.0);
        for i in 0..mix_len {
            mix_l.push(left_in[i] * norm_scale);
            mix_r.push(right_in[i] * norm_scale);
        }
        mix_l.resize(mixture_len, 0.0);
        mix_r.resize(mixture_len, 0.0);

        let step = ((1.0 - CHUNK_OVERLAP) * self.chunk_size as f64)
            .round()
            .max(1.0) as usize;
        let total_chunks = mixture_len.div_ceil(step);

        let mut acc_l = vec![0.0f32; mixture_len];
        let mut acc_r = vec![0.0f32; mixture_len];
        let mut divider = vec![0.0f32; mixture_len];
        let mut chunk_l = vec![0.0f32; self.chunk_size];
        let mut chunk_r = vec![0.0f32; self.chunk_size];

        for (chunk_idx, start) in (0..mixture_len).step_by(step).enumerate() {
            is_cancelled(cancel)?;
            let end = (start + self.chunk_size).min(mixture_len);
            let actual_len = end - start;

            chunk_l.fill(0.0);
            chunk_r.fill(0.0);
            chunk_l[..actual_len].copy_from_slice(&mix_l[start..end]);
            chunk_r[..actual_len].copy_from_slice(&mix_r[start..end]);

            let input_tensor = self.build_input_tensor(&chunk_l, &chunk_r);
            let output_tensor = run_model(input_tensor, chunk_idx + 1, total_chunks)?;
            let (out_l, out_r) = self.decode_output_tensor(&output_tensor);

            for i in 0..actual_len {
                let win = if actual_len > 1 {
                    0.5 * (1.0 - (2.0 * PI * i as f32 / (actual_len - 1) as f32).cos())
                } else {
                    1.0
                };
                acc_l[start + i] += out_l[i] * win;
                acc_r[start + i] += out_r[i] * win;
                divider[start + i] += win;
            }
        }

        let mut final_l = Vec::with_capacity(mix_len);
        let mut final_r = Vec::with_capacity(mix_len);
        for i in 0..mix_len {
            let idx = self.trim + i;
            let div = divider[idx];
            if div > 1e-6 {
                final_l.push((acc_l[idx] / div) * inv_scale);
                final_r.push((acc_r[idx] / div) * inv_scale);
            } else {
                final_l.push(0.0);
                final_r.push(0.0);
            }
        }
        Ok((final_l, final_r))
    }
}

pub(crate) fn write_wav_16bit_stereo(
    path: &Path,
    left: &[f32],
    right: &[f32],
    sample_rate: u32,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating cache dir: {e}"))?;
    }
    let sample_count = left.len().min(right.len());
    let data_bytes = (sample_count as u32)
        .checked_mul(4)
        .ok_or_else(|| "WAV output exceeds 4 GB RIFF limit".to_string())?;
    let riff_size = 36u32
        .checked_add(data_bytes)
        .ok_or_else(|| "WAV output exceeds 4 GB RIFF limit".to_string())?;

    let tmp_path = path.with_extension("wav.tmp");
    {
        let file = File::create(&tmp_path)
            .map_err(|e| format!("Failed creating WAV file {}: {e}", tmp_path.display()))?;
        let mut writer = BufWriter::new(file);

        let byte_rate = sample_rate * 4;
        writer.write_all(b"RIFF").map_err(|e| e.to_string())?;
        writer
            .write_all(&riff_size.to_le_bytes())
            .map_err(|e| e.to_string())?;
        writer.write_all(b"WAVE").map_err(|e| e.to_string())?;
        writer.write_all(b"fmt ").map_err(|e| e.to_string())?;
        writer
            .write_all(&16u32.to_le_bytes())
            .map_err(|e| e.to_string())?;
        writer
            .write_all(&1u16.to_le_bytes())
            .map_err(|e| e.to_string())?; // PCM
        writer
            .write_all(&2u16.to_le_bytes())
            .map_err(|e| e.to_string())?; // stereo
        writer
            .write_all(&sample_rate.to_le_bytes())
            .map_err(|e| e.to_string())?;
        writer
            .write_all(&byte_rate.to_le_bytes())
            .map_err(|e| e.to_string())?;
        writer
            .write_all(&4u16.to_le_bytes())
            .map_err(|e| e.to_string())?; // block align
        writer
            .write_all(&16u16.to_le_bytes())
            .map_err(|e| e.to_string())?; // bits per sample
        writer.write_all(b"data").map_err(|e| e.to_string())?;
        writer
            .write_all(&data_bytes.to_le_bytes())
            .map_err(|e| e.to_string())?;

        for i in 0..sample_count {
            let l_i16 = (left[i].clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
            let r_i16 = (right[i].clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
            writer
                .write_all(&l_i16.to_le_bytes())
                .map_err(|e| e.to_string())?;
            writer
                .write_all(&r_i16.to_le_bytes())
                .map_err(|e| e.to_string())?;
        }
        writer.flush().map_err(|e| e.to_string())?;
    }

    fs::rename(&tmp_path, path)
        .map_err(|e| format!("Failed saving WAV file {}: {e}", path.display()))?;
    Ok(())
}

fn cache_stats(cache_dir: &Path) -> (u32, u64) {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return (0, 0);
    };
    let mut count: u32 = 0;
    let mut bytes: u64 = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("wav") {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    count += 1;
                    bytes += meta.len();
                }
            }
        }
    }
    (count, bytes)
}

fn prune_cache(cache_dir: &Path, protect_filename: Option<&str>) {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    let mut files = Vec::new();
    let mut total_bytes: u64 = 0;

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("wav") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let len = meta.len();
        let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        total_bytes += len;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        files.push((mtime, len, path, name));
    }

    files.sort_by_key(|(mtime, _, _, _)| *mtime);
    let mut count = files.len();

    for (_, len, path, name) in files {
        if total_bytes <= MAX_CACHE_BYTES && count <= MAX_CACHE_FILES {
            break;
        }
        if protect_filename.is_some_and(|p| p == name) {
            continue;
        }
        if fs::remove_file(&path).is_ok() {
            total_bytes = total_bytes.saturating_sub(len);
            count = count.saturating_sub(1);
        }
    }
}

fn run_inference_blocking(
    app: &AppHandle,
    spec: &ModelSpec,
    runtime_path: &Path,
    model_path: &Path,
    audio_path: &Path,
    output_wav: &Path,
    track_key: &str,
    cancel: &AtomicBool,
) -> Result<(), String> {
    is_cancelled(cancel)?;
    emit_progress(
        app,
        track_key,
        spec.id,
        "decoding",
        5,
        "Decoding track audio...",
    );

    let (raw_l, raw_r, sample_rate) =
        decode_with_symphonia(audio_path, cancel).or_else(|sym_err| {
            decode_with_ffmpeg(audio_path, cancel)
                .map_err(|ff_err| format!("{sym_err} (ffmpeg: {ff_err})"))
        })?;

    is_cancelled(cancel)?;
    let (pcm_l, pcm_r) = resample_cubic_planar(&raw_l, &raw_r, sample_rate, TARGET_SAMPLE_RATE);

    ensure_ort_initialized(runtime_path)?;
    is_cancelled(cancel)?;

    let processor = MdxProcessor::new(spec.n_fft, spec.dim_f, spec.dim_t, spec.hop_length);
    let expected_len = 4 * spec.dim_f * spec.dim_t;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 4))
        .unwrap_or(2);

    let mut cache_guard = session_cache_lock()
        .lock()
        .map_err(|_| "AI session mutex poisoned".to_string())?;
    let need_load = cache_guard
        .as_ref()
        .map_or(true, |cached| cached.model_id != spec.id);
    if need_load {
        *cache_guard = None;
        let session = Session::builder()
            .map_err(|e| format!("Failed creating ONNX session builder: {e}"))?
            .with_intra_threads(threads)
            .map_err(|e| format!("Failed configuring ONNX threads: {e}"))?
            .commit_from_file(model_path)
            .map_err(|e| format!("Failed loading AI model {}: {e}", spec.filename))?;
        *cache_guard = Some(CachedSession {
            model_id: spec.id.to_string(),
            session,
        });
    }

    let cached_session = cache_guard
        .as_mut()
        .ok_or_else(|| "AI session unavailable".to_string())?;

    emit_progress(
        app,
        track_key,
        spec.id,
        "separating",
        10,
        "Separating vocals with AI Studio...",
    );

    let (inst_l, inst_r) = processor.demix_stereo(
        &pcm_l,
        &pcm_r,
        cancel,
        |input_vec, chunk_idx, total_chunks| {
            let pct = 10 + ((chunk_idx as u32 * 85) / total_chunks.max(1) as u32).min(85);
            emit_progress(
                app,
                track_key,
                spec.id,
                "separating",
                pct,
                &format!("Separating vocals ({chunk_idx}/{total_chunks})..."),
            );

            let input_tensor = Tensor::from_array(([1usize, 4, spec.dim_f, spec.dim_t], input_vec))
                .map_err(|e| format!("Failed creating ONNX input tensor: {e}"))?;

            let outputs = cached_session
                .session
                .run(ort::inputs![input_tensor])
                .map_err(|e| format!("ONNX inference error: {e}"))?;

            let (_shape, out_slice) = outputs[0]
                .try_extract_tensor::<f32>()
                .map_err(|e| format!("Failed reading ONNX output tensor: {e}"))?;
            if out_slice.len() != expected_len {
                return Err(format!(
                    "Unexpected AI model output size: expected {expected_len}, got {}",
                    out_slice.len()
                ));
            }
            Ok(out_slice.to_vec())
        },
    )?;

    is_cancelled(cancel)?;
    emit_progress(
        app,
        track_key,
        spec.id,
        "writing",
        97,
        "Finalizing studio instrumental...",
    );
    write_wav_16bit_stereo(output_wav, &inst_l, &inst_r, TARGET_SAMPLE_RATE)?;
    Ok(())
}

fn build_status(app: &AppHandle) -> Result<KaraokeAiStatus, String> {
    let runtime_path = resolved_ort_path(app)?;
    let models_dir = karaoke_models_dir(app);
    let models = MODEL_SPECS
        .iter()
        .map(|spec| {
            let path = models_dir.join(spec.filename);
            let installed =
                path.is_file() && fs::metadata(&path).map_or(false, |m| m.len() >= spec.size_bytes);
            KaraokeModelInfo {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                description: spec.description.to_string(),
                size_bytes: spec.size_bytes as f64,
                installed,
            }
        })
        .collect();

    let (cache_count, cache_bytes) = cache_stats(&karaoke_cache_dir(app));
    let active_job_track_key = active_job_lock()
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|j| j.track_key.clone()));

    Ok(KaraokeAiStatus {
        runtime_installed: runtime_path.is_some(),
        runtime_path: runtime_path.map(|p| p.to_string_lossy().into_owned()),
        models,
        cache_count,
        cache_bytes: cache_bytes as f64,
        active_job_track_key,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn karaoke_ai_status(app: AppHandle) -> Result<KaraokeAiStatus, String> {
    build_status(&app)
}

#[tauri::command]
#[specta::specta]
pub async fn karaoke_ai_ensure_ready(
    app: AppHandle,
    model_id: String,
) -> Result<KaraokeAiStatus, String> {
    let spec = find_model_spec(&model_id)?;
    let cancel = Arc::new(AtomicBool::new(false));
    ensure_ort_runtime(&app, "", spec.id, &cancel).await?;
    ensure_model_file(&app, spec, "", &cancel).await?;
    build_status(&app)
}

#[tauri::command]
#[specta::specta]
pub async fn karaoke_ai_separate_track(
    app: AppHandle,
    track_key: String,
    source_url: String,
    model_id: String,
) -> Result<KaraokeSeparateResult, String> {
    let spec = find_model_spec(&model_id)?;
    let (cancel, _guard) = begin_active_job(&track_key);

    let cache_dir = karaoke_cache_dir(&app);
    fs::create_dir_all(&cache_dir).map_err(|e| format!("Failed creating cache dir: {e}"))?;
    let filename = cache_filename(&track_key, spec.id);
    let output_wav = cache_dir.join(&filename);
    let url_path = format!("/karaoke/{filename}");

    if output_wav.is_file() && fs::metadata(&output_wav).map_or(false, |m| m.len() > 44) {
        emit_progress(
            &app,
            &track_key,
            spec.id,
            "ready",
            100,
            "AI Instrumental ready (cached)",
        );
        return Ok(KaraokeSeparateResult {
            filename,
            url_path,
            cached: true,
            model_id: spec.id.to_string(),
        });
    }

    let result: Result<KaraokeSeparateResult, String> = async {
        let runtime_path = ensure_ort_runtime(&app, &track_key, spec.id, &cancel).await?;
        let model_path = ensure_model_file(&app, spec, &track_key, &cancel).await?;
        let input_audio =
            acquire_audio_input(&app, &source_url, &track_key, spec.id, &cancel).await?;

        let app_clone = app.clone();
        let output_clone = output_wav.clone();
        let track_clone = track_key.clone();
        let cancel_clone = Arc::clone(&cancel);

        tokio::task::spawn_blocking(move || {
            let _keep_alive = &input_audio;
            run_inference_blocking(
                &app_clone,
                spec,
                &runtime_path,
                &model_path,
                input_audio.path(),
                &output_clone,
                &track_clone,
                &cancel_clone,
            )
        })
        .await
        .map_err(|e| format!("Vocal separation worker crashed: {e}"))??;

        prune_cache(&cache_dir, Some(&filename));
        emit_progress(
            &app,
            &track_key,
            spec.id,
            "ready",
            100,
            "AI Instrumental ready",
        );

        Ok(KaraokeSeparateResult {
            filename,
            url_path,
            cached: false,
            model_id: spec.id.to_string(),
        })
    }
    .await;

    if let Err(ref err) = result {
        if err == "Cancelled" {
            emit_progress(&app, &track_key, spec.id, "cancelled", 0, "Cancelled");
        } else {
            emit_progress(&app, &track_key, spec.id, "error", 0, err);
        }
    }

    result
}

#[tauri::command]
#[specta::specta]
pub async fn karaoke_ai_cancel() -> Result<(), String> {
    let mut guard = active_job_lock()
        .lock()
        .map_err(|_| "Active job mutex poisoned".to_string())?;
    if let Some(job) = guard.take() {
        job.cancel.store(true, Ordering::SeqCst);
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn karaoke_ai_clear_cache(app: AppHandle) -> Result<f64, String> {
    let cache_dir = karaoke_cache_dir(&app);
    let mut removed_bytes: u64 = 0;
    let protected: HashSet<String> = HashSet::new();
    let _ = protected;

    if let Ok(entries) = fs::read_dir(&cache_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("wav") {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_file() && fs::remove_file(&path).is_ok() {
                        removed_bytes += meta.len();
                    }
                }
            }
        }
    }
    Ok(removed_bytes as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stft_istft_roundtrip_is_exact() {
        for &(n_fft, dim_f, dim_t, hop) in &[
            (6144usize, 3072usize, 256usize, 1024usize),
            (5120usize, 2048usize, 256usize, 1024usize),
        ] {
            let proc = MdxProcessor::new(n_fft, dim_f, dim_t, hop);
            let mut l = Vec::with_capacity(proc.chunk_size);
            let mut r = Vec::with_capacity(proc.chunk_size);
            for i in 0..proc.chunk_size {
                let t = i as f32 / TARGET_SAMPLE_RATE as f32;
                // Frequencies strictly above 3-bin highpass (>= 25 Hz) and below KARA_2 cutoff (< 16 kHz)
                l.push(0.5 * (2.0 * PI * 440.0 * t).sin() + 0.25 * (2.0 * PI * 2200.0 * t).cos());
                r.push(0.4 * (2.0 * PI * 880.0 * t).sin() + 0.3 * (2.0 * PI * 4400.0 * t).sin());
            }

            let packed = proc.build_input_tensor(&l, &r);
            let (rec_l, rec_r) = proc.decode_output_tensor(&packed);
            assert_eq!(rec_l.len(), l.len());
            assert_eq!(rec_r.len(), r.len());

            // Check interior error away from boundaries
            let margin = n_fft;
            let mut mse = 0.0f64;
            let count = (l.len() - 2 * margin) as f64;
            for i in margin..(l.len() - margin) {
                let dl = (l[i] - rec_l[i]) as f64;
                let dr = (r[i] - rec_r[i]) as f64;
                mse += dl * dl + dr * dr;
            }
            let rms = (mse / (2.0 * count)).sqrt();
            assert!(
                rms < 5e-4,
                "n_fft={n_fft} roundtrip RMS error too high: {rms}"
            );
        }
    }

    #[test]
    fn wav_header_and_samples_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test_inst.wav");
        let left = vec![0.0, 0.5, -0.5, 1.0, -1.0];
        let right = vec![0.25, -0.25, 0.75, -0.75, 0.0];

        write_wav_16bit_stereo(&path, &left, &right, TARGET_SAMPLE_RATE).unwrap();

        let bytes = fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[36..40], b"data");
        assert_eq!(bytes.len(), 44 + left.len() * 4);
        assert_eq!(
            u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
            TARGET_SAMPLE_RATE
        );
        let sample_l1 = i16::from_le_bytes([bytes[48], bytes[49]]);
        assert!((sample_l1 - 16384).abs() <= 2);
    }

    #[test]
    fn resample_cubic_preserves_duration_and_tone() {
        let src_rate = 48_000u32;
        let len_src = 48_000usize;
        let mut l = Vec::with_capacity(len_src);
        let mut r = Vec::with_capacity(len_src);
        for i in 0..len_src {
            let t = i as f32 / src_rate as f32;
            l.push((2.0 * PI * 440.0 * t).sin());
            r.push((2.0 * PI * 440.0 * t).cos());
        }
        let (out_l, out_r) = resample_cubic_planar(&l, &r, src_rate, TARGET_SAMPLE_RATE);
        assert_eq!(out_l.len(), TARGET_SAMPLE_RATE as usize);
        assert_eq!(out_r.len(), TARGET_SAMPLE_RATE as usize);

        let mut max_err = 0.0f32;
        for i in 100..(out_l.len() - 100) {
            let t = i as f32 / TARGET_SAMPLE_RATE as f32;
            let expected = (2.0 * PI * 440.0 * t).sin();
            max_err = max_err.max((out_l[i] - expected).abs());
        }
        assert!(max_err < 1e-3, "Resample error too large: {max_err}");
    }

    #[test]
    fn cache_key_is_deterministic_and_safe() {
        let a = cache_filename("Track / Title? :: Artist", "hq");
        let b = cache_filename("Track / Title? :: Artist", "hq");
        let c = cache_filename("Track / Title? :: Artist", "fast");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.ends_with(".wav"));
        assert!(!a.contains('/'));
        assert_eq!(a.len(), 36);
    }
}
