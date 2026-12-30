bodySOR v0.01 — Standalone Clothing, Wardrobe & Character Customization System
=============================================================================

Quick Start
-----------
1. Run bodySOR-Injector.exe and install bodySOR.dll into your vodka-continued.exe mods folder.
2. Launch GTA VI (1.0.2.1).
3. Press F3 in-game to open or close bodySOR (rebindable in Settings).
4. Press Ctrl+Shift+F9 to write a debug report to %LOCALAPPDATA%\bodySOR\debug_report.txt.

Coexistence with viseSOR
------------------------
bodySOR runs alongside viseSOR v0.08+ without conflict:
- viseSOR uses F4 (menu) and Ctrl+Shift+F10 (debug report).
- bodySOR uses F3 (menu) and Ctrl+Shift+F9 (debug report).
- Both mods chain script-thread and input hooks safely in either load order.
- Existing body shape data from viseSOR is automatically imported on first launch.

Data & Backups
--------------
All profiles, owned wardrobe items, outfits, wallet balance, and settings are
saved atomically under %LOCALAPPDATA%\bodySOR\ with rolling .bak1/.bak2/.bak3 backups.
