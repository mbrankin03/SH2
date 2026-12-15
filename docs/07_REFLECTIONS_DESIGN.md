# 07 – Reflections Design: Planar Mirrors (Opt 1) + Screen-Space Reflections (Opt 2)

Status: **DRAFT** · Scope: `crates/sh2-renderer` (+ small hooks in `sh2-app`, `sh2-assets`)
Builds on the "Hallway Engine Philosophy" in `00_MASTER_ARCHITECTURE.md` §1: HDR `Rgba16Float` target, `Depth32Float`, compute-shader fog and post, 60+ FPS decoupled tick.

## 1. Current state (analysed)

| Area | What exists | Reflection relevance |
|---|---|---|
| Frame graph (`scene.rs`) | One render pass → `hdr_color_view` + `depth_view`; then compute passes: fog → post (ACES + grain + DoF) | Natural slots for new passes between geometry and fog |
| Textures (`lib.rs`) | `HDR_FORMAT = Rgba16Float`, `DEPTH_FORMAT = Depth32Float`, both with `TEXTURE_BINDING`; fog compute already samples depth | Depth and colour are already readable, so SSR needs no new base resources |
| Mirror today | Skeletal mesh is drawn a second time with reflected bone matrices (`mirror_bone_bind_group`, `update_mirror_bone_matrices`). It is depth-tested behind a coplanar decal glass (`er01.map` Batch 17, `X = -20000.0`, `ER01_MIRROR_WALL_X` in `combat_arena/render.rs`) | Cheap, but it **only reflects characters**. The room is not reflected. There is no blur, Fresnel or roughness, and it is hard-wired to one wall |
| Vertex format (`pipeline.rs`) | `position, normal, uv, color`. Normal-less cards (skybox/foliage, stride `0x14`) have a zero normal | Normals are available for most level geometry |
| Material data | `MapMaterial.mode` + `specularity` (power) per material; no roughness/wetness, no texture names | Mode 2 is a usable reflectivity flag (see §4.3, Appendix A) |
| EE reference | `Silent-Hill-2-Enhancements/Patches/FlashlightReflection.cpp`: specular LUT (512×64), spec colour 0.4, power 400, plus special window and hospital-door shaders | This is the "authentic" look target. The flashlight is the main reflection light source |

No external Rust SH2 port or engine to borrow from (web search found none; `sh23ds` is a 3DS C port with no reflections). This design is native to our `wgpu 23` stack.

## 2. Goals / non-goals

**Goals**
- Replace the character-only mirror trick with a true planar reflection of the whole scene.
- Add flat-surface reflections for floors (wet hospital and apartment tiles) and glass using the same planar mechanism.
- Add optional SSR for non-planar or partially reflective surfaces, driven by a per-material mask.
- Stay inside the AYN Thor budget via quality tiers.

**Non-goals**
- Ray tracing (no stable support in `wgpu 23`, and no mobile target).
- Changing authored art or lighting balance. Reflections must stay subtle and dark.
- Per-room baked probes (listed as future work).

## 3. Option 1 – Planar reflection pass (render-to-texture)

### 3.1 Why planar first
Most SH2 reflectors are flat: the restroom mirror, windows, hospital floors and tiled bathrooms. Planar reflection is exact for flat surfaces, has no ray-march artefacts, and costs one extra, mostly cheap, geometry pass. It also covers wet floors, so SSR is only needed for the leftovers.

### 3.2 Data model

```rust
pub struct ReflectorPlane {
    pub point: Vec3,
    pub normal: Vec3,         // unit, facing the viewer side
    pub roughness: f32,       // 0 = polished mirror, 1 = very diffuse
    pub fresnel_f0: f32,      // e.g. 0.04 floor, 0.9 mirror
    pub tint: [f32; 3],       // grime colour multiply
    pub fade_distance: f32,   // fade to zero with distance from plane (puddle look)
    pub batch_filter: ReflectorSurface, // which map batches receive it (by batch idx / texture id)
}
```

