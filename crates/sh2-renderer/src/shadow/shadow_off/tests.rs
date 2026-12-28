use glam::Vec3;

use super::*;

#[test]
fn gameplay_shadow_off_matches_retail_fun_005ab700() {
    let mut work = ShadowOffWork::default();
    work.apply_gameplay_rules(0xb, 0x71, Vec3::new(0.0, -500.0, 0.0), 0.0);
    for obj in [2, 0x15, 0x17, 0x16, 0x18] {
        assert!(work.is_map_obj_off(0x71, obj));
    }
    assert!(!work.is_map_obj_off(0x71, 3));

    work.reset();
    work.apply_gameplay_rules(10, 0x2d, Vec3::ZERO, 0.0);
    assert!(work.is_char_all_parts_off(0x104, 0));
    assert!(work.is_char_part_off(0x104, 0, 5));

    work.reset();
    work.apply_gameplay_rules(10, 0xe6, Vec3::ZERO, 0.0);
    assert!(!work.bg_shadow_enabled);

    work.reset();
    work.apply_gameplay_rules_full(9, 1, Vec3::ZERO, Vec3::new(-20_000.0, 0.0, -18_500.0), 0.0);
    assert!(work.is_map_obj_off(1, 8));
    assert!(work.is_map_obj_off(1, 0x2b));
}

#[test]
fn demo_shadow_off_matches_retail_fun_005ade90() {
    let mut work = ShadowOffWork::default();
    work.apply_demo_rules(0x52, 2000.0, 0.0);
    assert!(work.is_char_all_parts_off(0x103, 0));

    work.reset();
    work.apply_demo_rules(0x52, 2500.0, 0.0);
    assert!(!work.is_char_all_parts_off(0x103, 0));
    assert!(work.is_char_part_off(0x103, 0, 0x1a));
    assert!(work.is_char_part_off(0x104, 0, 0x25));

    work.reset();
    work.apply_demo_rules(0x0e, 1000.0, 0.0);
    assert!(work.is_char_all_parts_off(0x103, 0));
    assert!(work.is_char_all_parts_off(0x208, 0));

    work.reset();
    work.apply_demo_rules(0x1a, 1700.0, 0.0);
    assert!(work.is_char_all_parts_off(0x108, 0));

    // Retail `FUN_005acd60:5931`: `demo_id == 0x3f` (`ikiteruka_1`) disables BG shadows.
    work.reset();
    work.apply_demo_rules(0x3f, 328.4, 0.0);
    assert!(!work.bg_shadow_enabled);
}

#[test]
fn retail_pc_demo_suppression_and_drop_caster_allowlist_match_sh2pc() {
    assert!(is_pc_demo_char_shadow_suppressed(0x48, 0x438, 100.0));
    assert!(is_pc_demo_char_shadow_suppressed(0x48, 0x421, 100.0));
    assert!(is_pc_demo_char_shadow_suppressed(0x48, 0x100, 100.0));
    assert!(is_pc_demo_char_shadow_suppressed(0x48, 0x101, 100.0));
    assert!(is_pc_demo_char_shadow_suppressed(0x48, 0x205, 100.0));
    assert!(!is_pc_demo_char_shadow_suppressed(0x48, 0x108, 100.0));
    assert!(is_pc_demo_char_shadow_suppressed(0x52, 0x412, 100.0));
    assert!(!is_pc_demo_char_shadow_suppressed(0x12, 0x107, 100.0));

    assert!(is_drop_shadow_caster_allowed(0x48, 0xb, 0xbd, 0x103));
    assert!(is_drop_shadow_caster_allowed(0x48, 0xb, 0xbd, 0x108));
    assert!(is_drop_shadow_caster_allowed(0x48, 0xb, 0xbd, 0x802));
    assert!(!is_drop_shadow_caster_allowed(0x48, 0xb, 0xbd, 0x042a));
    assert!(!is_drop_shadow_caster_allowed(0x48, 0xb, 0xbd, 0x0429));
    assert!(!is_drop_shadow_caster_allowed(0x48, 0xb, 0xbd, 0x102));
    assert!(is_drop_shadow_caster_allowed(0x4a, 0xb, 0xc1, 0x102));
    assert!(!is_drop_shadow_caster_allowed(0, 0xb, 0xbd, 0x042a));
    assert!(is_drop_shadow_caster_allowed(0, 0xb, 0xbd, 0x101));
    assert!(is_drop_shadow_caster_allowed(0x12, 9, 0x54, 0x107));
}

#[test]
fn retail_pc_demo_0x30_boundary_matches_x87_parity_check() {
    assert!(is_pc_demo_char_shadow_suppressed(0x30, 0x420, 70.9));
    assert!(!is_pc_demo_char_shadow_suppressed(0x30, 0x100, 70.9));
    assert!(is_pc_demo_char_shadow_suppressed(0x30, 0x420, 71.0));
    assert!(!is_pc_demo_char_shadow_suppressed(0x30, 0x100, 71.0));
    assert!(!is_pc_demo_char_shadow_suppressed(0x30, 0x103, 71.0));
    assert!(!is_pc_demo_char_shadow_suppressed(0x30, 0x420, 71.1));
    assert!(is_pc_demo_char_shadow_suppressed(0x30, 0x100, 71.1));
    assert!(is_pc_demo_char_shadow_suppressed(0x30, 0x103, 71.1));
    assert!(!is_pc_demo_char_shadow_suppressed(0x30, 0x420, f32::NAN));
    assert!(is_pc_demo_char_shadow_suppressed(0x30, 0x100, f32::NAN));
    assert!(is_pc_demo_char_shadow_suppressed(0x30, 0x103, f32::NAN));
    assert!(!is_pc_demo_char_shadow_suppressed(0x30, 0x106, 566.9));
    assert!(is_pc_demo_char_shadow_suppressed(0x30, 0x106, 567.0));
    assert!(!is_pc_demo_char_shadow_suppressed(0x30, 0x106, f32::NAN));
}
