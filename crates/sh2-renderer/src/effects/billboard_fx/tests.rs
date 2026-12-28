use super::*;

#[test]
fn sh2_296_fx_draw_batches_reuses_scratch_buffers_in_place() {
    let mut batches = FxDrawBatches::default();
    let q: GpuFxQuad = bytemuck::Zeroable::zeroed();
    let quad_slice_a = [q; 4];
    let quad_slice_b = [q; 2];

    FxDrawBatches::pack_ranges_into(
        &[
            (FxTextureSlot::Fire, &quad_slice_a),
            (FxTextureSlot::Spark, &quad_slice_b),
        ],
        &mut batches.additive,
        &mut batches.staged_scratch,
    );
    assert_eq!(batches.additive.len(), 2);
    assert_eq!(batches.additive[0].start, 0);
    assert_eq!(batches.additive[0].count, 4);
    assert_eq!(batches.additive[1].start, 4);
    assert_eq!(batches.additive[1].count, 2);
    assert_eq!(batches.staged_scratch.len(), 6);

    let ranges_ptr = batches.additive.as_ptr();
    let staged_ptr = batches.staged_scratch.as_ptr();

    // Repacking <= previous capacity must reuse the exact backing buffers with zero reallocs.
    FxDrawBatches::pack_ranges_into(
        &[(FxTextureSlot::Smoke, &quad_slice_b)],
        &mut batches.additive,
        &mut batches.staged_scratch,
    );
    assert_eq!(batches.additive.len(), 1);
    assert_eq!(batches.additive[0].slot, FxTextureSlot::Smoke);
    assert_eq!(batches.staged_scratch.len(), 2);
    assert_eq!(batches.additive.as_ptr(), ranges_ptr);
    assert_eq!(batches.staged_scratch.as_ptr(), staged_ptr);
}

#[test]
fn sh2_414_ru21_fire_and_smoke_pack_without_truncation() {
    assert_eq!(MAX_GPU_FX_QUADS, 4096);
    let q: GpuFxQuad = bytemuck::Zeroable::zeroed();
    let fire = vec![q; 1390];
    let smoke = vec![q; 156];
    let mut batches = FxDrawBatches::default();

    FxDrawBatches::pack_ranges_into(
        &[(FxTextureSlot::Fire, &fire)],
        &mut batches.additive,
        &mut batches.staged_scratch,
    );
    assert_eq!(batches.additive[0].count, 1390);

    FxDrawBatches::pack_ranges_into(
        &[(FxTextureSlot::Smoke, &smoke)],
        &mut batches.alpha,
        &mut batches.staged_scratch,
    );
    assert_eq!(batches.alpha[0].count, 156);
}
