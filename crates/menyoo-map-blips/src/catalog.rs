use serde_json::Value;
use std::ffi::CString;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Regular,
    Finds,
    Secrets,
}
use Layer::*;

pub struct Group {
    pub title: &'static str,
    pub categories: &'static [&'static str],
    pub layer: Layer,
}

macro_rules! group {
    ($layer:ident, $title:literal, $($cat:literal),+) => {
        Group { title: $title, layer:$layer, categories: &[$($cat),+] }
    };
}

pub const GROUPS: &[Group] = &[
    group!(Regular, "Tankstellen & Waschanlagen", "fuel", "car_washes"),
    group!(
        Regular,
        "Werkstätten & Garagen",
        "workshops",
        "garages",
        "paint",
        "rentals",
        "impounds"
    ),
    group!(
        Regular,
        "Kleidung, Friseure & Tattoos",
        "clothing",
        "barbers",
        "tattoos"
    ),
    group!(
        Regular,
        "Läden & Kioske",
        "groceries",
        "liquor",
        "electronics",
        "jewelry",
        "pawn"
    ),
    group!(
        Regular,
        "Waffenläden & Schießstände",
        "gun_stores",
        "ranges"
    ),
    group!(Regular, "Banken & Kredite", "banks", "loans"),
    group!(
        Regular,
        "Clubs & Schnellrestaurants",
        "clubs",
        "fast_food",
        "drive_thru"
    ),
    group!(
        Regular,
        "Sport, Angeln & Freizeit",
        "gyms",
        "golf",
        "fishing",
        "pool"
    ),
    group!(Regular, "Züge & Fähren", "rail", "ferries"),
    group!(
        Regular,
        "Rennen, Drohnen & BASE-Jumps",
        "races",
        "drones",
        "base_jumps"
    ),
    group!(
        Regular,
        "Öffentliche Gebäude & Wohnungen",
        "public_services",
        "housing"
    ),
    group!(Regular, "Bars & Cafés", "bars", "cafes"),
    group!(Regular, "Straßenverkauf", "street_food"),
    group!(Regular, "Ladesäulen", "chargers"),
    group!(Regular, "Geldautomaten", "atms", "towable_atms"),
    group!(Regular, "Bushaltestellen", "bus_stops"),
    group!(Regular, "Basketball & Spielhallen", "basketball", "arcades"),
    group!(
        Regular,
        "Stunts & Flugmanöver",
        "stunt_jumps",
        "knife_flights",
        "bridges"
    ),
    group!(Regular, "Bandenverstecke", "gangs"),
    group!(Finds, "Sammelkarten", "cards"),
    group!(Finds, "Uhren & Dublonen", "watches", "doubloons"),
    group!(Finds, "Bücher & Zeitschriften", "books", "magazines"),
    group!(Finds, "Flamingos", "flamingos"),
    group!(
        Finds,
        "Fotos, Street-Art & Musik",
        "photos",
        "street_art",
        "playlists"
    ),
    group!(Finds, "Meteoriten", "meteorites"),
    group!(Finds, "Scoop-Behälter", "scoop"),
    group!(Secrets, "Unterwasserorte", "underwater"),
    group!(Secrets, "Versteckte Tresore", "safes"),
    group!(Secrets, "Easter Eggs", "easter_eggs"),
    group!(Secrets, "Menyoo-Weltatlas", "atlas"),
];

pub const ALL: u32 = (1 << GROUPS.len()) - 1;

pub const fn layer_mask(layer: Layer) -> u32 {
    let mut mask = 0;
    let mut index = 0;
    while index < GROUPS.len() {
        if GROUPS[index].layer as u8 == layer as u8 {
            mask |= 1 << index;
        }
        index += 1;
    }
    mask
}

pub struct Place {
    pub group: u32,
    pub name: CString,
    pub xyz: [f32; 3],
    pub sprite: u32,
}

