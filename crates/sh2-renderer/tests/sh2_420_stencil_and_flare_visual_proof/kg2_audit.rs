//! Exact point-to-triangle `.kg2` vs `.map` planar offset auditor and pixel-diff helpers for
//! `SH2-420` empirical verification (`ap34`, `ps21`).

use std::path::Path;

use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::{parse_kg2, KgStripGeometry};
use sh2_assets::formats::map::{BatchGroup, MapFile};

#[derive(Clone, Debug)]
pub struct PlanarOffsetSample {
    pub part_id: usize,
    pub strip_type: u16,
    pub point: Vec3,
    pub normal: Vec3,
    pub signed_mm: f32,
    pub lateral_mm: f32,
    pub tri_centroid: Vec3,
    pub normal_dot: f32,
}

#[derive(Debug)]
pub struct PlanarAuditReport {
    pub strict_same_wall: Vec<PlanarOffsetSample>,
    pub near_edge: Vec<PlanarOffsetSample>,
    pub total_planar_verts: usize,
    pub unmatched_verts: usize,
}

/// Exact closest point on triangle `(a, b, c)` to query point `p` (Ericson, *Real-Time Collision
/// Detection* §5.1.5).
pub fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + v * ab;
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + w * ac;
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + w * (c - b);
    }

    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}

/// Computes exact signed plane offset from each retail `.kg2` planar wall vertex (`strip_type 1|2|7`)
/// to its closest nearly-coplanar opaque `.map` triangle (positive = `.kg2` already sits inside the
/// shadowed side along `N_stored`; negative = `.kg2` sits in front of `.map` toward the light).
///
/// Only triangles whose closest point lies within `25.0 mm` laterally of `p` enter
/// `strict_same_wall` (preventing false matches to opposite walls or moldings); matches with
/// `25.0 < lateral <= 200.0 mm` are recorded separately under `near_edge`.
pub fn audit_kg2_vs_map_planar_offsets(kg2_path: &Path, map: &MapFile) -> PlanarAuditReport {
    let kg2 = parse_kg2(&std::fs::read(kg2_path).expect("read kg2")).expect("parse kg2");
    let mut map_tris: Vec<(Vec3, Vec3, Vec3, Vec3)> = Vec::new();
    for batch in &map.batches {
        if batch.group != BatchGroup::Opaque {
            continue;
        }
        for tri in batch.indices.as_chunks::<3>().0 {
            let v0 = Vec3::from_array(batch.positions[tri[0] as usize]);
            let v1 = Vec3::from_array(batch.positions[tri[1] as usize]);
            let v2 = Vec3::from_array(batch.positions[tri[2] as usize]);
            let n = (v1 - v0).cross(v2 - v0);
            if n.length_squared() > 1e-3 {
                map_tris.push((v0, v1, v2, n.normalize()));
            }
        }
    }

    let mut strict_same_wall = Vec::new();
    let mut near_edge = Vec::new();
    let mut total_planar_verts = 0usize;
    let mut unmatched_verts = 0usize;

    for (part_id, part) in kg2.parts.iter().enumerate() {
        let mat = if part.has_embedded_matrix() {
            Mat4::from_cols_array_2d(&part.world_matrix)
        } else {
            Mat4::IDENTITY
        };
        for strip in &part.strips {
            if !matches!(strip.strip_type, 1 | 2 | 7) {
                continue;
            }
            let KgStripGeometry::PlanarPolygon { normal, vertices } = &strip.geometry else {
                continue;
            };
            let n_world = mat
                .transform_vector3(Vec3::from_array(*normal))
                .normalize_or_zero();
            if n_world.length_squared() < 0.5 {
                continue;
            }
            for v in vertices {
                total_planar_verts += 1;
                let p = mat.transform_point3(Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32));
                let mut best: Option<PlanarOffsetSample> = None;
                let mut best_score = f32::INFINITY;
                for &(a, b, c, mn) in &map_tris {
                    let normal_dot = mn.dot(n_world);
                    // Require same-facing normals (`> 0.99`) so opposite sides of thick doorway walls
                    // (e.g., 149 mm apart in `ap34`) are never paired as the same surface.
                    if normal_dot < 0.99 {
                        continue;
                    }
                    let q = closest_point_on_triangle(p, a, b, c);
                    let diff = p - q;
                    let signed_mm = diff.dot(n_world);
                    let lateral_mm = (diff - n_world * signed_mm).length();
                    if lateral_mm > 200.0 || signed_mm.abs() > 200.0 {
                        continue;
                    }
                    // Prioritize tight lateral coincidence first, then smallest plane offset.
                    let score = lateral_mm * 10.0 + signed_mm.abs();
                    if score < best_score {
                        best_score = score;
                        best = Some(PlanarOffsetSample {
                            part_id,
                            strip_type: strip.strip_type,
                            point: p,
                            normal: n_world,
                            signed_mm,
                            lateral_mm,
                            tri_centroid: (a + b + c) * (1.0 / 3.0),
                            normal_dot,
                        });
                    }
                }
                match best {
                    Some(sample) if sample.lateral_mm <= 25.0 => strict_same_wall.push(sample),
                    Some(sample) => near_edge.push(sample),
                    None => unmatched_verts += 1,
                }
            }
        }
    }

    strict_same_wall.sort_by(|a, b| a.signed_mm.total_cmp(&b.signed_mm));
    near_edge.sort_by(|a, b| a.signed_mm.total_cmp(&b.signed_mm));
    PlanarAuditReport {
        strict_same_wall,
        near_edge,
        total_planar_verts,
        unmatched_verts,
    }
}

