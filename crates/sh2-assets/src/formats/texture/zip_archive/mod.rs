//! Direct reader and Central Directory indexer for `ZIP_STORED` and `DEFLATE` (32-bit and ZIP64)
//! 4K AI texture pack and community mod `.zip` archives (`SH2-179`, `SH2-219`, `SH2-297`).

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::SystemTime;

use super::{decode_texture_bytes, DecodedTexture};

/// Compact Central Directory entry locator (`local_hdr_ofs`, `comp_size`, `uncomp_size`) (`SH2-297`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ZipEntryLoc {
    /// Byte offset of the local file header (`PK\x03\x04`) within the archive.
    pub(crate) local_hdr_ofs: u64,
    /// Compressed payload size in bytes.
    pub(crate) comp_size: u64,
    /// Uncompressed payload size in bytes (used to preallocate `DEFLATE` output buffers).
    pub(crate) uncomp_size: u64,
}

/// Parsed Central Directory index for a `.zip` archive supporting O(1) case-insensitive
/// and single-wrapper-folder-stripped lookups with deduplicated `Arc<str>` names (`SH2-179`, `SH2-297`).
#[derive(Debug, Clone, Default)]
pub(crate) struct ZipEntryIndex {
    /// Lowercased, `/`-normalized exact archive path -> [`ZipEntryLoc`].
    pub(crate) entries_lower: HashMap<Arc<str>, ZipEntryLoc>,
    /// Lowercased, `/`-normalized path with a single top-level wrapper folder stripped
    /// (e.g. `borat mod/sh2e/menu/mc/savebg.tbn2` -> `sh2e/menu/mc/savebg.tbn2`) -> [`ZipEntryLoc`].
    pub(crate) wrapper_stripped_lower: HashMap<Arc<str>, ZipEntryLoc>,
    /// Original `/`-normalized entry names (preserving case, sharing `Arc<str>` with `entries_lower`
    /// whenever already lowercase) for mod override discovery.
    pub(crate) original_names: Vec<Arc<str>>,
}

#[derive(Debug, Clone)]
struct CachedZipEntryIndex {
    file_len: u64,
    modified: Option<SystemTime>,
    index: Arc<ZipEntryIndex>,
}

/// Process-wide cache of parsed `.zip` Central Directory indices keyed by archive path (`SH2-219`).
///
/// Validated against `(file_len, modified)` so updated archives on disk are transparently
/// re-indexed, while repeated `TextureLoader::new()` / `ModVfs` instances share the parsed
/// Central Directories of multi-GB 4K texture packs (`sh2_4k_albedo.zip`, `sh2_4k_normals_*.zip`)
/// without re-parsing them on every tile or character load.
static GLOBAL_ZIP_INDEX_CACHE: OnceLock<RwLock<HashMap<PathBuf, CachedZipEntryIndex>>> =
    OnceLock::new();

fn global_zip_index_cache() -> &'static RwLock<HashMap<PathBuf, CachedZipEntryIndex>> {
    GLOBAL_ZIP_INDEX_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Returns a cached [`ZipEntryIndex`] for `zip_path`, parsing the Central Directory once per
/// process (or when `(file_len, modified)` changes) without holding the cache write lock during I/O.
pub(crate) fn get_or_build_global_zip_index(zip_path: &Path) -> Option<Arc<ZipEntryIndex>> {
    let meta = fs::metadata(zip_path).ok()?;
    let file_len = meta.len();
    let modified = meta.modified().ok();
    let cache = global_zip_index_cache();

    if let Ok(guard) = cache.read() {
        if let Some(entry) = guard.get(zip_path) {
            if entry.file_len == file_len && entry.modified == modified {
                return Some(Arc::clone(&entry.index));
            }
        }
    }

    let parsed = Arc::new(build_stored_zip_central_directory_index(zip_path)?);
    if let Ok(mut guard) = cache.write() {
        guard.insert(
            zip_path.to_path_buf(),
            CachedZipEntryIndex {
                file_len,
                modified,
                index: Arc::clone(&parsed),
            },
        );
    }
    Some(parsed)
}

const MAX_ZIP_ENTRY_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ZIP_TEXTURE_BYTES: u64 = 128 * 1024 * 1024;

