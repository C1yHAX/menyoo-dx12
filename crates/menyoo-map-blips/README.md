# Map Blips für Menyoo DX12

**Experimentelles Plugin für den Story-Modus unter Windows x64** · GTA VI 1.0.2.1 · Menyoo-Trainer mit Plugin-API v5 oder v6

Map Blips legt benannte Orte als temporäre Kartenmarker an. „Gesamte Karte aufdecken“ steuert weiterhin den Kartennebel. Beide Funktionen lassen sich unabhängig schalten. Der Spielstand, Missionsfortschritt und die Menyoo-Konfiguration bleiben unverändert.

## Benutzung

1. Kopiere `menyoo_map_blips.dll` nach `menyooStuff\plugins\` neben dem verwendeten Runner. Lass die vorhandene Menyoo-DLL und die Konfiguration an ihrem Platz.
2. Starte den Story-Modus. Bei laufendem Spiel kannst du unter **Plugins → Reload Plugins** neu laden.
3. Öffne **F7 → Plugins → Map Blips**. Jeder Schalter funktioniert unabhängig. Alle drei starten ausgeschaltet.

| Schalter | Auswahl mit Standardkatalog |
|---|---|
| **Kartenblips anzeigen** | 2.434 reguläre Orte, etwa Tankstellen, Werkstätten, Geschäfte, Friseure, Freizeitangebote und Haltestellen. |
| **Fundorte** | 1.738 Sammelorte für Karten, Uhren, Dublonen, Bücher, Magazine, Flamingos, Fotos, Musik und weitere Sammlungen. Auch schon eingesammelte Objekte bleiben markiert. |
| **Geheimnisse** | 413 versteckte Orte, Tresore und Unterwasserziele. Mit den geprüften lokalen Menyoo-Katalogen kommen 123 Atlas-Orte hinzu. |

Über **Kategorien**, **Fundorte filtern** und **Geheimnisse filtern** kannst du für jede Auswahl einzelne Gruppen ausblenden. Lass das Spiel während des Aufbaus kurz weiterlaufen. **Status** zeigt die Anzahl erstellter und ausgewählter Marker an. Bei knappem Platz bleibt eine Reserve für das Spiel frei. Wähle dann weniger Kategorien.

Beim Ausschalten werden eigene Marker schrittweise entfernt. Vor **Unload All Plugins** am besten ausschalten und den Stand von 0 Markern abwarten. Falls du direkt neu lädst, wird die Bereinigung beim nächsten Spiel-Tick fortgesetzt. Ohne erneutes Laden können die Marker bis zum Spielende stehen bleiben. Zur Deinstallation genügt es, die Plugin-DLL bei beendetem Spiel zu entfernen.

## Umfang und Grenzen

- Der mitgelieferte Katalog enthält 4.585 feste Positionen aus 60 Kategorien. Der optionale lokale Weltatlas stammt aus `menyooStuff\names.json`. Das Plugin filtert nahe Duplikate. Mit 4.1.0 und 4.3.0 wurden insgesamt 4.708 Standorte eingelesen.
- Das Plugin legt keine Missionssymbole, Storykontakte oder Ziele aus aktiven Missionen an. Vorhandene Spielmarker bleiben erhalten. Es gibt keine vollständige Liste aller zur Laufzeit erzeugten Blips für jeden Spielstand.
- Ein Symbol bezeichnet einen Standort. Es gibt keine Garantie, dass der Ort bereits geöffnet, zugänglich oder freigeschaltet ist. Laufende Missionen, bewegliche Ziele und Zufallsereignisse verwaltet das Spiel. Eigene Marker können sich mit bereits entdeckten Symbolen überschneiden.
- Die Anzeige hängt von Zoom, Kartenfiltern und verfügbaren Plätzen ab. Der Zähler bestätigt angelegte Ressourcen. Die tatsächliche Darstellung muss im Spiel geprüft werden. Der reine Online-Build wird abgelehnt. Im kombinierten Build nur im Einzelspieler verwenden.
- Bei Problemen stehen Meldungen unter **Status** und in `menyooStuff\plugins.log`. „Spielversion nicht unterstützt“ bedeutet, dass die geprüften Spielroutinen abweichen. „Karte noch nicht bereit“ kann während eines Ladebildschirms erscheinen.

## Entwicklung und Tests

Aus dem Stammverzeichnis des Forks mit Rust 1.88+ für Windows x64 und Python 3 ausführen.

```powershell
cargo test --workspace
cargo clippy -p menyoo-map-blips --all-targets --no-deps -- -D warnings
cargo build --release -p menyoo-map-blips
python -B crates/menyoo-map-blips/tests/smoke.py
python -B crates/menyoo-map-blips/tests/check_symbols.py "<Spielordner>\data.rpf"
```

Der Symboltest liest die Kartentabelle der lokal installierten Version 1.0.2.1 nur zur Prüfung. Er vergleicht alle verwendeten Symbolnamen mit den 1.609 Symbol-IDs und prüft den Kartenstil gegen 1.101 Stil- und Modifikator-IDs. Viele dieser Symbole gehören zu Statusanzeigen oder Missionen und bezeichnen keine festen Orte.

Die DLL liegt in `target\release\`. Optional prüft `MENYOO_TEST_STUFF` beim Rust-Test den Weltatlas aus dem angegebenen Menyoo-Ordner. Mit `MENYOO_TEST_GAME` als Pfad zur Spiel-EXE vergleicht der Python-Test die Funktionsprüfsummen direkt mit der Datei. Dafür wird das Python-Paket `pefile` benötigt. Die EXE wird dabei nicht gestartet.

Der öffentliche Plugin-Bausatz hat keinen eigenen Aufruf für Kartenzeichen. Das Plugin nutzt daher versionsgebundene Ressourcenfunktionen des Spiels. Vor den Aufrufen prüft es acht Codeabschnitte, den Kartenmanager, die Speicherstruktur und den Kartenstil. Änderungen laufen in Gruppen von höchstens zwölf Orten pro Spiel-Tick. Vor der Freigabe müssen Generation, Positionsobjekt und Koordinaten zum eigenen Marker passen. Ein Neuladen mit aktiven Markern übergibt die ausstehende Bereinigung über eine prozessgebundene temporäre Datei unter `%TEMP%`. Der Plugin-Code schreibt weder Patches noch Spielstandsdaten.

Die Tests bilden die Host-Schnittstellen und den Lebenszyklus der Marker nach. Prüfe im Spiel zusätzlich mit einer einzelnen Gruppe, ob die Pausenkarte Symbole und Namen anzeigt. Setze einen Wegpunkt, schalte die Gruppe mehrfach um und prüfe, ob der Wegpunkt erhalten bleibt. Teste danach die gesamte Liste, einen Charakterwechsel und das Neuladen.

## Quellen

Die Ortsdaten stammen von [GTAVIMap](https://jeanropke.github.io/GTAVIMap/) und [GTA6 Runtime Hashes](https://github.com/shyncf-source/gta6-runtime-hashes). Die Symbolnamen wurden mit [SixStarMods](https://sixstarmods.com/wiki/blips/) abgeglichen. Der Abgleich erfolgte mit [OpenRage](https://github.com/openragee/openrage) und einem unabhängigen Leser der Kartentabelle. Die [Quellenliste](data/SOURCES.txt) dokumentiert die Herkunft der Daten. Der Katalog enthält keine Grafiken. Technische Referenzen sind die [Menyoo-Schnittstelle](../../docs/PLUGIN_SDK.md), [Kerosene zu Kartenmarkern](https://kerosene.gg/research/handbook/map-blips/) und [VISE zu Koordinatenmarkern](https://github.com/letilav0/VISE/blob/main/docs/re-deep/blips-and-cash-1.0.2.1.md).
