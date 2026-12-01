//! Lightweight debug combat ray/sweep segment buffer for real-time 3D hitbox visualization
//! (`F2` `debug_collision_overlay`, matching `SLPM_123.45` `clDbgDrawHitPolygon` `0x00143440`
//! and `clDbgDrawCharaColiPoly` `0x00143000`).

use glam::Vec3;

/// Default time-to-live (seconds) for recorded combat debug segments so 3-frame melee sweeps
/// and 1-frame gunshots remain clearly visible in real-time playtests.
pub const DEFAULT_COMBAT_DEBUG_SEGMENT_TTL_SECS: f32 = 0.35;

/// Pre-allocated capacity and upper cap for [`CombatDebugSegment`] entries on `CombatArena`.
pub const COMBAT_DEBUG_SEGMENT_CAPACITY: usize = 64;

/// Semantic category for a 3D combat debug segment rendered under the `F2` overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatDebugSegmentKind {
    /// Player melee sweep, gunshot, spray, or finisher ray that struck at least one enemy.
    PlayerHit,
    /// Player melee sweep, gunshot, spray, or finisher ray that missed all enemies.
    PlayerMiss,
    /// Active enemy attack reach ray evaluated by `shBattleAttackByEnemy*`.
    EnemyAttack,
}

/// A single 3D world-space combat ray/sweep segment (PS2 mm) with a decaying lifetime.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CombatDebugSegment {
    /// Segment start point in PS2 world mm.
    pub start: Vec3,
    /// Segment end point in PS2 world mm.
    pub end: Vec3,
    /// Visual color category (player hit, player miss, enemy attack).
    pub kind: CombatDebugSegmentKind,
    /// Remaining display lifetime in seconds; pruned once `<= 0.0`.
    pub ttl_secs: f32,
}

/// Advances all active debug segments by `dt` seconds and prunes expired entries (`ttl_secs <= 0.0`).
pub fn tick_debug_segments(segments: &mut Vec<CombatDebugSegment>, dt: f32) {
    if dt <= 0.0 || segments.is_empty() {
        return;
    }
    segments.retain_mut(|seg| {
        seg.ttl_secs -= dt;
        seg.ttl_secs > 0.0
    });
}

/// Appends a debug segment with [`DEFAULT_COMBAT_DEBUG_SEGMENT_TTL_SECS`], evicting the oldest
/// entry if `segments` is already at [`COMBAT_DEBUG_SEGMENT_CAPACITY`].
pub fn push_debug_segment(
    segments: &mut Vec<CombatDebugSegment>,
    start: Vec3,
    end: Vec3,
    kind: CombatDebugSegmentKind,
) {
    if segments.len() >= COMBAT_DEBUG_SEGMENT_CAPACITY {
        segments.remove(0);
    }
    segments.push(CombatDebugSegment {
        start,
        end,
        kind,
        ttl_secs: DEFAULT_COMBAT_DEBUG_SEGMENT_TTL_SECS,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_debug_segment_push_tick_and_capacity_cap() {
        let mut segs = Vec::with_capacity(COMBAT_DEBUG_SEGMENT_CAPACITY);
        for i in 0..(COMBAT_DEBUG_SEGMENT_CAPACITY + 10) {
            push_debug_segment(
                &mut segs,
                Vec3::new(i as f32, 0.0, 0.0),
                Vec3::new(i as f32, 0.0, 500.0),
                CombatDebugSegmentKind::PlayerHit,
            );
        }
        assert_eq!(segs.len(), COMBAT_DEBUG_SEGMENT_CAPACITY);
        assert_eq!(segs[0].start.x, 10.0);

        tick_debug_segments(&mut segs, 0.20);
        assert_eq!(segs.len(), COMBAT_DEBUG_SEGMENT_CAPACITY);
        assert!((segs[0].ttl_secs - 0.15).abs() < 1e-5);

        tick_debug_segments(&mut segs, 0.20);
        assert!(segs.is_empty());
    }
}