pub fn print_planar_audit_report(name: &str, report: &PlanarAuditReport) {
    let n = report.strict_same_wall.len();
    if n == 0 {
        println!(
            "SH2-420 {name} point-to-tri audit: total={} strict=0 near_edge={} unmatched={}",
            report.total_planar_verts,
            report.near_edge.len(),
            report.unmatched_verts
        );
        return;
    }
    let min_s = &report.strict_same_wall[0];
    let med_s = &report.strict_same_wall[n / 2];
    let max_s = &report.strict_same_wall[n - 1];
    let lt_neg2 = report
        .strict_same_wall
        .iter()
        .filter(|s| s.signed_mm < -2.0)
        .count();
    let lt_neg5 = report
        .strict_same_wall
        .iter()
        .filter(|s| s.signed_mm < -5.0)
        .count();
    println!(
        "SH2-420 {name} point-to-tri audit: total={} strict(lat<=25mm)={n} near_edge={} unmatched={} min={:.2}mm med={:.2}mm max={:.2}mm (< -2mm: {lt_neg2}, < -5mm: {lt_neg5})",
        report.total_planar_verts,
        report.near_edge.len(),
        report.unmatched_verts,
        min_s.signed_mm,
        med_s.signed_mm,
        max_s.signed_mm,
    );
    println!("  Most negative strict same-wall samples ({name}):");
    for s in report.strict_same_wall.iter().take(6) {
        println!(
            "    part={:3} type={} d={:+6.2}mm lat={:5.2}mm dot={:+.3} p=({:.1},{:.1},{:.1}) n=({:+.2},{:+.2},{:+.2}) tri_c=({:.1},{:.1},{:.1})",
            s.part_id, s.strip_type, s.signed_mm, s.lateral_mm, s.normal_dot,
            s.point.x, s.point.y, s.point.z, s.normal.x, s.normal.y, s.normal.z,
            s.tri_centroid.x, s.tri_centroid.y, s.tri_centroid.z,
        );
    }
    println!("  Most positive strict same-wall samples ({name}):");
    for s in report.strict_same_wall.iter().rev().take(4) {
        println!(
            "    part={:3} type={} d={:+6.2}mm lat={:5.2}mm dot={:+.3} p=({:.1},{:.1},{:.1}) n=({:+.2},{:+.2},{:+.2}) tri_c=({:.1},{:.1},{:.1})",
            s.part_id, s.strip_type, s.signed_mm, s.lateral_mm, s.normal_dot,
            s.point.x, s.point.y, s.point.z, s.normal.x, s.normal.y, s.normal.z,
            s.tri_centroid.x, s.tri_centroid.y, s.tri_centroid.z,
        );
    }
}

/// Returns the percentage of pixels whose maximum RGB channel delta exceeds `threshold`.
pub fn changed_pixel_pct(a: &[u8], b: &[u8], threshold: u8) -> f32 {
    let px = (a.len().min(b.len())) / 4;
    if px == 0 {
        return 0.0;
    }
    let mut changed = 0usize;
    for i in 0..px {
        let o = i * 4;
        let dr = a[o].abs_diff(b[o]);
        let dg = a[o + 1].abs_diff(b[o + 1]);
        let db = a[o + 2].abs_diff(b[o + 2]);
        if dr.max(dg).max(db) > threshold {
            changed += 1;
        }
    }
    100.0 * changed as f32 / px as f32
}
