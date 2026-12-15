# Map Blips 0.2.0 für Menyoo DX12

Experimentelles Plugin für **GTA VI 1.0.2.1 im Story-Modus**, Windows x64, Menyoo-Trainer mit Plugin-API v5 oder v6.

## Karte mit den Originalorten

1. Beende das Spiel. Kopiere die DLL nach `menyooStuff\plugins\menyoo_map_blips.dll` im aktiven Runner-Ordner. Verwende nur eine Version des Plugins.
2. Öffne im Story-Modus **F7 → Plugins → Map Blips** und aktiviere **Kartenblips anzeigen**. Alle Schalter starten ausgeschaltet.
3. Lass das Spiel einige Sekunden unpausiert weiterlaufen. Prüfe **Status**, öffne die Karte und fokussiere ein Geschäft. Für die reine Spielansicht lass die drei zusätzlichen Schalter aus.

Die Spielkarte übernimmt Standort, Symbol, Farben, Filter, Beschriftung und die Infokarte, soweit das Spiel sie für den Ort anbietet. Die Funktion „Gesamte Karte aufdecken“ bleibt unabhängig und regelt den Kartennebel. Das Plugin ruft keine dauerhafte Freischaltung auf. Bereits entdeckte, gesperrte und ausgeblendete Orte bleiben unter der Kontrolle des Spiels.

| Schalter | Funktion |
|---|---|
| **Kartenblips anzeigen** | Prüft 1.746 Orts-IDs gegen das Ortsverzeichnis der laufenden Spielwelt. Die Auswahl unter **Kategorien** begrenzt die Gruppen. |
| **Weitere Ortshinweise** | 764 zusätzliche Koordinaten ohne zugeordnete Orts-ID, zum Beispiel Haltestellen und Spielautomaten. Verwendet dieselben Kategorien. |
| **Fundorte** | 1.738 zusätzliche Sammelorte. Auch bereits eingesammelte Objekte bleiben sichtbar. |
| **Geheimnisse** | 413 versteckte Orte und bis zu 123 weitere Orte aus den geprüften lokalen Menyoo-Weltatlanten. Enthält Spoiler. |

Die drei Zusatzebenen sind unabhängig schaltbare, benannte Koordinaten. Für solche Hinweise gibt es keine garantierte Spiel-Infokarte. Sie können mit vorhandenen Markern überlappen. Ihre Darstellung nutzt Stile aus den Spieldaten. Bei Symbolen ohne eigenen Stil wählt das Plugin einen passenden Gruppenstil. **Fundorte filtern** und **Geheimnisse filtern** schränken die Sammlungen ein.

## Was „Status“ zählt

- **Entdeckt** zählt bereits bekannte Orte der Auswahl. Das Spiel entscheidet selbst, ob diese sichtbar sind.
- **Verknüpft** zählt zusätzlich eingeblendete Orte mit einer geprüften Rückverknüpfung vom Blip zur Orts-ID und zum selben Karteneintrag. Der Wert gibt keine Auskunft über geöffnete Infokarten.
- **Offen** zählt die ausstehenden Kartenaktualisierungen. **Hinweise** zeigt angelegte und ausgewählte zusätzliche Marker an.
- `menyooStuff\plugins.log` nennt außerdem fehlende Ortseinträge, gesperrte Orte und Einträge ohne bestätigten Blip. „Eager Beaver Express“ und die benachbarte Tankstelle sind dort mit den Schlüsseln `69FDDB54` und `416906E5` getrennt aufgeführt.

Wenn der Platz knapp wird, schalte zuerst die Zusatzebenen aus. Für eigene Spielmarker und Wegpunkte bleibt eine Reserve frei. Zoom, Kartenfilter, Fortschritt, Uhrzeit und die geladene Spielwelt können die Anzeige begrenzen. Bewegliche Ziele, Missionsziele und Zufallsereignisse fügt das Plugin nicht hinzu. Der Katalog ist keine vollständige Aufzählung aller im Spiel möglichen Zustände.

## Ausschalten und Kompatibilität

