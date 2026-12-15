//! GTA VI 1.0.2.1 (Windows x64 runner). Only called from Menyoo's simulation tick.
//! No detours, script context switching, pool writes or changes to the host DLL.
use crate::catalog::Place;
use menyoo_plugin_sdk::PluginContext;
use std::ffi::c_char;

const CREATE: u64 = 0x029e9930;
const RELEASE: u64 = 0x058ef0b0;
const SPRITE: u64 = 0x01544690;
const NAME: u64 = 0x00c1b770;
const POOL: u64 = 0x07bc6828;
const MANAGER: u64 = 0x0999abd0;
const POINT: u64 = 0x066e0090;
const STYLES: u64 = 0x0999aa00;
mod locations;
pub use locations::{View, ViewState};
const STRIDE: u64 = 0x150;

// FNV-1a of the first 64 bytes of each entry, including lookup and text-copy
// helpers. Fail closed on different title builds; never call a guessed RVA.
const CHECKS: &[(u64, u64)] = &[
    (locations::REFRESH, 0x76aba3203ba494e1),
    (0x0080eeb4, 0xc5263e05060e7528),
    (0x0080fd2c, 0xd31d03be0f7f2731),
    // Use stable windows after the loader-specific thread-local loads.
    (0x055b8f45, 0x259b365142600925),
    (0x02f04fe0, 0x3e121840c85335cf),
    (locations::SLOT_HANDLE, 0xeb01e09bcfd64685),
    (locations::ENTER + 0x1b, 0x51afcad62885a485),
    (locations::LEAVE, 0x1512f5f74941012a),
    (0x053eb690, 0xeb72602141282043),
    (locations::FIND_SLOT, 0xe1fbe0a629753ab2),
    (0x02f6a890, 0xde155727dbe1a488),
    (0x00c192b0, 0xd36aa4fe746eaefa),
    (0x0040f010, 0x7b27d7fc901cde83),
    (CREATE, 0xbca34ae5ee237845),
    (RELEASE, 0xd2c9e14773d8d0eb),
    (SPRITE, 0x19a4115516bcb46e),
    (NAME, 0x7c167cf431a422fc),
    (0xc1a840, 0x5e91f520090f6431),
    (0xc1a900, 0x39759ca9850f056f),
    (0x1f13d0, 0x2a075290b5c7c4aa),
    (0x4fb5bf0, 0x6f38ff9ecc260ab8),
];

fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}

fn pointer(p: u64) -> bool {
    (0x10000..0x8000_0000_0000).contains(&p) && p.is_multiple_of(8)
}

#[repr(C, align(16))]
struct Position([f32; 4]);

#[repr(C)]
struct Label {
    text: *const c_char,
    key: u32,
    pad: u32,
}

// A coordinate resource has no script owner. Its release method consumes the
// handle at +0x10 and has no script-dependent work when +0x38 is null.
#[repr(C, align(16))]
#[derive(Default)]
struct Resource {
    prefix: [u64; 2],
    handle: u32,
    reserved: [u32; 9],
    owner: u64,
}

type Create = unsafe extern "system" fn(&mut Resource, &u32, &Position) -> *mut Resource;
type Release = unsafe extern "system" fn(&mut Resource);
type SetSprite = unsafe extern "system" fn(u32, u32, u8);
type SetName = unsafe extern "system" fn(u64, &Label);

// Only integer and float arrays are requested from the host.
pub trait Memory {
    fn game_base(&self) -> u64;
    fn safe_read<T: Copy + 'static>(&self, address: u64) -> Option<T>;
}

impl Memory for PluginContext {
    fn game_base(&self) -> u64 {
        PluginContext::game_base(self)
    }
    fn safe_read<T: Copy + 'static>(&self, address: u64) -> Option<T> {
        PluginContext::safe_read(self, address)
    }
}

pub struct Game<M = PluginContext> {
    base: u64,
    ctx: M,
    create: Create,
    release: Release,
    sprite: SetSprite,
    name: SetName,
    locations: locations::Api,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Marker {
    pub handle: u32,
    pub provider: u64,
}

#[derive(Clone, Copy)]
pub struct Pool {
    entries: u64,
    flags: u64,
    mask: u32,
    capacity: u32,
    used: u32,
}

impl Pool {
    pub fn spare(&self) -> usize {
        // Leave headroom for missions, user pins and the game's own shops.
        self.capacity
            .saturating_sub(self.used)
            .saturating_sub((self.capacity / 4).max(128)) as usize
    }

