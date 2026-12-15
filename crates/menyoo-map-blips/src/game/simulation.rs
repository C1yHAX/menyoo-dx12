//! Synthetic game image for the resource path. No game installation needed.
use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::{CStr, CString};

const BASE: u64 = 0x140000000;
const MGR: u64 = 0x10000;
const HEADER: u64 = 0x20000;
const FLAGS: u64 = 0x30004;
const DATA: u64 = 0x40000;
const BLIP: u64 = DATA + 2 * STRIDE;
const POS: u64 = 0x60000;
const STYLE_TABLE: u64 = 0x80000;
const STORE: u32 = 0xff09764c;
const ID: u32 = 0x203;

#[derive(Default)]
struct Fixture {
    values: BTreeMap<u64, Box<dyn std::any::Any>>,
    released: Vec<u32>,
    sprite: Option<(u32, u32, u8)>,
    label: Option<(u64, CString)>,
}

thread_local! { static STATE:RefCell<Fixture> = RefCell::default(); }

fn put<T: 'static>(addr: u64, v: T) {
    STATE.with_borrow_mut(|s| {
        s.values.insert(addr, Box::new(v));
    });
}

struct Sim;
impl Memory for Sim {
    fn game_base(&self) -> u64 {
        BASE
    }
    fn safe_read<T: Copy + 'static>(&self, address: u64) -> Option<T> {
        STATE.with_borrow(|s| s.values.get(&address)?.downcast_ref::<T>().copied())
    }
}

extern "system" fn create(res: &mut Resource, style: &u32, pos: &Position) -> *mut Resource {
    if *style != 0 && pos.0[3] == 0.0 {
        STATE.with_borrow_mut(|s| s.sprite = None);
        res.handle = ID;
        put(FLAGS + 8, 0x03ffffffu32);
        put(BLIP + 0x140, [ID, 2, 0x100]);
        put(BLIP + 0xb0, POS);
        put(POS, BASE + POINT);
        put(POS + 16, [pos.0[0], pos.0[1], pos.0[2]]);
    }
    res
}
extern "system" fn release(res: &mut Resource) {
    STATE.with_borrow_mut(|s| s.released.push(res.handle));
    res.handle = 0;
    put(FLAGS + 8, 0x04000010u32);
}
extern "system" fn sprite(handle: u32, sprite: u32, rename: u8) {
    STATE.with_borrow_mut(|s| s.sprite = Some((handle, sprite, rename)));
}
extern "system" fn name(slot: u64, label: &Label) {
    // SAFETY: add supplies a NUL-terminated CString for the duration of this call.
    let text = unsafe { CStr::from_ptr(label.text) }.to_owned();
    STATE.with_borrow_mut(|s| s.label = Some((slot, text)));
}

extern "system" fn unbound(owner: &mut u32, _handle: u32, _slot: &mut u32, _redirect: u8) {
    *owner = 0;
}
extern "system" fn entity_handle(_slot: u64) -> u32 {
    ID
}
extern "system" fn noop(_addr: u64) {}
extern "system" fn unused(_addr: u64, _counter: &mut u32) -> u8 {
    0
}

fn fixture() -> Game<Sim> {
    STATE.replace(Fixture::default());
    put(BASE + MANAGER, MGR);
    put(MGR, BASE + 0x061a4cd0);
    put(MGR + 0x1040, MGR);
    put(MGR + 0x1068, MGR);
    put(BASE + POOL, HEADER);
    put(
        HEADER,
        [DATA, (2048 << 32) | STRIDE, 500, 0, 0, FLAGS, 0xffffff],
    );
    put(BASE + STYLES, STYLE_TABLE);
    put(BASE + STYLES + 8, 3u16);
    for (i, key) in [0x100, 0x200, STORE].into_iter().enumerate() {
        put(STYLE_TABLE + (i as u64) * 40, key);
    }
    Game {
        ctx: Sim,
        base: BASE,
        locations: locations::Api {
            slot_handle: entity_handle,
            find_slot: unbound,
            enter: noop,
            leave: noop,
            refresh: unused,
        },
        create,
        release,
        sprite,
        name,
    }
}

#[test]
fn wait_for_manager_and_style() {
    let game = fixture();
    assert!(game.pool().is_some() && game.style_ready(STORE));
    put(MGR + 0x1068, 0u64);
    assert!(game.pool().is_none());
    put(STYLE_TABLE + 80, 0x300u32);
    assert!(!game.style_ready(STORE));
}

