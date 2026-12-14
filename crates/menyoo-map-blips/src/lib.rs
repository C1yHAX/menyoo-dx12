//! Map Blips for the single-player trainer. Menu callbacks only change the
//! requested selection. Game calls are budgeted on the host's simulation tick.
mod abi;
mod catalog;
mod game;

use catalog::{ALL, GROUPS, Layer, Place, layer_mask};
use game::{Game, Marker};
use menyoo_plugin_sdk::PluginContext;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const TITLE: &str = "Map Blips";
const BATCH: usize = 12;
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

const REGULAR: u32 = layer_mask(Layer::Regular);
const FINDS: u32 = layer_mask(Layer::Finds);
const SECRETS: u32 = layer_mask(Layer::Secrets);

struct Selection {
    layers: u32,
    groups: u32,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            layers: 0,
            groups: ALL,
        }
    }
}

impl Selection {
    fn mask(&self) -> u32 {
        self.layers & self.groups
    }

    fn set_layer(&mut self, mask: u32, on: bool) {
        if on {
            self.layers |= mask;
        } else {
            self.layers &= !mask;
        }
    }
}

struct Session {
    places: Vec<Place>,
    markers: Vec<Option<Marker>>,
    selection: Selection,
    pending: VecDeque<usize>,
    game: Option<Game>,
    error: Option<&'static str>,
    next_check: Instant,
    cursor: usize,
}

impl Session {
    fn plan(&mut self) {
        let mask = self.selection.mask();
        self.pending.clear();
        // Always release unwanted markers first, including on rapid toggles.
        for remove in [true, false] {
            for (i, p) in self.places.iter().enumerate() {
                let present = self.markers[i].is_some();
                let wanted = mask & p.group != 0;
                if present != wanted && remove == present {
                    self.pending.push_back(i);
                }
            }
        }
        self.error = None;
        self.next_check = Instant::now();
    }

    fn status(&self, ctx: PluginContext) {
        let total = self
            .places
            .iter()
            .filter(|p| p.group & self.selection.mask() != 0)
            .count();
        let count = self.markers.iter().flatten().count();
        let msg = format!("{count} Marker angelegt, {total} Orte gewählt.");
        ctx.notify(TITLE, self.error.unwrap_or("Kartenorte"), &msg);
        ctx.log_info(&format!("{TITLE} - {msg} {}", self.error.unwrap_or("")));
    }

    fn pause(&mut self, ctx: PluginContext, msg: &'static str) {
        if self.error != Some(msg) {
            self.error = Some(msg);
            self.status(ctx);
        }
        self.next_check = Instant::now() + Duration::from_secs(3);
    }

    fn step(&mut self, ctx: PluginContext) {
        let mask = self.selection.mask();
        if (self.pending.is_empty() && mask == 0) || Instant::now() < self.next_check {
            return;
        }
        if ctx.game_base() == 0 || ctx.local_ped().is_none() {
            self.pause(ctx, "Warte auf die Spielwelt");
            return;
        }
        if self.game.is_none() {
            self.game = Game::bind(ctx);
        }
        let Some(game) = &self.game else {
            self.pause(ctx, "Spielversion nicht unterstützt");
            return;
        };
        let Some(pool) = game.pool() else {
            self.pause(ctx, "Karte noch nicht bereit");
            return;
        };
        if self.pending.is_empty() {
            // Validate a bounded slice after load/reset. Never recreate the
            // entire catalog just because the player switched characters.
            for _ in 0..BATCH {
                let i = self.cursor;
                self.cursor = (self.cursor + 1) % self.places.len();
                if let Some(marker) = self.markers[i]
                    && game.owns(pool, marker, &self.places[i]) == Some(false)
                {
                    self.markers[i] = None;
                    if mask & self.places[i].group != 0 {
                        self.pending.push_back(i);
                    }
                }
            }
            self.next_check = Instant::now() + Duration::from_millis(100);
            return;
        }
        let mut spare = pool.spare();
        let mut checked_style = false;
        for _ in 0..BATCH {
            let Some(&i) = self.pending.front() else {
                break;
            };
            let place = &self.places[i];
            if place.group & mask == 0 {
                if let Some(marker) = self.markers[i]
                    && game.remove(pool, marker, place).is_none()
                {
                    self.pause(ctx, "Warte auf lesbare Kartendaten");
                    return;
                }
                self.markers[i] = None;
            } else if self.markers[i].is_none() {
                if spare == 0 {
                    self.pause(ctx, "Karte voll – weniger Gruppen wählen");
                    return;
                }
                if !checked_style && !game.style_ready() {
                    self.pause(ctx, "Warte auf Kartensymbole");
                    return;
                }
                checked_style = true;
                let Some(marker) = game.add(pool, place) else {
                    self.pause(ctx, "Marker konnte nicht angelegt werden");
                    return;
                };
                self.markers[i] = Some(marker);
                spare -= 1;
            }
            self.pending.pop_front();
        }
        if self.pending.is_empty() {
            self.error = None;
            self.status(ctx);
        }
    }
}