    fn slot(&self, handle: u32) -> Option<u64> {
        let index = handle >> 8;
        (handle > 0 && handle & 0x80000080 == 0 && index < self.capacity)
            .then_some(self.entries + u64::from(index) * STRIDE)
    }

    fn live(&self, flags: u32, handle: u32) -> bool {
        flags & self.mask == self.mask && flags >> 24 == handle & 0x7f
    }
}

impl Game {
    pub fn bind(ctx: PluginContext) -> Option<Self> {
        let base = ctx.game_base();
        if !pointer(base)
            || ctx.safe_read::<[u8; 18]>(base + locations::ENTER)
                != Some([
                    0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x8b,
                    0x69, 0x1c, 0x48, 0x8b, 0x19,
                ])
            || !CHECKS.iter().all(|&(offset, expected)| {
                ctx.safe_read::<[u8; 64]>(base + offset)
                    .is_some_and(|b| digest(&b) == expected)
            })
        {
            return None;
        }
        // SAFETY: verified x64 title code above. These are resource methods,
        // not MAP script-native handlers. The latter require a current script.
        unsafe {
            Some(Self {
                base,
                ctx,
                locations: locations::Api::bind(base),
                create: std::mem::transmute::<usize, Create>((base + CREATE) as usize),
                release: std::mem::transmute::<usize, Release>((base + RELEASE) as usize),
                sprite: std::mem::transmute::<usize, SetSprite>((base + SPRITE) as usize),
                name: std::mem::transmute::<usize, SetName>((base + NAME) as usize),
            })
        }
    }
}

impl<M: Memory> Game<M> {
    pub fn style_ready(&self, style: u32) -> bool {
        // Sorted table of 40-byte style descriptors, keyed by JOAAT.
        let Some(data) = self
            .ctx
            .safe_read::<u64>(self.base + STYLES)
            .filter(|p| pointer(*p))
        else {
            return false;
        };
        let mut hi = self
            .ctx
            .safe_read::<u16>(self.base + STYLES + 8)
            .unwrap_or(0) as u64;
        let mut lo = 0;
        while lo < hi {
            let mid = (lo + hi) / 2;
            match self.ctx.safe_read::<u32>(data + 40 * mid) {
                Some(key) if key == style => return true,
                Some(key) if key < style => lo = mid + 1,
                Some(_) => hi = mid,
                None => break,
            }
        }
        false
    }

    pub fn pool(&self) -> Option<Pool> {
        if self.ctx.game_base() != self.base {
            return None;
        }
        let manager = self
            .ctx
            .safe_read::<u64>(self.base + MANAGER)
            .filter(|p| pointer(*p))?;
        let vtable = self.ctx.safe_read::<u64>(manager)?;
        // The singleton exists before its queues are attached and during
        // teardown. Both embedded callbacks are bound only during gameplay.
        if vtable != self.base + 0x061a4cd0
            || self.ctx.safe_read::<u64>(manager + 0x1040)? != manager
            || self.ctx.safe_read::<u64>(manager + 0x1068)? != manager
        {
            return None;
        }
        let pool = self
            .ctx
            .safe_read::<u64>(self.base + POOL)
            .filter(|p| pointer(*p))?;
        let header = self.ctx.safe_read::<[u64; 7]>(pool)?;
        let p = Pool {
            entries: header[0],
            flags: header[5],
            mask: header[6] as u32,
            capacity: (header[1] >> 32) as u32,
            used: header[2] as u32,
        };
        (header[1] as u32 == STRIDE as u32
            && pointer(p.entries)
            && (0x10000..0x8000_0000_0000).contains(&p.flags)
            && p.flags.is_multiple_of(4)
            && p.mask == 0x00ff_ffff
            && (128..=65536).contains(&p.capacity)
            && p.used <= p.capacity)
            .then_some(p)
    }