Planes come from an **overlay table per stage** (`assets/overlays/reflectors/<map>.ron`), not from heuristics. The first entry is `er01.map`: `normal = +X`, `point.x = -20000.0`, which replaces `ER01_MIRROR_WALL_X` and `PlayerSetReverseMode`.

### 3.3 Render graph

```mermaid
flowchart LR
  A["Reflection pass (per plane, half res)"] --> B["Main geometry pass"]
  B --> C["Reflector surfaces sample RT"]
  C --> D["Fog compute"] --> E["Post compute"]
```

1. **Reflection pass** (before main pass; max 1 active plane per frame at start, chosen by proximity and visibility to the camera).
   - Mirror the view matrix: `V' = V · R(plane)`, where `R` is the reflection matrix.
   - Use an **oblique near-plane clip** (Lengyel) so geometry behind the plane is clipped without a user clip plane, which `wgpu` lacks. Patch the projection's third row.
   - **Flip winding** (cull mode front↔back) for this pass.
   - Draw `BatchGroup::Opaque` map batches, skeletal meshes and the spotlight/flashlight uniform (the reflected lit scene). Skip the decals and semi-transparent groups, and skip the reflector's own surface.
   - Targets: `Rgba16Float` colour and `Depth32Float` at **½ res** (Medium) or full res (High). Clear to the same dark clear colour as the main pass.
2. **Main pass**: the reflector batches use a new `reflector_pipeline` with this fragment logic:
   - `uv = frag_coord.xy / viewport` (screen-space lookup, not mirrored UVs).
   - Roughness blur: sample the RT with a small Poisson/Gaussian kernel (radius scales with `roughness` and with `distance_to_plane`). Optionally add a mip chain on the RT for large radii.
   - `reflection = rt * tint * fresnel(F0, NdotV)`, then `out = lerp(base, base + reflection, mask)`. Use a grime texture alpha as the mask so the dirty mirror in `er01` keeps its look.
   - Apply the reflection to the HDR target pre-fog. Fog stays correct because the fog compute works from the main depth. Fade the reflection by path length (`dist(cam,hit)+dist(hit,surface)`) with the same fog parameters (`dbg_fogparm_ctl`) so far reflections vanish.
3. **Low-tier fallback**: keep the existing duplicate-skeletal trick (no extra pass). It is also the default on Thor until profiled.

### 3.4 Touch points
- `sh2-renderer/src/scene.rs`: new `render_reflection_pass()` before step 1; reflector draw in 1c/1d.
- `sh2-renderer/src/lib.rs`: allocate reflection RT/depth in `from_device` and `resize`; extend `RendererConfig` with `reflection_quality`.
- New `sh2-renderer/src/reflection.rs`: plane maths, oblique projection, pipeline and WGSL.
- `sh2-app`: replace the hard-coded `ER01_MIRROR_WALL_X` path with `ReflectorPlane` lookup; loader for overlay files.
- `pipeline.rs` shader: factor the lighting function (`fs_main`) so the reflection pass can reuse it, and reflect the flashlight position through the plane, not only the camera.

### 3.5 Known limits
- One plane per frame at first, because each costs a scene pass. Rooms with two reflectors (e.g. mirror plus wet floor) are handled by a **plane priority** and by cheap blending: the floor uses the same plane technique, and a second RT is only added if profiling allows.
- Non-flat or bumpy reflectors need SSR (Option 2).

## 4. Option 2 – Screen-space reflections (SSR)

### 4.1 Why it is the second step
SSR covers what planar cannot: curved or uneven surfaces, many small reflectors, and the flashlight glinting off sets of wet props. It adds a G-buffer and a compute ray-march. Its limits (off-screen misses, no back faces, noise) are acceptable because SH2 is dark and foggy and the effect will be subtle.

### 4.2 New resources (all fit the existing `wgpu 23` constraints)
| Resource | Format | Notes |
|---|---|---|
| G-buffer `gbuf` | `Rgba8Unorm` | RG = octahedral view-space normal, B = roughness, A = reflectivity mask. Written by the geometry pass as a **second colour attachment (MRT)** |
| Depth | existing `Depth32Float` | Read with `textureLoad` on `texture_depth_2d` (no sampler) |
| Scene colour | existing `hdr_color_view` | Sampled **pre-fog, pre-post** so reflections get fogged correctly with their surface |
| Hi-Z | `R32Float` mip chain | Built by a small compute pass (max/min depth reduce) |
| SSR output | `Rgba16Float`, ½ res | Written via `write-only` storage texture (avoid `read_write`, which is limited in `wgpu`) |
| History | `Rgba16Float`, ½ res | Optional temporal accumulation (High only) |