fn change(f: impl FnOnce(&mut Selection)) {
    if let Some(s) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let old = s.selection.mask();
        f(&mut s.selection);
        if s.selection.mask() != old {
            s.plan();
        }
    }
}

fn init(ctx: PluginContext) -> Result<(), String> {
    let caps: serde_json::Value = serde_json::from_str(&ctx.list_trainer_capabilities())
        .map_err(|_| "Cannot read trainer mode")?;
    if !matches!(caps["mode"].as_str(), Some("trainer" | "both")) {
        return Err("Map Blips requires the single-player trainer".into());
    }
    let folder = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("menyooStuff")));
    let places = catalog::load(folder.as_deref())?;
    let menu = ctx
        .register_submenu(TITLE, "Feste Orte auf der Karte im Story-Modus")
        .ok_or("Cannot create Map Blips submenu")?;
    for (layer, title, desc) in [
        (
            REGULAR,
            "Kartenblips anzeigen",
            "Alle regulären Orte ohne Missionsziele. Über Kategorien einzeln filterbar.",
        ),
        (
            FINDS,
            "Fundorte",
            "Sammelobjekte anzeigen, auch bereits eingesammelte. Unabhängig von Kartenblips.",
        ),
        (
            SECRETS,
            "Geheimnisse",
            "Versteckte Orte, Tresore und Weltatlas anzeigen. Enthält Spoiler.",
        ),
    ] {
        let n = places.iter().filter(|p| p.group & layer != 0).count();
        if menu.on_toggle(title, &format!("{n} Orte. {desc}"), false, move |on| {
            change(|s| s.set_layer(layer, on));
        }) == 0
        {
            return Err(format!("Cannot register {title}"));
        }
    }
    if menu.on_action(
        "Status",
        "Anzahl der Marker und gewählten Orte anzeigen.",
        move || {
            if let Some(s) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                s.status(ctx);
            }
        },
    ) == 0
    {
        return Err("Cannot register Map Blips status".into());
    }
    for (layer, label) in [
        (Layer::Regular, "Kategorien"),
        (Layer::Finds, "Fundorte filtern"),
        (Layer::Secrets, "Geheimnisse filtern"),
    ] {
        let groups = menu
            .register_child_submenu(label, "Auswahl für den jeweiligen Schalter ändern.")
            .ok_or("Cannot create category submenu")?;
        for (i, g) in GROUPS.iter().enumerate().filter(|(_, g)| g.layer == layer) {
            let bit = 1u32 << i;
            let count = places.iter().filter(|p| p.group == bit).count();
            if count == 0 {
                continue;
            }
            if groups.on_toggle(
                g.title,
                &format!("{count} Orte auf der Karte."),
                true,
                move |on| {
                    change(|s| {
                        if on {
                            s.groups |= bit;
                        } else {
                            s.groups &= !bit;
                        }
                    });
                },
            ) == 0
            {
                return Err(format!("Cannot register {}", g.title));
            }
        }
    }
    let n = places.len();
    let mut session = Session {
        places,
        markers: vec![None; n],
        selection: Selection::default(),
        pending: VecDeque::new(),
        game: None,
        error: None,
        next_check: Instant::now(),
        cursor: 0,
    };
    restore(&mut session);
    session.plan();
    *SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(session);
    ctx.log_info(&format!("{TITLE} - {n} Orte, SDK v{}", ctx.api_version()));
    Ok(())
}

