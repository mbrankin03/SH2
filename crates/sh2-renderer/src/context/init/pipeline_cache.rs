//! Validated on-disk `wgpu::PipelineCache` persistence & async flush (`native-upgrade`, `SH2-328`).
//!
//! Stores driver-compiled Vulkan pipeline blobs wrapped in a versioned, checksummed header bound
//! to both the embedded WGSL shader fingerprint and the active GPU adapter/driver identity. Any
//! missing, truncated, corrupted, oversized, or driver/shader-mismatched file is safely ignored
//! and rebuilt from scratch without panicking.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::{RenderContext, RendererConfig};

/// 8-byte ASCII magic identifying a Silent Hill 2 Open Port `wgpu` pipeline cache (`native-upgrade`).
pub const PIPELINE_CACHE_MAGIC: &[u8; 8] = b"SH2PCACH";

/// On-disk pipeline cache container format version (`native-upgrade`).
pub const PIPELINE_CACHE_VERSION: u32 = 1;

/// Hard upper bound on accepted or written pipeline cache file size: 64 MiB (`native-upgrade`, `math-derived`).
pub const PIPELINE_CACHE_MAX_BYTES: usize = 64 * 1024 * 1024;

/// Byte length of the fixed little-endian container header:
/// `magic(8) + version(4) + shader_fp(8) + adapter_fp(8) + payload_len(4) + checksum(8)` (`math-derived`).
pub const PIPELINE_CACHE_HEADER_BYTES: usize = 8 + 4 + 8 + 8 + 4 + 8;

/// Standard FNV-1a 64-bit offset basis (`math-derived`, FNV-1a specification).
const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// Standard FNV-1a 64-bit prime (`math-derived`, FNV-1a specification).
const FNV1A_64_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Reason an on-disk pipeline cache blob was rejected during validation (`native-upgrade`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheRejectReason {
    /// File is smaller than [`PIPELINE_CACHE_HEADER_BYTES`].
    TruncatedHeader,
    /// File exceeds [`PIPELINE_CACHE_MAX_BYTES`].
    Oversized,
    /// Leading 8 bytes do not match [`PIPELINE_CACHE_MAGIC`].
    BadMagic,
    /// Format version does not match [`PIPELINE_CACHE_VERSION`].
    VersionMismatch,
    /// Embedded WGSL shader / build fingerprint changed since the cache was written.
    ShaderFingerprintMismatch,
    /// GPU vendor/device/backend/driver changed since the cache was written.
    AdapterFingerprintMismatch,
    /// Header payload length is zero or does not match the remaining byte slice.
    LengthMismatch,
    /// FNV-1a 64-bit payload checksum did not match the stored header value.
    ChecksumMismatch,
}

/// Outcome of initial [`wgpu::PipelineCache`] acquisition for telemetry and startup UI (`native-upgrade`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineCacheLoadStatus {
    /// Active adapter/device does not advertise [`wgpu::Features::PIPELINE_CACHE`].
    Unsupported,
    /// Feature is supported, but no cache path was configured (e.g. default headless tests).
    Disabled,
    /// Loaded and validated an existing on-disk cache blob.
    WarmHit,
    /// No cache file existed yet; building pipelines cold and populating cache.
    ColdMiss,
    /// Existing cache file was rejected and ignored; rebuilding cold.
    Rebuilt(CacheRejectReason),
}

impl PipelineCacheLoadStatus {
    /// Returns `true` when pipelines are being built without a warm on-disk cache blob.
    #[must_use]
    pub const fn is_cold_build(self) -> bool {
        matches!(self, Self::ColdMiss | Self::Rebuilt(_))
    }
}

/// Default on-disk location for the `wgpu` pipeline cache inside `app_data_dir` (`native-upgrade`).
#[must_use]
pub fn default_pipeline_cache_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("cache").join("wgpu_pipeline_cache.bin")
}

/// Computes an FNV-1a 64-bit hash over `bytes` starting from `seed` (`math-derived`).
#[must_use]
pub(crate) fn fnv1a_64_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    hash
}

/// Computes the FNV-1a 64-bit checksum of `bytes` (`math-derived`).
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    fnv1a_64_update(FNV1A_64_OFFSET_BASIS, bytes)
}

