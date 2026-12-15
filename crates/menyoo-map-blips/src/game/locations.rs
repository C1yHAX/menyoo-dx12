//! Use the title's content-location slots for native places. A plain coordinate
//! blip has no entry in the reverse lookup used by the pause-map card provider.
//! The discovery event/setter (stats, save, unlock notifications) is never called.
use super::{Game, Memory, Pool, pointer};
use crate::catalog::Site;
use std::sync::atomic::{AtomicU32, Ordering};

pub(super) const ENTER: u64 = 0x4b40;
pub(super) const LEAVE: u64 = 0x4d9dab0;
pub(super) const REFRESH: u64 = 0x80eda0;
pub(super) const SLOT_HANDLE: u64 = 0x5ed08b0;
pub(super) const FIND_SLOT: u64 = 0x2f6a7c0;
const LOCK: u64 = 0x9e25330;
const TABLE: u64 = 0x9e25070;
const EVALUATING: u64 = 0x9e255e8;
const EVALUATED_FLAGS: u64 = 0x9e25620;
const UNLOCKED: u64 = 0xffffffff00000000;
const DISCOVERED: u32 = 1;
const BLOCKED: u32 = 2 | 4 | 8;
const MAX_SLOTS: u32 = 32;

type LockFn = unsafe extern "system" fn(u64);
type Refresh = unsafe extern "system" fn(u64, &mut u32) -> u8;

type FindSlot = unsafe extern "system" fn(&mut u32, u32, &mut u32, u8);
type SlotHandle = unsafe extern "system" fn(u64) -> u32;

pub(super) struct Api {
    pub(super) find_slot: FindSlot,
    pub(super) slot_handle: SlotHandle,
    pub(super) enter: LockFn,
    pub(super) leave: LockFn,
    pub(super) refresh: Refresh,
}

impl Api {
    pub(super) unsafe fn bind(base: u64) -> Self {
        // SAFETY: Game::bind verifies the lock pair, the refresh function,
        // its call sites and the layout-dependent lookups for this title.
        unsafe {
            Self {
                slot_handle: std::mem::transmute::<usize, SlotHandle>(
                    (base + SLOT_HANDLE) as usize,
                ),
                find_slot: std::mem::transmute::<usize, FindSlot>((base + FIND_SLOT) as usize),
                enter: std::mem::transmute::<usize, LockFn>((base + ENTER) as usize),
                leave: std::mem::transmute::<usize, LockFn>((base + LEAVE) as usize),
                refresh: std::mem::transmute::<usize, Refresh>((base + REFRESH) as usize),
            }
        }
    }
}

struct Lock(u64, LockFn);
impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: paired with the successful enter below on this same tick.
        unsafe { (self.1)(self.0) }
    }
}

