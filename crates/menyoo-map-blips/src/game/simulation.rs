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
    if *style == STORE && pos.0[3] == 0.0 {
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
        create,
        release,
        sprite,
        name,
    }
}

#[test]
fn wait_for_manager_and_style() {
    let game = fixture();
    assert!(game.pool().is_some() && game.style_ready());
    put(MGR + 0x1068, 0u64);
    assert!(game.pool().is_none());
    put(STYLE_TABLE + 80, 0x300u32);
    assert!(!game.style_ready());
}

#[test]
fn resource_roundtrip_and_recycled_slots() {
    let game = fixture();
    let pool = game.pool().unwrap();
    let places = crate::catalog::load(None).unwrap();
    for p in &places {
        let marker = game.add(pool, p).unwrap();
        assert_eq!(game.owns(pool, marker, p), Some(true));
        STATE.with_borrow(|s| {
            assert_eq!(s.sprite, Some((ID, p.sprite, 0)));
            assert_eq!(s.label.as_ref(), Some(&(BLIP, p.name.clone())));
        });
        game.remove(pool, marker, p).unwrap();
        game.remove(pool, marker, p).unwrap();
    }
    STATE.with_borrow(|s| assert_eq!(s.released.len(), places.len()));
    let p = &places[0];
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