#[test]
fn resource_roundtrip_and_recycled_slots() {
    let game = fixture();
    let pool = game.pool().unwrap();
    let places = crate::catalog::load(None).unwrap();
    let places: Vec<_> = places.into_iter().filter(|p| !p.linked).collect();
    put(BASE + STYLES + 8, 1u16);
    for p in &places {
        put(STYLE_TABLE, p.style);
        let marker = game.add(pool, p).unwrap();
        assert_eq!(game.owns(pool, marker, p), Some(true));
        STATE.with_borrow(|s| {
            assert_eq!(s.sprite, p.override_sprite.then_some((ID, p.sprite, 0)));
            assert_eq!(s.label.as_ref(), Some(&(BLIP, p.name.clone())));
        });
        game.remove(pool, marker, p).unwrap();
        game.remove(pool, marker, p).unwrap();
    }
    STATE.with_borrow(|s| assert_eq!(s.released.len(), places.len()));
    let p = &places[0];
    put(STYLE_TABLE, p.style);
    let marker = game.add(pool, p).unwrap();
    STATE.with_borrow_mut(|s| s.values.remove(&(POS + 16)));
    assert!(game.remove(pool, marker, p).is_none());
    put(POS + 16, places[1].xyz);
    game.remove(pool, marker, p).unwrap();
    put(POS + 16, p.xyz);
    put(FLAGS + 8, 0x04ffffffu32);
    game.remove(pool, marker, p).unwrap();
    STATE.with_borrow(|s| assert_eq!(s.released.len(), places.len()));
}

// Eager Beaver Express. An unrelated location shares its bucket fingerprint.
// The real state word is backed by an aligned, thread-local atomic in this test.
mod content {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    const KEY: u32 = 0x69fddb54;
    const DEF: u64 = 0x100000;
    const GROUP: u64 = 0x200000;
    const META: u64 = 0x300000;
    const SLOTS: u64 = 0x400000;
    const TEMPLATES: u64 = 0x500000;
    const LOCK: u64 = BASE + 0x9e25330;
    const FREE: u64 = 0xffffffff00000000;
    thread_local! {
        static WORD: AtomicU32 = const { AtomicU32::new(0) };
        static OBSERVED: RefCell<Vec<(u64,u32)>> = const { RefCell::new(Vec::new()) };
    }
    fn rt() -> u64 {
        WORD.with(|w| w.as_ptr() as u64 - 16)
    }
    fn state(value: u32) {
        WORD.with(|w| w.store(value, Ordering::SeqCst));
        put(rt() + 16, value);
    }
    extern "system" fn enter(lock: u64) {
        put(lock, 1u64);
    }
    extern "system" fn leave(lock: u64) {
        put(lock, FREE);
    }
    extern "system" fn draw(runtime: u64, counter: &mut u32) -> u8 {
        let flags = WORD.with(|w| w.load(Ordering::SeqCst));
        OBSERVED.with_borrow_mut(|v| v.push((runtime, flags)));
        *counter += 1;
        put(SLOTS + 0x2c, if flags & 1 != 0 { ID } else { 0u32 });
        put(FLAGS + 8, 0x03ffffffu32);
        put(BLIP + 0x140, ID);
        0
    }

    extern "system" fn reverse(owner: &mut u32, handle: u32, slot: &mut u32, redirect: u8) {
        if handle == ID && redirect == 0 {
            *owner = KEY;
            *slot = 0;
        }
    }
    fn location() -> (Game<Sim>, Pool, View) {
        let mut game = fixture();
        game.locations = locations::Api {
            enter,
            slot_handle: entity_handle,
            find_slot: reverse,
            leave,
            refresh: draw,
        };
        let runtime = rt();
        state(0x20);
        let start = runtime - 24 - 0xd0;
        put(BASE + 0x9e25070, 1u32);
        put(BASE + 0x9e25078, start);
        let mut controls = [0x80u8; 16];
        controls[0] = (KEY & 0x7f) as u8;
        controls[1] = controls[0];
        put(start, controls);
        put(start + 16, KEY ^ 0x100);
        put(runtime - 8, KEY);
        put(LOCK, FREE);
        put(runtime, DEF);
        put(DEF, KEY);
        put(runtime + 8, GROUP);
        put(GROUP + 0x10, META);
        put(META + 0x34, 3u32);
        put(GROUP + 0x68, 0u32);
        put(GROUP + 8, 0u64);
        put(runtime + 0x4c, 1u32);
        put(DEF + 0x2c, 1u32);
        put(DEF + 0x30, TEMPLATES);
        put(TEMPLATES, [-6333.3f32, 2750.4, 12.7]);
        put(runtime + 0x50, SLOTS);
        put(SLOTS + 0x34, 0u8);
        put(SLOTS + 0x20, 0x1ffffu32);
        put(SLOTS + 0x2c, 0u32);
        let pool = game.pool().unwrap();
        let site = crate::catalog::sites()
            .unwrap()
            .into_iter()
            .find(|s| s.key == KEY)
            .unwrap();
        (game, pool, View::new(site))
    }

