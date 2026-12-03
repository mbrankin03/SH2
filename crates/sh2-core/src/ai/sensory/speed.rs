use super::DifficultyLevel;

/// Lying Figure (`SCU`) HP-scaled walk speed multiplier (`enSCUGetWalkSpeed` `0x001646a0`,
/// table `0x2ab110`: `[0.7, 0.8, 1.0, 1.2] * (hp_rate / 250.0 + 0.6)`).
#[inline]
pub fn scu_walk_speed_scale(difficulty: DifficultyLevel, hp_rate: f32) -> f32 {
    const TABLE: [f32; 4] = [0.7, 0.8, 1.0, 1.2];
    TABLE[difficulty.as_index()] * (hp_rate / 250.0 + 0.6)
}

/// Lying Figure (`SCU`) HP-scaled crawl speed in mm/s (`enSCUGetCrawlSpeed` `0x00164740`,
/// table `0x2ab130`: `[1.0, 1.5, 2.0, 2.0] * (hp_rate / 400.0 + 0.75) * 1500.0`).
#[inline]
pub fn scu_crawl_speed_mm_s(difficulty: DifficultyLevel, hp_rate: f32) -> f32 {
    const TABLE: [f32; 4] = [1.0, 1.5, 2.0, 2.0];
    TABLE[difficulty.as_index()] * (hp_rate / 400.0 + 0.75) * 1500.0
}

/// Mannequin (`MKN`) HP-scaled walk speed multiplier (`enMKNGetWalkSpeed` `0x00157290`,
/// table `0x2aa540`: `[0.7, 0.8, 1.0, 1.2] * (hp_rate / 200.0 + 0.5)`).
#[inline]
pub fn mkn_walk_speed_scale(difficulty: DifficultyLevel, hp_rate: f32) -> f32 {
    const TABLE: [f32; 4] = [0.7, 0.8, 1.0, 1.2];
    TABLE[difficulty.as_index()] * (hp_rate / 200.0 + 0.5)
}

/// Bubble Head Nurse (`NSE`) HP-scaled walk speed multiplier (`enNSEGetWalkSpeed` `0x00159b00`,
/// table `0x2aa700`: `[0.7, 0.8, 1.0, 1.2] * (hp_rate / 200.0 + 0.5)`).
#[inline]
pub fn nse_walk_speed_scale(difficulty: DifficultyLevel, hp_rate: f32) -> f32 {
    const TABLE: [f32; 4] = [0.7, 0.8, 1.0, 1.2];
    TABLE[difficulty.as_index()] * (hp_rate / 200.0 + 0.5)
}

/// Abstract Daddy (`PAP`) HP-scaled walk speed multiplier (`enPAPGetWalkSpeed` `0x0015cc70`,
/// table `0x2aa920`: `[0.7, 0.8, 1.0, 1.2] * (hp_rate / 200.0 + 0.5)`, `× 0.5` for Boss subtype 6).
#[inline]
pub fn pap_walk_speed_scale(difficulty: DifficultyLevel, hp_rate: f32, is_boss: bool) -> f32 {
    const TABLE: [f32; 4] = [0.7, 0.8, 1.0, 1.2];
    let base = TABLE[difficulty.as_index()] * (hp_rate / 200.0 + 0.5);
    if is_boss {
        base * 0.5
    } else {
        base
    }
}

/// Flesh Lips (`IKE`) HP-scaled move speed in mm/s (`enIKEGetMoveSpeed` `0x00153280`,
/// table `0x2aa3e0`: `[0.5, 0.8, 1.0, 1.2] * (hp_rate / 500.0 + 0.8) * 500.0`).
#[inline]
pub fn ike_move_speed_mm_s(difficulty: DifficultyLevel, hp_rate: f32) -> f32 {
    const TABLE: [f32; 4] = [0.5, 0.8, 1.0, 1.2];
    TABLE[difficulty.as_index()] * (hp_rate / 500.0 + 0.8) * 500.0
}

/// Mandarin (`ARM`) HP-scaled move speed multiplier (`enARMGetMoveSpeed` `0x0023ab30`,
/// table `0x34ea60`: `[0.7, 0.8, 1.0, 1.2] * (hp_rate / 250.0 + 0.6)`, `× 4.0` if `dist > 5000.0`).
#[inline]
pub fn arm_move_speed_scale(difficulty: DifficultyLevel, hp_rate: f32, dist_mm: f32) -> f32 {
    const TABLE: [f32; 4] = [0.7, 0.8, 1.0, 1.2];
    let mut s = TABLE[difficulty.as_index()] * (hp_rate / 250.0 + 0.6);
    if dist_mm > 5000.0 {
        s *= 4.0;
    }
    s
}

/// Pyramid Head (`RED`) endurance-scaled walk speed multiplier (`enREDGetSpeed` `0x0015ff60` +
/// `enREDGetWalkSpeed` `0x0015ffa0`, table `0x2aab00`: `[0.3, 0.5, 0.8, 1.0] * (end/max * 0.75 + 0.25)`).
#[inline]
pub fn red_walk_speed_scale(
    difficulty: DifficultyLevel,
    endurance: f32,
    max_endurance: f32,
    is_stair_chase: bool,
) -> f32 {
    const TABLE: [f32; 4] = [0.3, 0.5, 0.8, 1.0];
    let ratio = if max_endurance > 0.0 {
        (endurance / max_endurance).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut s = TABLE[difficulty.as_index()] * (ratio * 0.75 + 0.25);
    if is_stair_chase {
        s *= 1.2;
    }
    s
}

/// Twin Pyramid Heads (`ONI`) endurance-scaled walk speed multiplier (`enONIGetSpeed` `0x0022bc90` +
/// `enONIGetWalkSpeed` `0x0022bcd0`, table `0x34c860`: `[0.5, 0.8, 1.0, 1.1] * (end/max * 0.75 + 0.25)`).
#[inline]
pub fn oni_walk_speed_scale(
    difficulty: DifficultyLevel,
    endurance: f32,
    max_endurance: f32,
    is_event_chase: bool,
) -> f32 {
    const TABLE: [f32; 4] = [0.5, 0.8, 1.0, 1.1];
    let ratio = if max_endurance > 0.0 {
        (endurance / max_endurance).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut s = TABLE[difficulty.as_index()] * (ratio * 0.75 + 0.25);
    if is_event_chase {
        s *= 1.5;
    }
    s
}