/// Reads and (if `DEFLATE`-compressed) decompresses a single ZIP entry at `loc.local_hdr_ofs`,
/// preallocating `loc.uncomp_size.min(max_bytes)` and enforcing `max_bytes` to prevent zip bombs.
fn read_zip_entry_payload(zip_path: &Path, loc: ZipEntryLoc, max_bytes: u64) -> Option<Vec<u8>> {
    let mut file = fs::File::open(zip_path).ok()?;
    let file_len = file.metadata().ok()?.len();

    let mut lhdr = [0u8; 30];
    file.seek(SeekFrom::Start(loc.local_hdr_ofs)).ok()?;
    file.read_exact(&mut lhdr).ok()?;
    if &lhdr[0..4] != b"PK\x03\x04" {
        return None;
    }
    let compression = u16::from_le_bytes(lhdr[8..10].try_into().ok()?);
    let lname_len = u16::from_le_bytes(lhdr[26..28].try_into().ok()?) as u64;
    let lextra_len = u16::from_le_bytes(lhdr[28..30].try_into().ok()?) as u64;
    let data_start = loc
        .local_hdr_ofs
        .checked_add(30)?
        .checked_add(lname_len)?
        .checked_add(lextra_len)?;
    let data_end = data_start.checked_add(loc.comp_size)?;
    if data_end > file_len || loc.comp_size > max_bytes {
        return None;
    }
    file.seek(SeekFrom::Start(data_start)).ok()?;
    let mut payload = vec![0u8; loc.comp_size as usize];
    file.read_exact(&mut payload).ok()?;
    match compression {
        0 => Some(payload),
        8 => {
            let decoder = flate2::read::DeflateDecoder::new(&payload[..]);
            // Guard against untrusted headers claiming huge `uncomp_size` while avoiding
            // repeated Vec doubling for honest archives (`SH2-297`).
            let prealloc = loc.uncomp_size.min(max_bytes) as usize;
            let mut out = Vec::with_capacity(prealloc);
            decoder.take(max_bytes + 1).read_to_end(&mut out).ok()?;
            if (out.len() as u64) > max_bytes {
                return None;
            }
            Some(out)
        }
        _ => None,
    }
}

/// Reads raw uncompressed bytes for an exact or case-insensitive `entry_path` using an already
/// built [`ZipEntryIndex`] without re-reading the Central Directory (`SH2-179`).
pub(crate) fn read_indexed_entry_bytes(
    zip_path: &Path,
    index: &ZipEntryIndex,
    entry_path: &str,
) -> Option<Vec<u8>> {
    let key = entry_path.replace('\\', "/").to_ascii_lowercase();
    let loc = index.entries_lower.get(key.as_str()).copied()?;
    read_zip_entry_payload(zip_path, loc, MAX_ZIP_ENTRY_BYTES)
}

/// Reads raw uncompressed bytes for an exact or case-insensitive `entry_path` from a `ZIP_STORED`
/// or `DEFLATE` archive in O(1), sharing the process-wide Central Directory cache (`SH2-179`, `SH2-219`).
#[cfg(test)]
pub(crate) fn read_entry_bytes_from_stored_zip(
    zip_path: &Path,
    entry_path: &str,
) -> Option<Vec<u8>> {
    let key = entry_path.replace('\\', "/").to_ascii_lowercase();
    let index = get_or_build_global_zip_index(zip_path)?;
    let loc = index.entries_lower.get(key.as_str()).copied()?;
    read_zip_entry_payload(zip_path, loc, MAX_ZIP_ENTRY_BYTES)
}

/// Reads a mod override entry from a `.zip` archive in O(1) via the process-wide Central Directory
/// cache, checking direct `sh2e/<rel>`, `data/<rel>`, `<rel>` first and then single-wrapper-folder-stripped
/// equivalents (e.g. `<Mod Name>/sh2e/<rel>`) without scanning all entries (`SH2-179`, `SH2-219`).
pub(crate) fn read_mod_entry_bytes_from_stored_zip(
    zip_path: &Path,
    rel_str: &str,
) -> Option<Vec<u8>> {
    let rel_lower = rel_str.replace('\\', "/").to_ascii_lowercase();
    let sh2e_cand = format!("sh2e/{rel_lower}");
    let data_cand = format!("data/{rel_lower}");
    let index = get_or_build_global_zip_index(zip_path)?;
    let loc = index
        .entries_lower
        .get(sh2e_cand.as_str())
        .or_else(|| index.entries_lower.get(data_cand.as_str()))
        .or_else(|| index.entries_lower.get(rel_lower.as_str()))
        .or_else(|| index.wrapper_stripped_lower.get(sh2e_cand.as_str()))
        .or_else(|| index.wrapper_stripped_lower.get(data_cand.as_str()))
        .or_else(|| index.wrapper_stripped_lower.get(rel_lower.as_str()))
        .copied()?;

    read_zip_entry_payload(zip_path, loc, MAX_ZIP_ENTRY_BYTES)
}