struct Preview<'a>(&'a AtomicU32);
impl Drop for Preview<'_> {
    fn drop(&mut self) {
        // Only undo the one bit this call changed. Never restore an old word.
        self.0.fetch_and(!DISCOVERED, Ordering::SeqCst);
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewState {
    #[default]
    Off,
    Missing,
    Blocked,
    Known,
    Empty,
    Visible,
}

pub struct View {
    pub site: Site,
    pub state: ViewState,
    pub touched: bool,
    confirmed: Option<(u32, u32)>,
}

impl View {
    pub fn new(site: Site) -> Self {
        Self {
            site,
            state: ViewState::Off,
            touched: false,
            confirmed: None,
        }
    }
}

struct Location {
    runtime: u64,
    flags: u32,
    slots: u64,
    count: u32,
    live: Option<(u32, u32)>,
}

// The entry's key, not its name or distance from a shop door, is authoritative.
// Bounded probing mirrors the title's location hash table. A bucket contains
// 16 control bytes and 16 0xd0-byte entries. 0x80 is the empty sentinel.
impl<M: Memory> Game<M> {
    fn find(&self, key: u32) -> Option<Option<u64>> {
        let n = self.ctx.safe_read::<u32>(self.base + TABLE)?;
        let data = self.ctx.safe_read::<u64>(self.base + TABLE + 8)?;
        if !n.is_power_of_two() || n > 65536 || !pointer(data) || key == 0 {
            return None;
        }
        for probe in 0..n.min(128) {
            let bucket = ((key >> 7) + probe) & (n - 1);
            let start = data + u64::from(bucket) * 0xd10;
            let controls = self.ctx.safe_read::<[u8; 16]>(start)?;
            for (i, &v) in controls.iter().enumerate() {
                if v == (key & 0x7f) as u8 {
                    let entry = start + 16 + i as u64 * 0xd0;
                    if self.ctx.safe_read::<u32>(entry)? == key {
                        return Some(Some(entry + 8));
                    }
                }
            }
            if controls.contains(&0x80) {
                return Some(None);
            }
        }
        None
    }

    fn location(&self, pool: Pool, key: u32, rt: u64) -> Option<Location> {
        let read_ptr = |a| self.ctx.safe_read::<u64>(a).filter(|p| pointer(*p));
        let def = read_ptr(rt)?;
        if self.ctx.safe_read::<u32>(def)? != key {
            return None;
        }
        let count = self.ctx.safe_read::<u32>(rt + 0x4c)?;
        if count == 0 || count > MAX_SLOTS || self.ctx.safe_read::<u32>(def + 0x2c)? != count {
            return None;
        }
        let slots = read_ptr(rt + 0x50)?;
        let templates = read_ptr(def + 0x30)?;
        let mut group = read_ptr(rt + 8)?;
        let mut flags = self.ctx.safe_read::<u32>(rt + 0x10)?;
        // The map evaluator takes the union of local and parent flags.
        for depth in 0..16 {
            let meta = read_ptr(group + 0x10)?;
            self.ctx.safe_read::<u32>(meta + 0x34)?;
            flags |= self.ctx.safe_read::<u32>(group + 0x68)?;
            let parent = self.ctx.safe_read::<u64>(group + 8)?;
            if parent == 0 {
                break;
            }
            if depth == 15 || !pointer(parent) {
                return None;
            }
            group = parent;
        }
        let mut live = None;
        let mut available = false;
        for i in 0..u64::from(count) {
            let coords = self.ctx.safe_read::<[f32; 3]>(templates + 32 * i)?;
            if !coords.iter().all(|v| v.is_finite() && v.abs() < 50000.0) {
                return None;
            }
            let slot = slots + 64 * i;
            if self.ctx.safe_read::<u8>(slot + 0x34)? != 0 {
                continue;
            }
            available = true;
            // A streamed entity can supply the marker in place of the
            // coordinate handle. Use the same resolution as the reverse lookup.
            let entity = self.ctx.safe_read::<u32>(slot + 0x20)?;
            let fallback = self.ctx.safe_read::<u32>(slot + 0x2c)?;
            let handle = if entity & 0x1ffff == 0x1ffff {
                fallback
            } else {
                // SAFETY: valid location slot under the map lock. The game's
                // resolver checks the entity generation before using it.
                unsafe { (self.locations.slot_handle)(slot) }
            };
            if let Some(blip) = pool.slot(handle) {
                let stamp = self
                    .ctx
                    .safe_read::<u32>(pool.flags + u64::from(handle >> 8) * 4)?;
                if pool.live(stamp, handle) && self.ctx.safe_read::<u32>(blip + 0x140)? == handle {
                    live = Some((handle, i as u32));
                }
            }
        }
        if !available {
            flags |= BLOCKED;
        }
        Some(Location {
            runtime: rt,
            flags,
            slots,
            count,
            live,
        })
    }

    pub fn locations_ready(&self) -> bool {
        self.ctx
            .safe_read::<u32>(self.base + TABLE)
            .is_some_and(|v| v.is_power_of_two() && v <= 65536)
            && self
                .ctx
                .safe_read::<u64>(self.base + TABLE + 8)
                .is_some_and(pointer)
    }

    // Returns false if the renderer is busy or the pool has too little space.
    // Called only on the simulation tick with a validated manager.
    pub fn update_site(&self, pool: Pool, view: &mut View, on: bool, spare: &mut usize) -> bool {
        let lock = self.base + LOCK;
        if self.ctx.safe_read::<u64>(lock) != Some(UNLOCKED) {
            return false;
        }
        // SAFETY: same recursive location lock used by the 1.0.2.1 map worker.
        unsafe { (self.locations.enter)(lock) };
        let _lock = Lock(lock, self.locations.leave);
        let key = view.site.key;
        if !view.touched || !on {
            view.confirmed = None;
        }
        let Some(found) = self.find(key) else {
            return false;
        };
        let Some(rt) = found else {
            view.state = ViewState::Missing;
            view.touched = false;
            return true;
        };
        let Some(place) = self.location(pool, key, rt) else {
            view.state = ViewState::Missing;
            // Keep the cleanup request across a temporarily unreadable slot.
            return on || !view.touched;
        };
        if place.flags & (DISCOVERED | BLOCKED) != 0 {
            view.state = if place.flags & BLOCKED == 0 {
                ViewState::Known
            } else {
                ViewState::Blocked
            };
            view.touched = false;
            return true;
        }
        if on && view.touched && place.live.is_some() && place.live == view.confirmed {
            view.state = ViewState::Visible;
            return true;
        }
        if !on && !view.touched {
            view.state = ViewState::Off;
            return true;
        }
        if on && *spare < place.count as usize {
            return false;
        }
        // Scope the discovered bit to this synchronous map evaluation. The
        // engine uses the real runtime/slot pointers for reverse lookup. Never
        // give it a stack copy, which it could retain after the call.
        let preview = if on {
            // SAFETY: rt is the validated, aligned live table entry under the
            // location lock. Flags are a mutable u32 at +0x10 in this build.
            let flags = unsafe { AtomicU32::from_ptr((place.runtime + 0x10) as *mut u32) };
            let old = flags.load(Ordering::SeqCst);
            if old & (DISCOVERED | BLOCKED) != 0
                || flags
                    .compare_exchange(old, old | DISCOVERED, Ordering::SeqCst, Ordering::SeqCst)
                    .is_err()
            {
                return false;
            }
            Some(Preview(flags))
        } else {
            None
        };
        let mut counter = 0;
        // SAFETY: same (runtime, local counter) contract as the title's
        // per-group refresh. This is not a script action or an unlock event.
        unsafe { (self.locations.refresh)(place.runtime, &mut counter) };
        drop(preview);
        if on && self.ctx.safe_read::<u64>(self.base + EVALUATING) == Some(rt) {
            // SAFETY: the evaluator scratch word belongs to this refresh under
            // the same guard. Its low bit was clear before the scoped preview.
            unsafe { AtomicU32::from_ptr((self.base + EVALUATED_FLAGS) as *mut u32) }
                .fetch_and(!DISCOVERED, Ordering::SeqCst);
        }
        view.touched = on;
        view.confirmed = None;
        view.state = ViewState::Off;
        if on {
            *spare -= place.count as usize;
            view.state = ViewState::Empty;
            if let Some(after) = self.location(pool, key, rt)
                && after.slots == place.slots
                && let Some((handle, index)) = after.live
            {
                let (mut owner, mut slot) = (0, 0);
                // SAFETY: checked live handle. Ask the same reverse lookup as
                // the map UI for its direct owner, without redirecting to a
                // linked sublocation. Both result pointers are stack-local.
                unsafe { (self.locations.find_slot)(&mut owner, handle, &mut slot, 0) };
                if owner == key && slot == index {
                    view.confirmed = after.live;
                    view.state = ViewState::Visible;
                } else {
                    // A marker with no matching direct owner must not be left
                    // as a decorative duplicate. Return the decision to GTA.
                    // SAFETY: same locked runtime, original flags restored.
                    unsafe { (self.locations.refresh)(place.runtime, &mut counter) };
                    view.touched = false;
                }
            }
        }
        true
    }
}
