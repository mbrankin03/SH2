use super::*;
use std::sync::atomic::Ordering;

#[test]
fn headless_render_context_defaults_to_strict_vanilla_ps2() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };
    assert!(
        !ctx.pcss_enabled.load(Ordering::Relaxed),
        "pcss_enabled must default to false for strict Vanilla PS2 parity"
    );
    assert!(
        !ctx.clustered_lighting_enabled.load(Ordering::Relaxed),
        "clustered_lighting_enabled must default to false for strict Vanilla PS2 parity"
    );
    assert!(
        !ctx.volumetric_god_rays_enabled.load(Ordering::Relaxed),
        "volumetric_god_rays_enabled must default to false for strict Vanilla PS2 parity"
    );
    assert!(
        !ctx.contact_gtao_enabled.load(Ordering::Relaxed),
        "contact_gtao_enabled must default to false for strict Vanilla PS2 parity"
    );
    assert_eq!(
        ctx.smaa_quality(),
        crate::post::SmaaQuality::Off,
        "smaa_quality must default to Off for strict Vanilla PS2 parity"
    );
    assert_eq!(
        ctx.msaa_sample_count(),
        1,
        "msaa_sample_count must default to 1 for strict Vanilla PS2 parity"
    );
    assert!(
        !ctx.is_msaa_allocated(),
        "MSAA targets must remain unallocated (0 VRAM) when sample_count == 1"
    );
    assert!(
        !ctx.is_hdr_output_enabled(),
        "hdr_output_enabled must default to false for strict Vanilla PS2 parity"
    );
    assert!(!ctx.lake_water_enabled.load(Ordering::Relaxed));
    assert!(!ctx.water_reflection_pass_enabled.load(Ordering::Relaxed));
}