/// Reads raw bytes for a `<rel_no_ext>.{dds,png}` entry from a `.zip` texture pack archive
/// (`ZIP_STORED` or `DEFLATE`, 32-bit or ZIP64) via the process-wide Central Directory cache,
/// returning `(entry_name, raw_bytes)` without decoding to RGBA8 (`SH2-219`).
pub(super) fn read_raw_texture_bytes_from_stored_zip(
    zip_path: &Path,
    rel_no_ext: &str,
) -> Option<(String, Vec<u8>)> {
    let lower = rel_no_ext.replace('\\', "/").to_ascii_lowercase();
    let dds_key = format!("{lower}.dds");
    let png_key = format!("{lower}.png");
    let index = get_or_build_global_zip_index(zip_path)?;
    let (entry_name, loc) = index
        .entries_lower
        .get(dds_key.as_str())
        .copied()
        .map(|v| (dds_key, v))
        .or_else(|| {
            index
                .entries_lower
                .get(png_key.as_str())
                .copied()
                .map(|v| (png_key, v))
        })?;
    let payload = read_zip_entry_payload(zip_path, loc, MAX_ZIP_TEXTURE_BYTES)?;
    Some((entry_name, payload))
}

/// Reads a `<sub_dir>/<tex_id>.{dds,png}` entry directly from a `.zip` texture pack archive
/// (`ZIP_STORED` or `DEFLATE`, 32-bit or ZIP64), using the process-wide Central Directory cache.
pub(super) fn read_texture_from_stored_zip(
    zip_path: &Path,
    sub: &str,
    tex_id: u32,
) -> Option<DecodedTexture> {
    read_relative_texture_from_stored_zip(zip_path, &format!("{sub}/{tex_id}"))
}

/// Reads a `<rel_no_ext>.{dds,png}` entry directly from a `.zip` texture pack archive
/// (`ZIP_STORED` or `DEFLATE`, 32-bit or ZIP64), using the process-wide Central Directory cache.
pub(super) fn read_relative_texture_from_stored_zip(
    zip_path: &Path,
    rel_no_ext: &str,
) -> Option<DecodedTexture> {
    let (entry_name, payload) = read_raw_texture_bytes_from_stored_zip(zip_path, rel_no_ext)?;
    decode_texture_bytes(&payload, Path::new(&entry_name)).ok()
}