fn tick(ctx: PluginContext) {
    if let Ok(mut guard) = SESSION.try_lock()
        && let Some(s) = guard.as_mut()
    {
        s.step(ctx);
    }
}

// Unload may run on the overlay thread. Pass outstanding handles to the next
// simulation tick across a hot reload instead of calling the game from there.
// The journal never contains game code or callable pointers.
#[cfg(not(windows))]
fn journal() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("menyoo-map-blips-{}.tmp", std::process::id()))
}

#[cfg(windows)]
fn journal() -> std::path::PathBuf {
    // Process IDs can be reused. Include the process creation time so another
    // session never imports an old list of handles.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessTimes(
            process: isize,
            created: *mut u64,
            exit: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
    }
    let (mut created, mut exit, mut kernel, mut user) = (0, 0, 0, 0);
    // SAFETY: pseudo-handle for this process and four writable FILETIMEs.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exit,
            &mut kernel,
            &mut user,
        );
    }
    std::env::temp_dir().join(format!(
        "menyoo-map-blips-{}-{created}.tmp",
        std::process::id()
    ))
}

fn shutdown(ctx: PluginContext) {
    let Some(s) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return;
    };
    let rows: Vec<_> = s
        .markers
        .into_iter()
        .enumerate()
        .filter_map(|(i, m)| m.map(|m| (i, m.handle, m.provider)))
        .collect();
    if !rows.is_empty()
        && let Ok(data) = serde_json::to_vec(&rows)
        && std::fs::write(journal(), data).is_err()
    {
        ctx.log_warn("Map Blips - could not save pending cleanup for hot reload");
    }
}

fn restore(s: &mut Session) {
    let path = journal();
    if path.metadata().is_ok_and(|m| m.len() <= 256 * 1024)
        && let Ok(bytes) = std::fs::read(&path)
        && let Ok(rows) = serde_json::from_slice::<Vec<(usize, u32, u64)>>(&bytes)
    {
        for (i, handle, provider) in rows {
            if let Some(slot) = s.markers.get_mut(i) {
                *slot = Some(Marker { handle, provider });
            }
        }
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extras_are_independent_and_off_by_default() {
        let mut s = Selection::default();
        assert_eq!(s.mask(), 0);
        assert_eq!(REGULAR & FINDS | REGULAR & SECRETS | FINDS & SECRETS, 0);
        assert_eq!(REGULAR | FINDS | SECRETS, ALL);
        s.set_layer(SECRETS, true);
        assert_eq!(s.mask(), SECRETS);
        s.set_layer(FINDS, true);
        s.set_layer(SECRETS, false);
        assert_eq!(s.mask(), FINDS);
        s.set_layer(REGULAR, true);
        s.groups &= !1;
        s.set_layer(FINDS, false);
        assert_eq!(s.mask(), REGULAR & !1);
    }
    #[test]
    fn changes_during_build_release_first_and_keep_existing() {
        let places = catalog::load(None).unwrap();
        let mut s = Session {
            markers: vec![None; places.len()],
            places,
            selection: Selection::default(),
            pending: VecDeque::new(),
            game: None,
            error: None,
            next_check: Instant::now(),
            cursor: 0,
        };
        s.plan();
        assert!(s.pending.is_empty());
        s.selection.set_layer(REGULAR, true);
        s.plan();
        assert_eq!(s.pending.len(), 2434);
        s.selection.set_layer(FINDS, true);
        s.plan();
        assert_eq!(s.pending.len(), 2434 + 1738);
        s.selection.set_layer(SECRETS, true);
        s.plan();
        assert_eq!(s.pending.len(), 4585);
        let last = s.places.len() - 1;
        s.markers[last] = Some(Marker {
            handle: 257,
            provider: 123,
        });
        s.markers[0] = Some(Marker {
            handle: 258,
            provider: 124,
        });
        s.selection.set_layer(SECRETS, false);
        s.selection.groups = 1;
        s.plan();
        assert_eq!(s.pending[0], last);
        assert!(!s.pending.contains(&0));
        assert_eq!(s.pending.len(), 63);
        s.selection.set_layer(ALL, false);
        s.plan();
        assert_eq!(s.pending, [0, last]);
    }
}
