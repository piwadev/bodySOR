# bodySOR Changelog

## v0.01
- Initial standalone release of **bodySOR** for GTA VI (1.0.2.1).
- Built on viseSOR's proven runtime (game image discovery, native invoker, chained script-thread hook, layered overlay, full input blocking).
- **Clothing, Hair & Accessories Wardrobe**: 6,312 catalog items across 43 categories plus 8 pre-made outfits and unlimited custom outfits, using real MetaPed streaming, `BuildItemKey`, `WEAR_NATIVE`, `TAKE_OFF_NATIVE`, `RemoveMetaPedItem`, and `ReleaseMetaPedAsset` asset cleanup on the script thread.
- **Preview while browsing**: toggleable (persisted), debounced live preview on hover/navigation; requires a second click/confirm to wear or buy, restores the previous worn look on cancel/close without leaking streamed assets, and never charges or commits if applying fails in-game.
- **Body Shape (36 controls)**: all 36 proven GTA VI body-shaping controls across 6 groups (Upper Body, Torso, Arms, Lower Body, Proportions, Build) with automatic Jason/Lucia detection and non-destructive migration of existing viseSOR body slider settings.
- **Scripted Preview Camera**: Front, Side, Back, Full Body, and Face Close-Up presets plus yaw rotation and zoom using GTA VI `CAM::*` natives, cleanly restored on close.
- **Economy & Profiles**: Wallet / Free Mode toggle, duplicate-purchase protection, per-character profiles, saved character looks, atomic TOML persistence with rolling backups, and Admin unlock.
- **Input & UI**: Dark charcoal & crimson red studio panel with antialiased proportional fonts; full mouse (hover, click, wheel, slider drag), keyboard (navigation, live search/name typing, hotkey rebinding; default `F3`), and controller (XInput/GameInput) input, gated to game focus and blocking game input while open.
- **Coexistence with viseSOR v0.08+**: unique DLL (`bodySOR.dll`), mutex (`Local\bodySOR-running-{pid}`), overlay class (`bodySOROverlay`), data folder (`%LOCALAPPDATA%\bodySOR`), hotkeys (`F3` / `Ctrl+Shift+F9`), serialized `PLAYER_PED_ID` hook chaining (`Local\SOR-scriptthread-hook-{pid}`), and safe IAT slot chaining in either load order.
- **Standalone Win32 Loader & Auto-Updater**: `bodySOR-Injector.exe` with embedded `bodySOR.dll`, process picker, mods-folder install, log viewer, and WinHTTP GitHub Releases auto-updater (`piwadev/bodySOR`).