    #[test]
    fn native_card_uses_engine_slot_and_restores_state() {
        let (game, pool, mut v) = location();
        let mut spare = 4;
        assert!(game.locations_ready());
        assert!(game.update_site(pool, &mut v, true, &mut spare));
        assert_eq!(v.state, ViewState::Visible);
        assert!(v.touched);
        assert_eq!(spare, 3);
        assert_eq!(WORD.with(|w| w.load(Ordering::SeqCst)), 0x20);
        assert_eq!(game.ctx.safe_read::<u64>(LOCK), Some(FREE));
        assert!(game.update_site(pool, &mut v, true, &mut spare));
        assert!(game.update_site(pool, &mut v, false, &mut spare));
        assert_eq!(v.state, ViewState::Off);
        assert!(!v.touched);
        OBSERVED.with_borrow(|obs| assert_eq!(*obs, [(rt(), 0x21), (rt(), 0x20)]));
        STATE.with_borrow(|s| {
            assert!(s.released.is_empty() && s.label.is_none() && s.sprite.is_none())
        });
    }

    #[test]
    fn never_hide_newly_visited_places_or_force_blocked_sites() {
        let (game, pool, mut v) = location();
        let mut spare = 10;
        assert!(game.update_site(pool, &mut v, true, &mut spare));
        state(0x21);
        assert!(game.update_site(pool, &mut v, false, &mut spare));
        assert_eq!(v.state, ViewState::Known);
        assert!(!v.touched);
        for flag in [2, 4, 8] {
            state(flag);
            assert!(game.update_site(pool, &mut v, true, &mut spare));
            assert_eq!(v.state, ViewState::Blocked);
        }
        state(0);
        put(GROUP + 0x68, 2u32);
        assert!(game.update_site(pool, &mut v, true, &mut spare));
        assert_eq!(v.state, ViewState::Blocked);
        put(GROUP + 0x68, 0u32);
        put(DEF + 0x2c, 99u32);
        assert!(game.update_site(pool, &mut v, true, &mut spare));
        assert_eq!(v.state, ViewState::Missing);
        OBSERVED.with_borrow(|obs| assert_eq!(obs.len(), 1));
    }

    #[test]
    fn handle_without_native_card_link_does_not_count() {
        let (mut game, pool, mut v) = location();
        game.locations.find_slot = unbound;
        let mut spare = 4;
        assert!(game.update_site(pool, &mut v, true, &mut spare));
        assert_eq!(v.state, ViewState::Empty);
        assert!(!v.touched);
        OBSERVED.with_borrow(|obs| assert_eq!(*obs, [(rt(), 0x21), (rt(), 0x20)]));
        assert!(game.update_site(pool, &mut v, false, &mut spare));
        assert!(!v.touched);
    }

    #[test]
    fn entity_backed_slot_remains_linked_when_coordinate_is_absent() {
        let (game, pool, mut view) = location();
        let mut spare = 4;
        assert!(game.update_site(pool, &mut view, true, &mut spare));
        put(SLOTS + 0x20, 3u32);
        put(SLOTS + 0x2c, 0u32);
        assert!(game.update_site(pool, &mut view, true, &mut spare));
        assert_eq!(view.state, ViewState::Visible);
        OBSERVED.with_borrow(|obs| assert_eq!(obs.len(), 1));
    }

    #[test]
    fn busy_registry_missing_key_and_no_headroom() {
        let (game, pool, mut v) = location();
        let mut spare = 0;
        assert!(!game.update_site(pool, &mut v, true, &mut spare));
        put(LOCK, 1u64);
        spare = 10;
        assert!(!game.update_site(pool, &mut v, true, &mut spare));
        put(LOCK, FREE);
        put(rt() - 8, KEY ^ 0x800);
        assert!(game.update_site(pool, &mut v, true, &mut spare));
        assert_eq!(v.state, ViewState::Missing);
        OBSERVED.with_borrow(|obs| assert!(obs.is_empty()));
    }
}