pub fn joaat(text: &str) -> u32 {
    let mut h = 0u32;
    for b in text.bytes() {
        h = h.wrapping_add(b.to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

impl Place {
    fn new(category: &str, name: &str, xyz: [f32; 3], sprite: &str) -> Option<Self> {
        let index = GROUPS
            .iter()
            .position(|g| g.categories.contains(&category))?;
        if name.trim().is_empty()
            || name.len() > 128
            || name.chars().any(char::is_control)
            || name.contains('~')
            || !sprite.starts_with("blip_")
            || sprite.starts_with("blip_mission_")
            || !xyz.iter().all(|v| v.is_finite() && v.abs() < 20_000.0)
            || xyz[2].abs() > 2000.0
            || (xyz[0] == 0.0 && xyz[1] == 0.0)
        {
            return None;
        }
        Some(Self {
            group: 1 << index,
            name: CString::new(name).ok()?,
            xyz,
            sprite: joaat(sprite),
        })
    }

    fn from_row(line: &str) -> Option<Self> {
        let [cat, name, x, y, z, sprite]: [&str; 6] =
            line.split('\t').collect::<Vec<_>>().try_into().ok()?;
        Self::new(
            cat,
            name,
            [x.parse().ok()?, y.parse().ok()?, z.parse().ok()?],
            sprite,
        )
    }

    // The local atlas is optional. Do not copy or ship the user's names.json.
    fn atlas(entry: &Value) -> Option<Self> {
        let name = entry.get("name")?.as_str()?;
        let icon = match entry.get("category")?.as_str()? {
            "Airports & Aviation" => "blip_plane",
            "Customs & Mod Shops" => "blip_store_mod_vehicle",
            "Gun Stores & Ranges" => "blip_store_gun",
            "Gyms & Fitness" => "blip_activity_gym",
            "Islands & Yachts" => "blip_boat",
            "Military & Law Enforcement" if name.contains("Police") => {
                "blip_location_police_station"
            }
            "Landmarks & Secrets" if name.contains("Hospital") || name.contains("Medical") => {
                "blip_marker_heart"
            }
            "Nightlife & Strip Clubs" => "blip_location_nightclub",
            "Safehouses & Motels" if name.contains("Hotel") || name.contains("Motel") => {
                "blip_location_hotel"
            }
            "Safehouses & Motels" => "blip_house",
            "Scenic Views & Rooftops" => "blip_vantage_point",
            "Vehicle Fences & Chop Shops" => "blip_garage",
            "Landmarks & Secrets" => "blip_ambient_landmark",
            "Military & Law Enforcement" => "blip_marker_star",
            _ => return None,
        };
        let coord = |key: &str| entry.get(key)?.as_f64().map(|n| n as f32);
        Self::new("atlas", name, [coord("x")?, coord("y")?, coord("z")?], icon)
    }
}

pub fn load(folder: Option<&Path>) -> Result<Vec<Place>, String> {
    let mut places: Vec<_> = include_str!("../data/locations.tsv")
        .lines()
        .enumerate()
        .map(|(i, line)| {
            Place::from_row(line).ok_or_else(|| format!("Invalid location at line {}", i + 1))
        })
        .collect::<Result<_, _>>()?;
    let atlas = folder
        .map(|p| p.join("names.json"))
        .filter(|f| f.metadata().is_ok_and(|m| m.len() <= 16 * 1024 * 1024))
        .and_then(|f| std::fs::read(f).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    if let Some(rows) = atlas.as_ref().and_then(|a| a["locations"].as_array()) {
        for p in rows.iter().take(1024).filter_map(Place::atlas) {
            // Menyoo often places teleport points at the door of a listed store.
            if !places.iter().any(|q| {
                let distance = (q.xyz[0] - p.xyz[0]).hypot(q.xyz[1] - p.xyz[1]);
                distance < 1.0 || (p.sprite == q.sprite && distance < 25.0)
            }) {
                places.push(p);
            }
        }
    }
    // With limited free slots prefer common amenities over dense optional groups.
    places.sort_by_key(|p| p.group);
    Ok(places)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_unique_catalog() {
        let places = load(None).unwrap();
        assert_eq!(places.len(), 4585);
        let mut xy = std::collections::HashSet::new();
        for p in &places {
            assert!(xy.insert((p.xyz[0].to_bits(), p.xyz[1].to_bits())));
        }
        let mut keys = std::collections::HashSet::new();
        for group in GROUPS {
            for cat in group.categories {
                assert!(keys.insert(cat));
                if *cat != "atlas" {
                    assert!(
                        include_str!("../data/locations.tsv").lines().any(|s| s
                            .split_once('\t')
                            .unwrap()
                            .0
                            == *cat)
                    );
                }
            }
        }
        assert_eq!(keys.len(), 61);
        assert_eq!(joaat("BLIP_STYLE_STORE"), 0xff09764c);
        assert_eq!(joaat("blip_style_objective"), 0x1857a152);
    }

    #[test]
    fn local_atlas_if_requested() {
        let Some(dir) = std::env::var_os("MENYOO_TEST_STUFF") else {
            return;
        };
        let places = load(Some(Path::new(&dir))).unwrap();
        let atlas = 1 << (GROUPS.len() - 1);
        let count = places.iter().filter(|p| p.group == atlas).count();
        assert!(count > 0);
        println!("Atlas adds {count} places for a total of {}", places.len());
    }

    #[test]
    fn reject_invalid_locations() {
        for line in [
            "bars\tA\t0\t0\t0\tblip_a",
            "bars\tA\t1\tNaN\t3\tblip_a",
            "bars\t~bad~\t1\t2\t3\tblip_a",
            "bad\tA\t1\t2\t3\tblip_a",
            "bars\tA\t1\t2\t3\tblip_mission_randy",
            "bars\tbroken",
        ] {
            assert!(Place::from_row(line).is_none());
        }
        let atlas =
            serde_json::json!({"category":"Safehouses & Motels","name":"Motel","x":1,"y":2,"z":3});
        assert_eq!(
            Place::atlas(&atlas).unwrap().sprite,
            joaat("blip_location_hotel")
        );
    }
}