    // A generation, a point provider, and its original coordinates all have to
    // agree. Never remove by pool index or by proximity to a location.
    // None means a transient read failure. Some(None) means a stale handle.
    fn inspect(&self, pool: Pool, handle: u32, place: &Place) -> Option<Option<Marker>> {
        let Some(blip) = pool.slot(handle) else {
            return Some(None);
        };
        let flag_ptr = pool.flags + 4 * u64::from(handle >> 8);
        let flags = self.ctx.safe_read::<u32>(flag_ptr)?;
        if !pool.live(flags, handle) {
            return Some(None);
        }
        let meta = self.ctx.safe_read::<[u32; 3]>(blip + 0x140)?;
        if meta[0] != handle
            || meta[1] != handle >> 8
            || meta[2] & 0xff0000 != 0
            || meta[2] & 0xff00 == 0
        {
            return Some(None);
        }
        let provider = self.ctx.safe_read::<u64>(blip + 0xb0)?;
        if !pointer(provider)
            || self.ctx.safe_read::<u64>(provider)? != self.base + POINT
            || self.ctx.safe_read::<[f32; 3]>(provider + 16)? != place.xyz
            || self.ctx.safe_read::<u32>(flag_ptr)? != flags
        {
            return Some(None);
        }
        Some(Some(Marker { handle, provider }))
    }

    pub fn owns(&self, pool: Pool, marker: Marker, place: &Place) -> Option<bool> {
        Some(self.inspect(pool, marker.handle, place)? == Some(marker))
    }

    pub fn add(&self, pool: Pool, place: &Place) -> Option<Marker> {
        if place.linked || !self.style_ready(place.style) {
            return None;
        }
        let [x, y, z] = place.xyz;
        let position = Position([x, y, z, 0.0]);
        let mut resource = Resource::default();
        // SAFETY: simulation tick with active manager, style & free pool slots.
        // The constructor copies the aligned point and retains one reference.
        unsafe {
            (self.create)(&mut resource, &place.style, &position);
        }
        if resource.handle == 0 || resource.owner != 0 {
            return None;
        }
        let Some(Some(marker)) = self.inspect(pool, resource.handle, place) else {
            // SAFETY: roll back this constructor's own fresh reference only.
            unsafe {
                (self.release)(&mut resource);
            }
            return None;
        };
        let label = Label {
            text: place.name.as_ptr(),
            key: 0,
            pad: 0,
        };
        let blip = pool.slot(marker.handle)?;
        // SAFETY: inspected a live point. The game copies the C string in both
        // immediate and queued paths. No pointer into this DLL is retained.
        unsafe {
            if place.override_sprite {
                (self.sprite)(marker.handle, place.sprite, 0);
            }
            (self.name)(blip, &label);
        }
        Some(marker)
    }

    pub fn remove(&self, pool: Pool, marker: Marker, place: &Place) -> Option<()> {
        if self.owns(pool, marker, place)? {
            let mut resource = Resource {
                handle: marker.handle,
                ..Resource::default()
            };
            // SAFETY: 1.0.2.1 resource release uses only handle and owner. This
            // consumes our one outstanding reference, even for deferred removal.
            unsafe {
                (self.release)(&mut resource);
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod simulation;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_and_generation() {
        assert_eq!(size_of::<Resource>(), 64);
        assert_eq!(std::mem::offset_of!(Resource, handle), 0x10);
        assert_eq!(std::mem::offset_of!(Resource, owner), 0x38);
        assert_eq!(size_of::<Label>(), 16);
        assert_eq!(align_of::<Position>(), 16);
        let mut pool = Pool {
            entries: 0x10000,
            flags: 0x40000,
            mask: 0xffffff,
            capacity: 2048,
            used: 1200,
        };
        assert_eq!(pool.spare(), 336);
        assert_eq!(pool.slot(0x203), Some(0x10000 + 2 * STRIDE));
        assert_eq!(pool.slot(0), None);
        assert_eq!(pool.slot(2048 << 8), None);
        assert_eq!(pool.slot(0x283), None);
        assert!(pool.live(0x03ffffff, 0x203));
        assert!(!pool.live(0x04ffffff, 0x203));
        assert!(!pool.live(0x03000010, 0x203));
        pool.used = 2047;
        assert_eq!(pool.spare(), 0);
    }
}