/// Computes a deterministic 64-bit fingerprint covering the crate version and all embedded WGSL
/// shaders in `sh2-renderer` (`native-upgrade`).
#[must_use]
pub fn compute_shader_fingerprint() -> u64 {
    const EMBEDDED_WGSL: &[&str] = &[
        include_str!("../../blit.wgsl"),
        include_str!("../../fog/shader.wgsl"),
        include_str!("../../light/clustered/cluster_cull.wgsl"),
        include_str!("../../pipeline/geometry.wgsl"),
        include_str!("../../pipeline/pbr_world.wgsl"),
        include_str!("../../post/gtao.wgsl"),
        include_str!("../../post/hdr_output.wgsl"),
        include_str!("../../post/shader.wgsl"),
        include_str!("../../post/smaa/blend.wgsl"),
        include_str!("../../post/smaa/edge.wgsl"),
        include_str!("../../post/smaa/weights.wgsl"),
        include_str!("../../shadow/blur/bilateral.wgsl"),
        include_str!("../../shadow/blur/shader.wgsl"),
        include_str!("../../shadow/stencil/drop_composite.wgsl"),
        include_str!("../../shadow/stencil/volume.wgsl"),
        include_str!("../../skeletal/skinning.wgsl"),
        include_str!("../../skeletal/skinning_helpers.wgsl"),
        include_str!("../../water/forest_pond.wgsl"),
        include_str!("../../water/indoor_water.wgsl"),
        include_str!("../../water/shader.wgsl"),
    ];
    let mut h = fnv1a_64_update(FNV1A_64_OFFSET_BASIS, env!("CARGO_PKG_VERSION").as_bytes());
    h = fnv1a_64_update(h, &[0xff]);
    for src in EMBEDDED_WGSL {
        h = fnv1a_64_update(h, src.as_bytes());
        h = fnv1a_64_update(h, &[0xff]);
    }
    h
}

/// Computes a deterministic 64-bit fingerprint for the active GPU adapter & driver identity
/// `(vendor, device, backend, driver, driver_info)` (`native-upgrade`).
#[must_use]
pub fn compute_adapter_fingerprint(info: &wgpu::AdapterInfo) -> u64 {
    let mut h = FNV1A_64_OFFSET_BASIS;
    h = fnv1a_64_update(h, &info.vendor.to_le_bytes());
    h = fnv1a_64_update(h, &info.device.to_le_bytes());
    h = fnv1a_64_update(h, &(info.backend as u32).to_le_bytes());
    h = fnv1a_64_update(h, info.driver.as_bytes());
    h = fnv1a_64_update(h, &[0xff]);
    h = fnv1a_64_update(h, info.driver_info.as_bytes());
    h
}

/// Encodes a raw `wgpu` pipeline cache payload into the validated on-disk container format.
///
/// Returns `None` if `payload` is empty or the encoded file would exceed [`PIPELINE_CACHE_MAX_BYTES`].
#[must_use]
pub fn encode_cache_blob(
    shader_fingerprint: u64,
    adapter_fingerprint: u64,
    payload: &[u8],
) -> Option<Vec<u8>> {
    if payload.is_empty() {
        return None;
    }
    let total_len = PIPELINE_CACHE_HEADER_BYTES.checked_add(payload.len())?;
    if total_len > PIPELINE_CACHE_MAX_BYTES {
        return None;
    }
    let payload_len_u32 = u32::try_from(payload.len()).ok()?;
    let checksum = fnv1a_64(payload);

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(PIPELINE_CACHE_MAGIC);
    out.extend_from_slice(&PIPELINE_CACHE_VERSION.to_le_bytes());
    out.extend_from_slice(&shader_fingerprint.to_le_bytes());
    out.extend_from_slice(&adapter_fingerprint.to_le_bytes());
    out.extend_from_slice(&payload_len_u32.to_le_bytes());
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(payload);
    debug_assert_eq!(out.len(), total_len);
    Some(out)
}

/// Validates an on-disk pipeline cache container against the expected shader & adapter
/// fingerprints, returning the raw `wgpu` payload slice on success.
pub fn decode_validated_cache(
    bytes: &[u8],
    expected_shader_fp: u64,
    expected_adapter_fp: u64,
) -> Result<&[u8], CacheRejectReason> {
    if bytes.len() > PIPELINE_CACHE_MAX_BYTES {
        return Err(CacheRejectReason::Oversized);
    }
    if bytes.len() < PIPELINE_CACHE_HEADER_BYTES {
        return Err(CacheRejectReason::TruncatedHeader);
    }
    if &bytes[0..8] != PIPELINE_CACHE_MAGIC {
        return Err(CacheRejectReason::BadMagic);
    }
    let version = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if version != PIPELINE_CACHE_VERSION {
        return Err(CacheRejectReason::VersionMismatch);
    }
    let shader_fp = read_u64_le(bytes, 12);
    if shader_fp != expected_shader_fp {
        return Err(CacheRejectReason::ShaderFingerprintMismatch);
    }
    let adapter_fp = read_u64_le(bytes, 20);
    if adapter_fp != expected_adapter_fp {
        return Err(CacheRejectReason::AdapterFingerprintMismatch);
    }
    let payload_len = u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]) as usize;
    if payload_len == 0 || bytes.len() != PIPELINE_CACHE_HEADER_BYTES + payload_len {
        return Err(CacheRejectReason::LengthMismatch);
    }
    let stored_checksum = read_u64_le(bytes, 32);
    let payload = &bytes[PIPELINE_CACHE_HEADER_BYTES..];
    if fnv1a_64(payload) != stored_checksum {
        return Err(CacheRejectReason::ChecksumMismatch);
    }
    Ok(payload)
}

