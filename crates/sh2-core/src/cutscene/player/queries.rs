//! Read-only light & actor-handoff query helpers for [`DramaDemoPlayer`].

use glam::Vec3;
use sh2_assets::formats::demo::{DemoLightState, DEMO_MAX_LIGHTS};

use super::DramaDemoPlayer;

impl DramaDemoPlayer {
    /// Returns the raw `.dds` light slice (`0..total_lights().min(DEMO_MAX_LIGHTS)`) in exact
    /// `.dds` slot order (`Point`, then `Spot`, then `Directional`) matching `DramaDemoMain`
    /// (`SLUS_202.28` `Event/demoview.c` `0x001b0f00` lines 444–551).
    pub fn dds_lights(&self) -> &[DemoLightState] {
        let total_lights = self
            .evaluator
            .script
            .header
            .total_lights()
            .min(DEMO_MAX_LIGHTS);
        &self.current_state.lights[..total_lights]
    }

    /// Returns all currently visible dynamic lights from the `.dds` light slots
    /// (`0..total_lights().min(DEMO_MAX_LIGHTS)`), preserving exact `.dds` slot order.
    pub fn active_lights(&self) -> impl Iterator<Item = &DemoLightState> {
        self.dds_lights().iter().filter(|l| l.visible)
    }

    /// Returns the primary active dynamic light from the `.dds` light slots (`0..DEMO_MAX_LIGHTS`),
    /// suitable for driving the stage spotlight / point light shader uniform.
    pub fn primary_active_light(&self) -> Option<&DemoLightState> {
        self.active_lights().next()
    }

    /// Returns the final player (`hhh_jms_pos` / `hhl_jms_pos` / `hll_jms_pos` / `lll_jms_pos` / `hhh_mar_pos` / `lll_mar_pos`)
    /// world position and yaw (`CharaSetPos` hand-off at cutscene completion).
    pub fn player_handoff_transform(&self) -> Option<(Vec3, f32)> {
        self.actors
            .iter()
            .find(|a| {
                a.anim_info
                    .map(|info| matches!(info.kind_id, 0x0100..=0x0103 | 0x0105..=0x0106))
                    .unwrap_or(false)
            })
            .map(|a| (a.position, a.yaw_radians))
    }
}