Because storage textures cannot be read and written in the same pass, SSR writes to its own texture and a **composite** pass adds it into HDR.

### 4.3 Material mask: derived from the original data
**Update (resolved Q2):** the retail `.map` files do carry per-material reflectivity. `MapMaterial` (`sh2-assets/src/formats/map.rs`) has a `mode` flag and a `specularity` power. Textures have no names in the PC maps (only numeric ids), so name-guessing is not possible. The PS2 prototype `*TR.tex` names are only per-area bundles (`hp05TR.tex` etc.), not per-material. We therefore **auto-derive the mask from `mode == 2`**, and keep overlay files only for corrections. See Appendix A for the measured data.

Derivation rules:
- `mode == 2` (specular) → `reflectivity = f(specularity)`, `roughness = 1 - clamp(log2(specularity)/log2(300))`. Power 300 gives a near-mirror, and power 50 gives a soft sheen.
- Keep only surfaces whose geometry normal faces mostly up (floors) or that are decal glass, for SSR; planes are picked from coplanar groups of `mode == 2` batches (Option 1).
- Hand-authored overlay (optional) can override or add:
`assets/overlays/materials/<map>.ron` → list of `{ batch_or_texture_id, roughness, reflectivity, wetness }`.
Authoring aids:
- A debug view (`sh2-debug`) that colours batches by id/texture for tagging.
- Optional global "wetness" scalar by stage (e.g. hospital, Labyrinth) that multiplies the reflectivity of floor-tagged batches whose normal is near `+Y`.
- Everything not `mode == 2` and not overridden stays at zero, so **other geometry is untouched**.

### 4.4 Pass order

```mermaid
flowchart LR
  G["Geometry pass (colour + gbuf + depth)"] --> H["Hi-Z build"]
  H --> S["SSR compute (1/2 res)"]
  S --> T["Temporal resolve (High)"]
  T --> C["Composite into HDR"]
  C --> F["Fog compute"] --> P["Post compute"]
```

### 4.5 SSR algorithm (compute, 8×8 or 16×16 workgroups)
1. Reconstruct view-space position from depth and `inv_proj` (already in `CameraUniforms`).
2. Skip if `mask == 0`, which is most pixels, so the cost is proportional to reflective area.
3. Reflect the view vector about the decoded normal; ray-march in screen space (Hi-Z accelerated, ≤32 steps Medium and ≤64 High), with interleaved-gradient-noise jitter on the start offset. Use a depth **thickness** test, and a binary-search refinement on hit.
4. Fade by: screen-edge distance, ray length, roughness, back-facing hit, and fog (distance-based, matching `fog.rs`).
5. Miss fallback: fade to ambient dark (no probe). A per-room cubemap is future work.
6. Roughness: blur the hit sample via cone-footprint mip lookups of the HDR (needs an HDR mip chain, or a bilateral post-blur in the temporal pass).

### 4.6 Interaction with Option 1
- The planar reflector writes `mask = 0` in the G-buffer, so SSR does not double-reflect it.
- On High, SSR runs on all tagged non-planar batches; floors that match a `ReflectorPlane` use the planar result.

## 5. Quality tiers

| Tier | Mirror | Floor / glass | SSR | Target |
|---|---|---|---|---|
| Off / Low | legacy skeletal duplicate | none | none | Thor low battery |
| Medium | planar RT ½ res | planar | none | **Thor default (to be profiled)** |
| High | planar RT full res | planar | ½ res + temporal | Desktop Linux (i9-14900K / RTX 4080) |

Expose via `RendererConfig::reflection_quality` and the options menu. Dev-console toggles for each pass.

## 6. Phased plan (suggested tickets)

