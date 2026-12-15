//! Map Blips for the single-player trainer. Menu callbacks only change the
//! requested selection. Game calls are budgeted on the host's simulation tick.
mod abi;
mod catalog;
mod game;

use catalog::{ALL, GROUPS, Layer, Place, layer_mask};
use game::{Game, Marker, View, ViewState};
use menyoo_plugin_sdk::PluginContext;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const TITLE: &str = "Map Blips";
const BATCH: usize = 12;
const NATIVE_BATCH: usize = 6;
const HINTS: u32 = 1 << 31;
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

    fn overlay_mask(&self) -> u32 {
        let optional = if self.layers & HINTS != 0 { REGULAR } else { 0 };
        (self.layers & !REGULAR | optional) & self.groups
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
    views: Vec<View>,
    native_pending: VecDeque<usize>,
    view_cursor: usize,
    next_scan: Instant,
}

impl Session {
    fn plan(&mut self) {
        let native = self.selection.mask() & REGULAR;
        self.native_pending.clear();
        // Re-evaluate the old selection with the original flags first.
        for (i, view) in self.views.iter_mut().enumerate() {
            if native & view.site.group == 0 {
                if view.touched {
                    self.native_pending.push_back(i);
                } else {
                    view.state = ViewState::Off;
                }
            }
        }
        for (i, view) in self.views.iter().enumerate() {
            if native & view.site.group != 0 {
                self.native_pending.push_back(i);
            }
        }
        let mask = self.selection.overlay_mask();
        self.pending.clear();
        // Always release unwanted markers first, including on rapid toggles.
        for remove in [true, false] {
            for (i, p) in self.places.iter().enumerate() {
                let present = self.markers[i].is_some();
                let wanted = !p.linked && mask & p.group != 0;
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
            .filter(|p| !p.linked && p.group & self.selection.overlay_mask() != 0)
            .count();
        let count = self.markers.iter().flatten().count();
        let n = |state| {
            self.views
                .iter()
                .filter(|v| v.state == state && v.site.group & self.selection.mask() != 0)
                .count()
        };
        let known = n(ViewState::Known);
        let visible = n(ViewState::Visible);
        let waiting = self.native_pending.len();
        let msg = format!(
            "{known} entdeckt, {visible} verknüpft, {waiting} offen. Hinweise {count}/{total}."
        );
        ctx.log_info(&format!(
            "Map Blips - ohne Ort/Slot {}, gesperrt {}, ohne bestätigten Blip {}",
            n(ViewState::Missing),
            n(ViewState::Blocked),
            n(ViewState::Empty)
        ));
        for view in &self.views {
            if view.site.group & self.selection.mask() != 0
                && matches!(view.site.key, 0x69fddb54 | 0x416906e5)
            {
                ctx.log_info(&format!(
                    "Map Blips - Eager Beaver {:08X} {:?}",
                    view.site.key, view.state
                ));
            }
        }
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
        let mask = self.selection.overlay_mask();
        let native = self.selection.mask() & REGULAR;
        if (self.pending.is_empty() && self.native_pending.is_empty() && mask == 0 && native == 0)
            || Instant::now() < self.next_check
        {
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
        let mut spare = pool.spare();
        let working = !self.native_pending.is_empty() || !self.pending.is_empty();
        // Free plugin-owned coordinates first, even if the native table is loading.
        for _ in 0..BATCH {
            let Some(&i) = self.pending.front() else {
                break;
            };
            let place = &self.places[i];
            if !place.linked && place.group & mask != 0 {
                break;
            }
            if let Some(marker) = self.markers[i]
                && game.remove(pool, marker, place).is_none()
            {
                self.pause(ctx, "Warte auf lesbare Kartendaten");
                return;
            }
            self.markers[i] = None;
            self.pending.pop_front();
        }
        if self
            .pending
            .front()
            .is_some_and(|&i| self.markers[i].is_some())
        {
            return;
        }
        if !self.native_pending.is_empty() {
            if !game.locations_ready() {
                self.pause(ctx, "Warte auf die Ortsdaten des Spiels");
                return;
            }
            for _ in 0..NATIVE_BATCH {
                let Some(&i) = self.native_pending.front() else {
                    break;
                };
                let view = &mut self.views[i];
                let on = view.site.group & native != 0;
                if !game.update_site(pool, view, on, &mut spare) {
                    if on && spare < 32 {
                        self.pause(ctx, "Karte voll – weniger Gruppen wählen");
                    } else {
                        // Busy evaluator. Give other places a turn on the next tick.
                        self.native_pending.rotate_left(1);
                    }
                    return;
                }
                self.native_pending.pop_front();
            }
            if !self.native_pending.is_empty() {
                return;
            }
            self.next_scan = Instant::now() + Duration::from_secs(2);
        } else if native != 0 && Instant::now() >= self.next_scan && game.locations_ready() {
            // Game state can change after a natural visit, a save load or a
            // character switch. Check a bounded slice, never retain a pointer.
            for _ in 0..NATIVE_BATCH {
                let view = &mut self.views[self.view_cursor];
                if view.site.group & native != 0 && !game.update_site(pool, view, true, &mut spare)
                {
                    break;
                }
                self.view_cursor += 1;
                if self.view_cursor == self.views.len() {
                    self.view_cursor = 0;
                    self.next_scan = Instant::now() + Duration::from_secs(3);
                    break;
                }
            }
        }
        for _ in 0..BATCH {
            let Some(&i) = self.pending.front() else {
                break;
            };
            let place = &self.places[i];
            if place.linked || place.group & mask == 0 {
                return;
            }
            if spare == 0 {
                self.pause(ctx, "Karte voll – weniger Gruppen wählen");
                return;
            }
            let Some(marker) = game.add(pool, place) else {
                self.pause(ctx, "Hinweis oder Kartenstil nicht verfügbar");
                return;
            };
            self.markers[i] = Some(marker);
            self.pending.pop_front();
            spare -= 1;
        }
        if self.pending.is_empty() && working {
            self.error = None;
            self.status(ctx);
        } else if self.pending.is_empty() && mask != 0 {
            for _ in 0..BATCH {
                let i = self.cursor;
                self.cursor = (self.cursor + 1) % self.places.len();
                if let Some(marker) = self.markers[i]
                    && game.owns(pool, marker, &self.places[i]) == Some(false)
                {
                    self.markers[i] = None;
                    if !self.places[i].linked && mask & self.places[i].group != 0 {
                        self.pending.push_back(i);
                    }
                }
            }
        }
    }
}

fn change(f: impl FnOnce(&mut Selection)) {
    if let Some(s) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let old = (s.selection.mask(), s.selection.overlay_mask());
        f(&mut s.selection);
        if (s.selection.mask(), s.selection.overlay_mask()) != old {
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
    let views: Vec<_> = catalog::sites()?.into_iter().map(View::new).collect();
    let menu = ctx
        .register_submenu(TITLE, "Feste Orte auf der Karte im Story-Modus")
        .ok_or("Cannot create Map Blips submenu")?;
    for (layer, title, desc) in [
        (
            REGULAR,
            "Kartenblips anzeigen",
            "Originalorte über die Spielkarte anzeigen. GTA VI bestimmt Symbol, Farbe und verfügbare Infokarte.",
        ),
        (
            HINTS,
            "Weitere Ortshinweise",
            "Zusätzliche Koordinaten ohne eindeutige Orts-ID. Keine Original-Infokarten. Kategorien wie bei Kartenblips.",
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
        let help = if layer == REGULAR {
            desc.to_owned()
        } else {
            let groups = if layer == HINTS { REGULAR } else { layer };
            let n = places
                .iter()
                .filter(|p| !p.linked && p.group & groups != 0)
                .count();
            format!("{n} Hinweise. {desc}")
        };
        if menu.on_toggle(title, &help, false, move |on| {
            change(|s| s.set_layer(layer, on));
        }) == 0
        {
            return Err(format!("Cannot register {title}"));
        }
    }
    if menu.on_action(
        "Status",
        "Verknüpfte Spielorte und separate Hinweise zählen. Infos zu fehlenden Orten stehen im Plugin-Log.",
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
            let count = places
                .iter()
                .filter(|p| !p.linked && p.group == bit)
                .count();
            let ids = views.iter().filter(|v| v.site.group == bit).count();
            if count + ids == 0 {
                continue;
            }
            if groups.on_toggle(
                g.title,
                &format!("{ids} Orts-IDs, {count} separate Hinweise."),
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
    let site_count = views.len();
    let mut session = Session {
        places,
        markers: vec![None; n],
        selection: Selection::default(),
        pending: VecDeque::new(),
        game: None,
        error: None,
        next_check: Instant::now(),
        cursor: 0,
        views,
        native_pending: VecDeque::new(),
        view_cursor: 0,
        next_scan: Instant::now(),
    };
    restore(&mut session);
    session.plan();
    *SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(session);
    ctx.log_info(&format!(
        "{TITLE} 0.2.0 - {site_count} Orts-IDs, SDK v{}",
        ctx.api_version()
    ));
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
    let touched: Vec<_> = s
        .views
        .iter()
        .filter(|v| v.touched)
        .map(|v| v.site.key)
        .collect();
    if (!rows.is_empty() || !touched.is_empty())
        && let Ok(data) = serde_json::to_vec(&(rows, touched))
        && std::fs::write(journal(), data).is_err()
    {
        ctx.log_warn("Map Blips - could not save pending cleanup for hot reload");
    }
}

fn restore(s: &mut Session) {
    let path = journal();
    if path.metadata().is_ok_and(|m| m.len() <= 256 * 1024)
        && let Ok(bytes) = std::fs::read(&path)
    {
        type Rows = Vec<(usize, u32, u64)>;
        let Ok((rows, touched)) = serde_json::from_slice::<(Rows, Vec<u32>)>(&bytes)
            .or_else(|_| serde_json::from_slice::<Rows>(&bytes).map(|rows| (rows, Vec::new())))
        else {
            return;
        };
        for key in touched {
            if let Ok(i) = s.views.binary_search_by_key(&key, |v| v.site.key) {
                s.views[i].touched = true;
            }
        }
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
        assert_eq!(s.overlay_mask(), 0);
        s.set_layer(HINTS, true);
        s.set_layer(REGULAR, false);
        assert_eq!(s.mask(), 0);
        assert_eq!(s.overlay_mask(), REGULAR & !1);
    }
    #[test]
    fn changes_during_build_release_first_and_keep_existing() {
        let places = catalog::load(None).unwrap();
        let views = catalog::sites()
            .unwrap()
            .into_iter()
            .map(View::new)
            .collect();
        let mut s = Session {
            markers: vec![None; places.len()],
            places,
            selection: Selection::default(),
            pending: VecDeque::new(),
            game: None,
            error: None,
            next_check: Instant::now(),
            cursor: 0,
            views,
            native_pending: VecDeque::new(),
            view_cursor: 0,
            next_scan: Instant::now(),
        };
        s.plan();
        assert!(s.pending.is_empty());
        s.selection.set_layer(REGULAR, true);
        s.plan();
        assert_eq!(s.native_pending.len(), s.views.len());
        assert!(s.pending.is_empty());
        s.views[0].touched = true;
        s.selection.set_layer(FINDS | SECRETS | HINTS, true);
        s.plan();
        assert_eq!(s.pending.len(), 4585 - 1670);
        assert!(s.pending.iter().all(|i| !s.places[*i].linked));
        let last = s.places.len() - 1;
        s.markers[last] = Some(Marker {
            handle: 257,
            provider: 123,
        });
        s.selection.set_layer(SECRETS | REGULAR, false);
        s.plan();
        assert_eq!(s.pending[0], last);
        assert_eq!(s.native_pending, [0]);
        s.selection.set_layer(ALL | HINTS, false);
        s.plan();
        assert_eq!(s.pending, [last]);
    }
}
