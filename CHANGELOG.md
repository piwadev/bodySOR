# bodySOR Changelog

## v0.01 — 2026-12-30

### Added
- Standalone bodySOR character appearance & wardrobe ecosystem (default hotkey: F3, rebindable).
- Premium dark charcoal and crimson red interface with original bodySOR emblem, 11 main categories (Overview, Wardrobe, Clothing Store, Outfits, Body Customization, Hairstyles, Makeup, Face & Details, Accessories, Saved Characters, Settings) plus unlockable Admin & Management panel.
- Full 6,311-item GTA VI catalog across 43 categories (clothing, hairstyles, hair color, facial hair, eyebrows, makeup, nails, tattoos, piercings, grillz, accessories, outfits) derived from ACDevkit/Kerosene.
- Separate ownership vs equipping: personal Wardrobe inventory, integrated Clothing Store with bodySOR Wallet, Free Mode toggle, purchase confirmation, duplicate-purchase protection, and authoritative price validation.
- "Preview while browsing" option (persisted): hovering or scrolling items temporarily previews them on your character with 130 ms debounce; one extra click/confirm wears or buys the item; cancelling or leaving restores your worn look and previews are never saved.
- Pre-made outfits and custom saved outfits (create, rename, edit components, delete, instant apply).
- Body Customization: 36 body sliders (chest, belly, hips, legs, arms, back), height scale (100%–125%), and 6 clothes-fit sliders.
- Face & Details: 30 facial bone sliders across 6 sections (Head, Jaw & Chin, Cheeks, Eyes, Ears, Teeth & Neck), plus Tattoos, Piercings, Grillz, and Nails.
- Real-time preview camera controls: rotate, zoom, Front / Side / Back / Full-Body / Face Close-Up presets.
- Saved Characters: per-character profiles (Jason, Lucia, Custom) with full appearance snapshots and auto-apply on entering the game.
- Atomic persistent storage under %LOCALAPPDATA%\bodySOR with rolling backups, validation, safe read-only recovery on corrupt files, and automatic one-time migration of saved body shape data from viseSOR.
- Full coexistence with viseSOR: separate DLL (bodySOR.dll), mutex, overlay window class, hotkeys (F3 / Ctrl+Shift+F9), chained script-thread hook, and chained IAT input hooks.
- Standalone bodySOR-Injector.exe loader with embedded DLL, changelog viewer, and updater prepared for piwadev/bodySOR.