| Phase | Deliverable | Verification |
|---|---|---|
| **0 (optional, quick win)** | Port the EE flashlight **specular LUT** (power ≈400, colour 0.4) into `fs_main` | Visual comparison against EE on the same room |
| **1a** | `reflection.rs`: reflection matrix, oblique clip, RT alloc and resize | Unit tests for the matrix and the clip-plane maths. `new_headless` render test |
| **1b** | Reflection pass + reflector pipeline; `er01` mirror ported to `ReflectorPlane` | Headless golden-image test of the restroom; compare against the current mirror |
| **1c** | Roughness blur, Fresnel, fog-aware fade; overlay loader; floor planes | Visual checks on tagged hospital floors |
| **2a** | G-buffer MRT, mask overlay loader, debug mask viewer | Headless test that untagged maps produce an all-zero mask |
| **2b** | Hi-Z + SSR compute + composite (Medium step counts) | Test scenes: wet floor + prop, edge-of-screen fade |
| **2c** | Temporal resolve, tier gating, profiling on Thor | GPU timestamp queries per pass vs the 60 FPS budget |

Per workflow, each ticket branches off `main` (`renderer/SH2-<num>`) and implementation happens in the code repository.

## 7. Risks

| Risk | Mitigation |
|---|---|
| Authoring burden for material masks | Default zero; start with a handful of hero rooms (restroom, hospital corridors); debug viewer |
| Thor GPU (mobile, bandwidth-bound) | Half-res, tiered, planar-only default, timestamp profiling before shipping SSR on Android |
| MRT adds bandwidth to the geometry pass | Only enable `gbuf` when SSR is on; use a shader variant without the second target otherwise |
| Reflected flashlight and lighting mismatches | Reflect the spotlight position through the plane and reuse the shared lighting function |
| Dark scenes make artefacts obvious | Strong edge and thickness fades; clamp to a low-intensity ceiling; film grain from post masks noise |
| `wgpu` limits (no `read_write` HDR storage, no clip planes) | Separate output textures, oblique projection |

## 8. Decisions and open questions
1. **Resolved – one planar reflector per frame is enough to start.** Only one mirror or glass plane is visible at a time in practice, since rooms are small and the camera is mostly fixed. Rooms where the mirror and a wet floor are both in view are rare, and the floor can fall back to SSR. We pick the plane nearest the camera that is inside the frustum. Revisit with profiling data.
2. **Resolved – use `mode == 2` material data from the retail maps rather than texture names** (Appendix A). Overlays only for corrections.
3. Should Phase 0 (EE-style specular) ship ahead of the reflection work?
4. Android target: is Adreno's Vulkan driver on the Thor acceptable for the `Rgba16Float` write-only storage textures (assumed yes, to be validated)?

## Appendix A – Measured material data (retail `data/bg/**/*.map`)

Counts of materials by `(mode, specularity power)`, top entries per area. Mode 2 is the specular mode.

| Area | Mode 2 materials | Specular powers seen | Notes |
|---|---|---|---|
| `hp` (hospital) | ~124 of ~800 | 50 (116), 20 (5), 300 (2), 30 (1) | Biggest reflective set. Tile floors, metal |
| `ap` (apartment) | 27 | 50 (23), 80 (4) | Mostly soft sheen |
| `cb` / `cc` (Brookhaven/Labyrinth sets) | 30 / 21 | 50 | |
| `ca`, `er` | 10, 6 | 50, plus **300** (1 each), 10 (1, `er`) | Power 300 is the mirror/glass in `er` (restroom) and `ca` |
| `ps`, `rr`, `ru`, `th`, `qp`, `ob`, `cd`, `bw`, `qt` | 0–9 each | 50 | Few reflective surfaces |

Other modes (0, 1, 3, 4, 6) all have specularity 0. Their exact meaning is still to be confirmed in the prototype symbols, but none carry reflectivity.

**Takeaway:** about 15% of hospital materials and roughly 5–11% elsewhere are flagged specular, with power 50 dominant (soft sheen, suits blurred planar/SSR) and power 300 reserved for true mirrors. The mask is small, so SSR cost stays low.