#[inline]
fn read_u64_le(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
        bytes[offset + 4],
        bytes[offset + 5],
        bytes[offset + 6],
        bytes[offset + 7],
    ])
}

/// Checks whether `path` currently holds a valid on-disk pipeline cache matching the active
/// shader build and GPU adapter (`native-upgrade`). Used before device/pipeline creation so the
/// startup UI can display `"Preparing shaders..."` on a cold cache miss.
#[must_use]
pub fn has_valid_pipeline_cache_on_disk(path: &Path, adapter_info: &wgpu::AdapterInfo) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if meta.len() > PIPELINE_CACHE_MAX_BYTES as u64 {
        return false;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let shader_fp = compute_shader_fingerprint();
    let adapter_fp = compute_adapter_fingerprint(adapter_info);
    decode_validated_cache(&bytes, shader_fp, adapter_fp).is_ok()
}

/// Writes `blob` atomically to `path` via `<path>.tmp` followed by [`std::fs::rename`]
/// (`native-upgrade`).
pub fn write_cache_atomic(path: &Path, blob: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let tmp_path = temp_path_for(path);
    if let Err(err) = std::fs::write(&tmp_path, blob) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = sh2_core::fs_atomic::rename_replacing_with_retry(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

fn temp_path_for(path: &Path) -> PathBuf {
    static NEXT_TMP_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = NEXT_TMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut os = path.as_os_str().to_os_string();
    os.push(format!(".{}.{}.tmp", std::process::id(), seq));
    PathBuf::from(os)
}

/// Creates a [`wgpu::PipelineCache`] for `device` when [`wgpu::Features::PIPELINE_CACHE`] is
/// enabled, seeding it from `cache_path` if a valid on-disk container exists.
pub(super) fn load_or_create_pipeline_cache(
    device: &wgpu::Device,
    adapter_info: &wgpu::AdapterInfo,
    cache_path: Option<&Path>,
) -> (
    Option<Arc<wgpu::PipelineCache>>,
    PipelineCacheLoadStatus,
    u64,
) {
    let adapter_fp = compute_adapter_fingerprint(adapter_info);
    if !device.features().contains(wgpu::Features::PIPELINE_CACHE) {
        tracing::info!(
            "[PipelineCache] wgpu::Features::PIPELINE_CACHE unsupported on {} ({:?}); disabled.",
            adapter_info.name,
            adapter_info.backend
        );
        return (None, PipelineCacheLoadStatus::Unsupported, adapter_fp);
    }

    let Some(path) = cache_path else {
        return (None, PipelineCacheLoadStatus::Disabled, adapter_fp);
    };

    let shader_fp = compute_shader_fingerprint();
    let (raw_file, status) = match std::fs::metadata(path) {
        Ok(meta) if meta.len() > PIPELINE_CACHE_MAX_BYTES as u64 => {
            tracing::warn!(
                "[PipelineCache] Ignoring oversized cache {} ({} bytes > {} cap); rebuilding cold.",
                path.display(),
                meta.len(),
                PIPELINE_CACHE_MAX_BYTES
            );
            (
                None,
                PipelineCacheLoadStatus::Rebuilt(CacheRejectReason::Oversized),
            )
        }
        Ok(_) => match std::fs::read(path) {
            Ok(bytes) => match decode_validated_cache(&bytes, shader_fp, adapter_fp) {
                Ok(_) => (Some(bytes), PipelineCacheLoadStatus::WarmHit),
                Err(reason) => {
                    tracing::info!(
                        "[PipelineCache] Rebuilding cache {} ({:?}); running cold build.",
                        path.display(),
                        reason
                    );
                    (None, PipelineCacheLoadStatus::Rebuilt(reason))
                }
            },
            Err(err) => {
                tracing::warn!(
                    "[PipelineCache] Failed reading {}: {}; running cold build.",
                    path.display(),
                    err
                );
                (None, PipelineCacheLoadStatus::ColdMiss)
            }
        },
        Err(_) => (None, PipelineCacheLoadStatus::ColdMiss),
    };

    let validated_payload = raw_file
        .as_deref()
        .and_then(|bytes| decode_validated_cache(bytes, shader_fp, adapter_fp).ok());

    // SAFETY: `validated_payload` was produced by a previous `wgpu::PipelineCache::get_data()`
    // call and verified against our `SH2PCACH` magic, format version, embedded WGSL shader
    // fingerprint, active GPU adapter/driver fingerprint, exact payload length, and FNV-1a
    // checksum. `fallback: true` guarantees `wgpu` safely creates an empty cache if the driver
    // rejects the binary blob.
    let cache = unsafe {
        device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
            label: Some("SH2 Pipeline Cache"),
            data: validated_payload,
            fallback: true,
        })
    };

    (Some(Arc::new(cache)), status, adapter_fp)
}