#[test]
fn headless_pipeline_cache_cold_warm_and_corrupt_recovery() {
    let dir = std::env::temp_dir().join(format!(
        "sh2_328_headless_cache_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let cache_path = default_pipeline_cache_path(&dir);

    let Some(ctx_cold) = RenderContext::new_headless_with_pipeline_cache(
        RendererConfig::default(),
        Some(cache_path.clone()),
    ) else {
        return;
    };

    if !ctx_cold
        .device
        .features()
        .contains(wgpu::Features::PIPELINE_CACHE)
    {
        assert_eq!(
            ctx_cold.pipeline_cache_status(),
            PipelineCacheLoadStatus::Unsupported
        );
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }

    assert_eq!(
        ctx_cold.pipeline_cache_status(),
        PipelineCacheLoadStatus::ColdMiss
    );
    assert!(ctx_cold.pipeline_cache().is_some());
    let cold_ms = ctx_cold.pipeline_build_elapsed_ms();
    let flushed = ctx_cold.flush_pipeline_cache_sync();
    assert!(flushed, "PIPELINE_CACHE device should flush non-empty blob");
    assert!(cache_path.exists());
    let adapter_info = ctx_cold.adapter.get_info();
    assert!(has_valid_pipeline_cache_on_disk(&cache_path, &adapter_info));
    let cache_bytes = std::fs::metadata(&cache_path).unwrap().len();
    drop(ctx_cold);

    let ctx_warm = RenderContext::new_headless_with_pipeline_cache(
        RendererConfig::default(),
        Some(cache_path.clone()),
    )
    .expect("warm headless RenderContext");
    assert_eq!(
        ctx_warm.pipeline_cache_status(),
        PipelineCacheLoadStatus::WarmHit
    );
    let warm_ms = ctx_warm.pipeline_build_elapsed_ms();
    eprintln!(
        "[SH2-328] Pipeline cache cold={cold_ms:.1} ms vs warm={warm_ms:.1} ms ({cache_bytes} bytes on {})",
        adapter_info.name
    );
    drop(ctx_warm);

    // Corrupt file must be safely ignored and rebuilt without panicking.
    let corrupt_path = dir.join("corrupt").join("wgpu_pipeline_cache.bin");
    std::fs::create_dir_all(corrupt_path.parent().unwrap()).expect("create corrupt dir");
    std::fs::write(&corrupt_path, b"CORRUPT").expect("write corrupt cache");
    assert!(!has_valid_pipeline_cache_on_disk(
        &corrupt_path,
        &adapter_info
    ));
    let ctx_rebuilt = RenderContext::new_headless_with_pipeline_cache(
        RendererConfig::default(),
        Some(corrupt_path.clone()),
    )
    .expect("rebuilt headless RenderContext");
    assert_eq!(
        ctx_rebuilt.pipeline_cache_status(),
        PipelineCacheLoadStatus::Rebuilt(CacheRejectReason::TruncatedHeader)
    );
    assert!(ctx_rebuilt.flush_pipeline_cache_sync());
    assert!(has_valid_pipeline_cache_on_disk(
        &corrupt_path,
        &adapter_info
    ));

    let _ = std::fs::remove_dir_all(&dir);
}

fn sample_adapter_info(driver_info: &str) -> wgpu::AdapterInfo {
    wgpu::AdapterInfo {
        name: "Test GPU".to_string(),
        vendor: 0x10de,
        device: 0x2704,
        device_type: wgpu::DeviceType::DiscreteGpu,
        device_pci_bus_id: String::new(),
        driver: "NVIDIA".to_string(),
        driver_info: driver_info.to_string(),
        backend: wgpu::Backend::Vulkan,
        subgroup_min_size: 32,
        subgroup_max_size: 32,
        transient_saves_memory: None,
        limit_bucket: None,
    }
}

#[test]
fn pipeline_cache_encode_decode_roundtrip_accepts_valid_payload() {
    let shader_fp = compute_shader_fingerprint();
    let adapter_fp = compute_adapter_fingerprint(&sample_adapter_info("560.35.03"));
    let payload = b"opaque-vulkan-pipeline-cache-payload-1234567890";
    let blob = encode_cache_blob(shader_fp, adapter_fp, payload).expect("encode");
    assert_eq!(blob.len(), PIPELINE_CACHE_HEADER_BYTES + payload.len());
    let decoded = decode_validated_cache(&blob, shader_fp, adapter_fp).expect("decode");
    assert_eq!(decoded, payload);
}

#[test]
fn pipeline_cache_decode_rejects_corrupt_truncated_wrong_magic_version_driver_and_oversized() {
    let shader_fp = compute_shader_fingerprint();
    let adapter_fp = compute_adapter_fingerprint(&sample_adapter_info("560.35.03"));
    let payload = b"pipeline-blob-bytes";
    let blob = encode_cache_blob(shader_fp, adapter_fp, payload).expect("encode");

    assert_eq!(
        decode_validated_cache(&[], shader_fp, adapter_fp),
        Err(CacheRejectReason::TruncatedHeader)
    );
    assert_eq!(
        decode_validated_cache(
            &blob[..PIPELINE_CACHE_HEADER_BYTES - 1],
            shader_fp,
            adapter_fp
        ),
        Err(CacheRejectReason::TruncatedHeader)
    );

    let mut bad_magic = blob.clone();
    bad_magic[0] = b'X';
    assert_eq!(
        decode_validated_cache(&bad_magic, shader_fp, adapter_fp),
        Err(CacheRejectReason::BadMagic)
    );

    let mut bad_ver = blob.clone();
    bad_ver[8..12].copy_from_slice(&(PIPELINE_CACHE_VERSION + 1).to_le_bytes());
    assert_eq!(
        decode_validated_cache(&bad_ver, shader_fp, adapter_fp),
        Err(CacheRejectReason::VersionMismatch)
    );

    assert_eq!(
        decode_validated_cache(&blob, shader_fp ^ 1, adapter_fp),
        Err(CacheRejectReason::ShaderFingerprintMismatch)
    );

    let other_driver_fp = compute_adapter_fingerprint(&sample_adapter_info("565.57.01"));
    assert_eq!(
        decode_validated_cache(&blob, shader_fp, other_driver_fp),
        Err(CacheRejectReason::AdapterFingerprintMismatch)
    );

    assert_eq!(
        decode_validated_cache(&blob[..blob.len() - 1], shader_fp, adapter_fp),
        Err(CacheRejectReason::LengthMismatch)
    );

    let mut corrupt_payload = blob.clone();
    *corrupt_payload.last_mut().unwrap() ^= 0x80;
    assert_eq!(
        decode_validated_cache(&corrupt_payload, shader_fp, adapter_fp),
        Err(CacheRejectReason::ChecksumMismatch)
    );

    assert!(encode_cache_blob(shader_fp, adapter_fp, &[]).is_none());
    let oversized = vec![0u8; PIPELINE_CACHE_MAX_BYTES + 1];
    assert!(encode_cache_blob(shader_fp, adapter_fp, &oversized).is_none());
    assert_eq!(
        decode_validated_cache(&oversized, shader_fp, adapter_fp),
        Err(CacheRejectReason::Oversized)
    );
}

#[test]
fn pipeline_cache_write_atomic_creates_file_and_cleans_up_tmp() {
    let dir = std::env::temp_dir().join(format!("sh2_328_atomic_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache_path = dir.join("nested").join("wgpu_pipeline_cache.bin");
    let info = sample_adapter_info("560.35.03");
    let blob = encode_cache_blob(
        compute_shader_fingerprint(),
        compute_adapter_fingerprint(&info),
        b"cached-pipelines-v1",
    )
    .expect("encode");

    assert!(!has_valid_pipeline_cache_on_disk(&cache_path, &info));
    write_cache_atomic(&cache_path, &blob).expect("atomic write");
    assert!(cache_path.exists());
    let leftovers: Vec<_> = std::fs::read_dir(cache_path.parent().unwrap())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "no .tmp files should remain");
    assert!(has_valid_pipeline_cache_on_disk(&cache_path, &info));
    assert_eq!(std::fs::read(&cache_path).unwrap(), blob);

    let _ = std::fs::remove_dir_all(&dir);
}