Beim Ausschalten wertet das Spiel die betroffenen Orte erneut mit ihrem tatsächlichen Zustand aus. Natürlich entdeckte Orte bleiben erhalten. Nur die zusätzlichen Koordinaten werden über eigene Marker-Handles entfernt. Vor dem Entladen die Ebenen ausschalten und abwarten, bis **Offen** und die Anzahl angelegter Hinweise bei null stehen. Bei einem direkten Neuladen übernimmt der nächste Spiel-Tick die ausstehende Bereinigung. Zur Deinstallation die Plugin-DLL bei beendetem Spiel entfernen.

Der reine Online-Build wird abgelehnt. Im kombinierten Build nur im Story-Modus verwenden. Bei abweichendem Spielcode stoppt das Plugin. Es verwendet interne, versionsabhängige Spielroutinen. Bei Problemen das Plugin deaktivieren und den letzten Eintrag in `plugins.log` prüfen.

## Technische Details und Prüfungen

Der öffentliche [Menyoo-Bausatz](../../docs/PLUGIN_SDK.md) bietet keinen direkten Zugriff auf die Ortskarten. Das Plugin prüft 22 Codeabschnitte des Spiels und die laufenden Datenstrukturen. Es verarbeitet bis zu sechs Orte pro Spiel-Tick. Unter der Sperre der Kartenverwaltung setzt es das Entdeckungsbit im Arbeitsspeicher für die Dauer einer einzelnen Kartenberechnung und nimmt es danach sofort zurück. Der reguläre Entdeckungsablauf mit Fortschrittsmeldungen wird nicht aufgerufen. Das Plugin bearbeitet weder Spielstände auf der Festplatte noch ausführbaren Spielcode. Die Anzeige im laufenden Spiel und mögliche Nebenwirkungen auf anderen Threads bleiben separat zu prüfen.

Aus dem Stammverzeichnis des Forks mit Rust 1.88+ für Windows x64 und Python 3 ausführen. Für den optionalen EXE-Abgleich wird `pefile` benötigt.

```powershell
$game = 'E:\Games\Rockstar Games\GTAVI'
$env:MENYOO_TEST_STUFF = "$env:LOCALAPPDATA\larp\menyooStuff"
$env:MENYOO_TEST_GAME = "$game\game_scarlett_master.exe"
cargo test --workspace
cargo clippy -p menyoo-map-blips --all-targets --no-deps -- -D warnings
cargo build --release -p menyoo-map-blips
python -B crates/menyoo-map-blips/tests/smoke.py
python -B crates/menyoo-map-blips/tests/check_symbols.py "$game\data.rpf"
python -B crates/menyoo-map-blips/tests/check_cards.py "$game\data.rpf"
python -B crates/menyoo-map-blips/tests/check_regions.py "$game\levels.rpf"
```

Der lokale Abgleich der beiden untersuchten Regionstabellen findet 1.029 eindeutige Entdeckungs-IDs. 717 weitere Kandidaten stammen aus Katalogen, Kartenpunkten und Namen. In den deutschen und englischen Sprachdaten ergeben 1.146 Schlüssel direkte Namenstreffer und 820 davon einen passenden Beschreibungsschlüssel. Manche Orte verwenden andere Schlüssel oder dynamische Inhalte. Der Test prüft vorhandene Texte und die Trennung von Minimarkt und Tankstelle. Er prüft keine dynamischen Angaben zu Beutewert oder Sicherheit.

Für den Sichttest einen bereits besuchten und einen unbekannten Minimarkt vergleichen. Achte beim Fokussieren auf Farbe, Titel, Beschreibung, Besonderheiten, Sicherheitsstufe und Beutewert. Prüfe zusätzlich Kartenfilter, einen gesetzten Wegpunkt, Ausschalten, erneutes Einschalten und den natürlichen Besuch eines eingeblendeten Ortes. Die automatisierten Tests simulieren den Host und den Lebenszyklus der Karteneinträge.

## Quellen

Die [Quellenliste](data/SOURCES.txt) dokumentiert Daten und Zuordnungen. Grundlage sind die lokal installierten Spieldateien, [GTAVIMap](https://jeanropke.github.io/GTAVIMap/), [GTA6 Runtime Hashes](https://github.com/shyncf-source/gta6-runtime-hashes), [LeonidaPedia](https://leonidapedia.wiki/downloads/), [OpenRage](https://github.com/openragee/openrage), [Kerosene](https://kerosene.gg/research/handbook/map-blips/) und [VISE](https://github.com/letilav0/VISE). Es werden keine Spielgrafiken oder Sprachpakete mitgeliefert.
