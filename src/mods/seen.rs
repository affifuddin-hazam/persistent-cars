//! The vehicles in the game's vehicle pool, read from memory (no game function is called): their models, where they
//! are, their objects and entity numbers. Found for GhostMenu's vehicle logger (2026-12-08).

use super::natives;
use super::{read_u32, read_u64};

/// The most pool items looked at.
const MOST: u32 = 8192;

/// The per-world pools of entity objects (a pointer per world); world 2 holds the vehicles (2026-12-08, live:
/// entries there carry ECS ids of world 2, `0x4E68150` takes only that world for cars).
const WORLD_POOLS: usize = 0x0ABB_E7C0;
const VEHICLE_WORLD: usize = 2;
/// The model-index table the game's own entity-model reader (`0x140C51630` -> `0x144E929D0`) uses:
/// presence bits, entries, entry stride.
const MODEL_BITS: usize = 0x76D_5CC0;
const MODEL_ENTRIES: usize = 0x76D_5C98;
const MODEL_STRIDE: usize = 0x76D_5CA0;


/// The vehicles in the game's vehicle pool: (model, world position), read only (no game function is called).
/// Entry object: +0x20 archetype, archetype +0x5C model index; index -> entry (+0x60 = the model key), as the game
/// reads it in `0x140C51630`. An entry counts when its ECS id (+0x9C) names its own slot in world 2.
/// The vehicles in the game's vehicle pool: (model, world position, the vehicle's object), read only.
pub(super) fn pool_vehicles() -> Vec<(u64, natives::Vec3, usize)> {
    pool_vehicles_with_ids().into_iter().map(|(m, at, object, _)| (m, at, object)).collect()
}

/// The vehicles in the pool with their entity numbers (the game's ECS id at +0x9C: unique while the game runs).
pub(super) fn pool_vehicles_with_ids() -> Vec<(u64, natives::Vec3, usize, u32)> {
    let base = natives::base();
    let Some(pool) = read_u64(base + WORLD_POOLS + VEHICLE_WORLD * 8).map(|p| p as usize).filter(|p| *p != 0) else {
        return Vec::new();
    };
    let (Some(items), Some(stride), Some(capacity)) = (read_u64(pool), read_u32(pool + 8), read_u32(pool + 0xC)) else {
        return Vec::new();
    };
    let (Some(bits), Some(entries), Some(entry_stride)) =
        (read_u64(base + MODEL_BITS), read_u64(base + MODEL_ENTRIES), read_u32(base + MODEL_STRIDE))
    else {
        return Vec::new();
    };
    if items == 0 || stride == 0 || bits == 0 || entries == 0 || entry_stride == 0 {
        return Vec::new();
    }
    let mut models = Vec::new();
    // Only live items: the pool's per-item flags must have every flag it requires (freed slots keep their old data).
    let (Some(info), Some(need)) = (read_u64(pool + 0x28), read_u32(pool + 0x30)) else { return Vec::new() };
    for i in 0..capacity.min(MOST) as usize {
        let Some(flags) = read_u32(info as usize + i * 4) else { continue };
        if need & !flags != 0 {
            continue;
        }
        let object = items as usize + i * stride as usize;
        let Some(id) = read_u32(object + 0x9C) else { continue };
        if (id & 0x1FFFF) as usize != i || ((id >> 17) & 0x1F) as usize != VEHICLE_WORLD {
            continue;
        }
        let Some(archetype) = read_u64(object + 0x20).map(|a| a as usize).filter(|a| *a != 0) else { continue };
        let Some(index) = read_u32(archetype + 0x5C).map(|x| x & 0x3F_FFFF).filter(|x| *x != 0x3F_FFFF) else { continue };
        let Some([present]) = super::read::<1>(bits as usize + (index >> 3) as usize) else { continue };
        if present & (1 << (index & 7)) == 0 {
            continue;
        }
        let Some(entry) = read_u64(entries as usize + index as usize * entry_stride as usize).map(|e| e as usize) else {
            continue;
        };
        let Some(model) = (entry != 0).then(|| read_u64(entry + 0x60)).flatten().filter(|m| *m != 0) else { continue };
        // +0x70: x, y, z inside a 32 m sector, then the sector as two i16 (the game's 0x144DC3790).
        let Some(packed) = super::read::<16>(object + 0x70) else { continue };
        let f = |i: usize| f32::from_le_bytes([packed[i], packed[i + 1], packed[i + 2], packed[i + 3]]);
        let (sx, sy) = (i16::from_le_bytes([packed[12], packed[13]]), i16::from_le_bytes([packed[14], packed[15]]));
        let at = natives::Vec3 { x: f(0) + 32.0 * f32::from(sx), y: f(4) + 32.0 * f32::from(sy), z: f(8), w: 0.0 };
        models.push((model, at, object, id));
    }
    models
}