/// Persists `cache` synchronously to `path` via atomic `.tmp` rename.
pub(super) fn flush_pipeline_cache_sync(
    cache: &wgpu::PipelineCache,
    path: &Path,
    adapter_fp: u64,
) -> bool {
    let Some(data) = cache.get_data() else {
        tracing::debug!("[PipelineCache] get_data() returned None; skipping flush.");
        return false;
    };
    let shader_fp = compute_shader_fingerprint();
    let Some(blob) = encode_cache_blob(shader_fp, adapter_fp, &data) else {
        tracing::warn!(
            "[PipelineCache] Skipping flush: payload {} bytes empty or exceeds {} byte cap.",
            data.len(),
            PIPELINE_CACHE_MAX_BYTES
        );
        return false;
    };
    match write_cache_atomic(path, &blob) {
        Ok(()) => {
            tracing::info!(
                "[PipelineCache] Flushed {} bytes to {} (payload {} bytes).",
                blob.len(),
                path.display(),
                data.len()
            );
            true
        }
        Err(err) => {
            tracing::warn!("[PipelineCache] Failed writing {}: {}", path.display(), err);
            false
        }
    }
}

/// Persists `cache` asynchronously on a detached background worker thread so startup and frame
/// pacing never stall on `vkGetPipelineCacheData` or disk I/O (`native-upgrade`).
pub(super) fn flush_pipeline_cache_async(
    cache: Arc<wgpu::PipelineCache>,
    path: PathBuf,
    adapter_fp: u64,
) {
    let cache_bg = Arc::clone(&cache);
    let path_bg = path.clone();
    let spawn = std::thread::Builder::new()
        .name("sh2-pipeline-cache-flush".to_string())
        .spawn(move || {
            let _ = flush_pipeline_cache_sync(&cache_bg, &path_bg, adapter_fp);
        });
    if let Err(err) = spawn {
        tracing::warn!(
            "[PipelineCache] Failed to spawn async flush thread ({}); flushing inline.",
            err
        );
        let _ = flush_pipeline_cache_sync(&cache, &path, adapter_fp);
    }
}

impl RenderContext {
    /// Initializes [`RenderContext`] from an existing device/queue without an on-disk pipeline cache.
    pub fn from_device(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        config: RendererConfig,
    ) -> Self {
        Self::from_device_with_pipeline_cache(instance, adapter, device, queue, config, None)
    }

    /// Returns the active [`wgpu::PipelineCache`], if supported and enabled (`SH2-328`).
    #[must_use]
    pub fn pipeline_cache(&self) -> Option<&wgpu::PipelineCache> {
        self.pipeline_cache.as_deref()
    }

    /// Returns the initial pipeline cache load status (`WarmHit`, `ColdMiss`, `Rebuilt`, etc.).
    #[must_use]
    pub fn pipeline_cache_status(&self) -> PipelineCacheLoadStatus {
        self.pipeline_cache_status
    }

    /// Returns wall-clock milliseconds spent creating startup GPU pipelines (`SH2-328`).
    #[must_use]
    pub fn pipeline_build_elapsed_ms(&self) -> f64 {
        self.pipeline_build_elapsed_ms
    }

    /// Persists the active [`wgpu::PipelineCache`] asynchronously on a background thread (`SH2-328`).
    pub fn flush_pipeline_cache_async(&self) {
        if let (Some(cache), Some(path)) = (&self.pipeline_cache, &self.pipeline_cache_path) {
            flush_pipeline_cache_async(
                Arc::clone(cache),
                path.clone(),
                self.pipeline_cache_adapter_fp,
            );
        }
    }

    /// Persists the active [`wgpu::PipelineCache`] synchronously (for clean shutdown / Android
    /// backgrounding, `SH2-328`). Returns `true` when the cache file was written.
    pub fn flush_pipeline_cache_sync(&self) -> bool {
        if let (Some(cache), Some(path)) = (&self.pipeline_cache, &self.pipeline_cache_path) {
            flush_pipeline_cache_sync(cache, path, self.pipeline_cache_adapter_fp)
        } else {
            false
        }
    }
}