/// Parses the Central Directory of a `ZIP_STORED` / `DEFLATE` (32-bit or ZIP64) archive once and
/// returns a preallocated [`ZipEntryIndex`] with deduplicated `Arc<str>` entry names (`SH2-297`).
pub(crate) fn build_stored_zip_central_directory_index(zip_path: &Path) -> Option<ZipEntryIndex> {
    let mut file = fs::File::open(zip_path).ok()?;
    let file_len = file.metadata().ok()?.len();
    if file_len < 22 {
        return None;
    }

    // Read the last 65 KB to locate the End of Central Directory (EOCD / ZIP64 EOCD Locator)
    let tail_len = file_len.min(65557) as usize;
    file.seek(SeekFrom::End(-(tail_len as i64))).ok()?;
    let mut tail = vec![0u8; tail_len];
    file.read_exact(&mut tail).ok()?;

    let mut eocd_pos = None;
    for i in (0..=tail_len.saturating_sub(22)).rev() {
        if &tail[i..i + 4] == b"PK\x05\x06" {
            eocd_pos = Some(i);
            break;
        }
    }
    let eocd_idx = eocd_pos?;

    let mut total_entries =
        u16::from_le_bytes(tail[eocd_idx + 10..eocd_idx + 12].try_into().ok()?) as u64;
    let mut cd_size =
        u32::from_le_bytes(tail[eocd_idx + 12..eocd_idx + 16].try_into().ok()?) as u64;
    let mut cd_offset =
        u32::from_le_bytes(tail[eocd_idx + 16..eocd_idx + 20].try_into().ok()?) as u64;

    // Check for ZIP64 End of Central Directory Locator (`PK\x06\x07`) 20 bytes before EOCD
    if eocd_idx >= 20 && &tail[eocd_idx - 20..eocd_idx - 16] == b"PK\x06\x07" {
        let zip64_eocd_ofs = u64::from_le_bytes(tail[eocd_idx - 12..eocd_idx - 4].try_into().ok()?);
        let mut z64_hdr = [0u8; 56];
        if file.seek(SeekFrom::Start(zip64_eocd_ofs)).is_ok()
            && file.read_exact(&mut z64_hdr).is_ok()
            && &z64_hdr[0..4] == b"PK\x06\x06"
        {
            total_entries = u64::from_le_bytes(z64_hdr[32..40].try_into().ok()?);
            cd_size = u64::from_le_bytes(z64_hdr[40..48].try_into().ok()?);
            cd_offset = u64::from_le_bytes(z64_hdr[48..56].try_into().ok()?);
        }
    }

    if cd_offset.checked_add(cd_size)? > file_len || cd_size > 32 * 1024 * 1024 {
        return None;
    }

    file.seek(SeekFrom::Start(cd_offset)).ok()?;
    let mut cd_buf = vec![0u8; cd_size as usize];
    file.read_exact(&mut cd_buf).ok()?;

    // Preallocate index maps from EOCD entry count, bounded by the minimum 46-byte CD record size.
    let est_entries = total_entries.min(cd_size / 46) as usize;
    let mut entries_lower = HashMap::with_capacity(est_entries);
    let mut wrapper_stripped_lower = HashMap::with_capacity(est_entries);
    let mut original_names = Vec::with_capacity(est_entries);
    let mut pos = 0usize;
    while pos + 46 <= cd_buf.len() && &cd_buf[pos..pos + 4] == b"PK\x01\x02" {
        let compression = u16::from_le_bytes(cd_buf[pos + 10..pos + 12].try_into().ok()?);
        let mut comp_size = u32::from_le_bytes(cd_buf[pos + 20..pos + 24].try_into().ok()?) as u64;
        let mut uncomp_size =
            u32::from_le_bytes(cd_buf[pos + 24..pos + 28].try_into().ok()?) as u64;
        let name_len = u16::from_le_bytes(cd_buf[pos + 28..pos + 30].try_into().ok()?) as usize;
        let extra_len = u16::from_le_bytes(cd_buf[pos + 30..pos + 32].try_into().ok()?) as usize;
        let comment_len = u16::from_le_bytes(cd_buf[pos + 32..pos + 34].try_into().ok()?) as usize;
        let mut local_hdr_ofs =
            u32::from_le_bytes(cd_buf[pos + 42..pos + 46].try_into().ok()?) as u64;

        let name_start = pos + 46;
        let extra_start = name_start + name_len;
        let next_pos = extra_start + extra_len + comment_len;
        if next_pos > cd_buf.len() {
            break;
        }

        if compression == 0 || compression == 8 {
            if let Ok(entry_name) = std::str::from_utf8(&cd_buf[name_start..extra_start]) {
                // Parse ZIP64 extra field (`0x0001`) if any 32-bit field is `0xFFFF_FFFF`
                if uncomp_size == 0xFFFF_FFFF
                    || comp_size == 0xFFFF_FFFF
                    || local_hdr_ofs == 0xFFFF_FFFF
                {
                    let extra = &cd_buf[extra_start..extra_start + extra_len];
                    let mut ep = 0usize;
                    while ep + 4 <= extra.len() {
                        let header_id = u16::from_le_bytes(extra[ep..ep + 2].try_into().ok()?);
                        let data_sz =
                            u16::from_le_bytes(extra[ep + 2..ep + 4].try_into().ok()?) as usize;
                        ep += 4;
                        if header_id == 0x0001 && ep + data_sz <= extra.len() {
                            let mut zp = ep;
                            if uncomp_size == 0xFFFF_FFFF && zp + 8 <= ep + data_sz {
                                uncomp_size =
                                    u64::from_le_bytes(extra[zp..zp + 8].try_into().ok()?);
                                zp += 8;
                            }
                            if comp_size == 0xFFFF_FFFF && zp + 8 <= ep + data_sz {
                                comp_size = u64::from_le_bytes(extra[zp..zp + 8].try_into().ok()?);
                                zp += 8;
                            }
                            if local_hdr_ofs == 0xFFFF_FFFF && zp + 8 <= ep + data_sz {
                                local_hdr_ofs =
                                    u64::from_le_bytes(extra[zp..zp + 8].try_into().ok()?);
                            }
                            break;
                        }
                        ep += data_sz;
                    }
                }
                let loc = ZipEntryLoc {
                    local_hdr_ofs,
                    comp_size,
                    uncomp_size,
                };
                let normalized = entry_name.replace('\\', "/");
                let has_upper = normalized.bytes().any(|b| b.is_ascii_uppercase());
                let (orig_arc, lower_arc): (Arc<str>, Arc<str>) = if has_upper {
                    let lower: Arc<str> = Arc::from(normalized.to_ascii_lowercase());
                    (Arc::from(normalized), lower)
                } else {
                    let shared: Arc<str> = Arc::from(normalized);
                    (Arc::clone(&shared), shared)
                };
                if let Some((_, rest)) = lower_arc.split_once('/') {
                    if !rest.is_empty() {
                        wrapper_stripped_lower.entry(Arc::from(rest)).or_insert(loc);
                    }
                }
                entries_lower.insert(lower_arc, loc);
                original_names.push(orig_arc);
            }
        }
        pos = next_pos;
    }

    Some(ZipEntryIndex {
        entries_lower,
        wrapper_stripped_lower,
        original_names,
    })
}

#[cfg(test)]
mod tests;
