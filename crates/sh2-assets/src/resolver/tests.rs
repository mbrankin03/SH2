use super::*;
use crate::formats::cam::CamSourceKind;

#[test]
fn test_sh2_50_resolve_and_load_cam_with_sh2ee_override_priority() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    // 1. Rooms that have SH2:EE override .cam files in `sh2e/bg/` and `sh2e/bg2/`
    let sh2ee_override_rooms = [
        ("er01", "bg/er/er01.cam"),
        ("ob01", "bg/ob/ob01.cam"),
        ("ap01", "bg/ap/ap01.cam"),
        ("ap108", "bg/ap/ap108.cam"),
        ("cc11", "bg/cc/cc11.cam"),
        ("hp121", "bg/hp/hp121.cam"),
        ("ps66", "bg/ps/ps66.cam"),
        ("rr25", "bg/rr/rr25.cam"),
        ("ma61", "bg2/ma/ma61.cam"),
        ("ma69", "bg2/ma/ma69.cam"),
    ];

    for (room_id, expected_rel) in sh2ee_override_rooms {
        // With `prefer_sh2ee = true`, must resolve to `sh2e/` (`Sh2eeOverride`)
        let asset = resolver
            .load_cam_for_room(room_id, true)
            .expect("Should parse .cam without error")
            .unwrap_or_else(|| panic!("Expected .cam asset for {room_id}"));
        assert_eq!(asset.room_id, room_id);
        assert_eq!(asset.relative_path, expected_rel);
        assert_eq!(
            asset.source,
            CamSourceKind::Sh2eeOverride,
            "Expected {room_id} to resolve from sh2e/"
        );
        assert!(!asset.cam_file.records.is_empty());

        // With `prefer_sh2ee = false`, must resolve to `data/` (`VanillaRetail`)
        let vanilla_asset = resolver
            .load_cam_for_room(room_id, false)
            .expect("Should parse vanilla .cam without error")
            .unwrap_or_else(|| panic!("Expected vanilla .cam asset for {room_id}"));
        assert_eq!(vanilla_asset.source, CamSourceKind::VanillaRetail);
        assert!(!vanilla_asset.cam_file.records.is_empty());
    }

    // 2. Rooms that only exist in vanilla `data/bg/` or `data/bg2/` must gracefully fall back
    let vanilla_only_rooms = [
        ("rr21", "bg/rr/rr21.cam"),
        ("th09", "bg/th/th09.cam"),
        ("ma01", "bg2/ma/ma01.cam"),
        ("bw01", "bg/bw/bw01.cam"),
    ];

    for (room_id, expected_rel) in vanilla_only_rooms {
        let asset = resolver
            .load_cam_for_room(room_id, true)
            .expect("Should parse fallback .cam")
            .unwrap_or_else(|| panic!("Expected fallback .cam for {room_id}"));
        assert_eq!(asset.room_id, room_id);
        assert_eq!(asset.relative_path, expected_rel);
        assert_eq!(asset.source, CamSourceKind::VanillaRetail);
        assert!(!asset.cam_file.records.is_empty());
    }
}
