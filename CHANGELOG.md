# bodySOR Changelog

## v0.13 - 2026-12-31

### Fixed
- Fixed the mouse feeling slow and delayed in the bodySOR menu. The pointer is now moved before the menu is redrawn, so it follows the mouse without waiting for the redraw.
- The menu no longer waits for the game's script thread when it reads game state or sends clothing and slider changes, so moving the mouse stays responsive while the game is busy.
- Clicks now register on the first press, even a quick click that starts and ends between two menu updates.
- Fixed the menu freezing and F3 no longer closing it. The menu window now handles its system messages every update, item photo captures run in the background, and F3 is checked before anything else and remembered even if it is tapped quickly.
- F3 now closes the menu even when the game window is not in front.

## v0.12 - 2026-12-31

### Fixed
- Fixed clothing wearing, buying, and previewing failing on every item with "Game rejected item". The asset-resident check was reading all 64 bits of the return register instead of the low byte, so items were never streamed in before equipping.
- Matched the game's clothing loader by holding a stream reference right before equipping, retrying brief busy frames, and logging exact failure details in the debug report.
- Fixed the inventory readiness check in the wallet module to read the low byte of the return register.
- Improved saving and restoring outfits, owned items, body sliders, and stats across game restarts, with an automatic retry if the character is still loading in.
- Made the menu noticeably smoother at 2560x1440 by cropping the overlay window upload to the studio panel instead of redrawing and uploading the full screen every time.

### Added
- Added a Stats section under Body with live sliders for the real stats GTA VI 1.0.2.1 exposes: Strength, Cardio / Stamina, Focus, Max Health, Max Stamina, Muscle Rank, and Weight Rank. Stats not exposed by this game build (Driving, Flying, Shooting, Stealth, Lung Capacity) are clearly marked as unsupported.
- Connected store purchases to your real in-game pocket cash (shown live in the header and deducted on purchase, with the in-game HUD updated). Free mode remains available as an option.
- Added frame-paint timing (average and max ms) and a per-feature live self-test summary to the debug report.

## v0.11 - 2026-12-31

### Fixed
- Fixed the v0.10 bug where bodySOR would not open in-game (F3 did nothing) because the DLL entry point was accidentally stripped during compilation, leaving a tiny 185 KB file instead of the full trainer.
- Stopped placing bodySOR files inside the user's mods\ folder (which belongs to VISE/ViceHook). bodySOR now stores its own DLL in bodySOR\bodySOR.dll and automatically removes any old bodySOR copy left in mods\.
- When an existing ASI/VISE loader (xinput1_4.dll, ViceHook.dll, vise_core.dll, or dinput8.dll with plugins\) is detected, bodySOR now installs directly as plugins\bodySOR.asi and cleans up old bodySOR winmm.dll/version.dll proxies instead of using proxy DLLs.
- When no ASI loader is present, the proxy fallback loads both bodySOR and viseSOR together and guards against recursing into backup proxy files.
- Added size and hash verification on every installed DLL/ASI and an always-on early startup log at %LOCALAPPDATA%\bodySOR\runtime.log.

## v0.10 - 2026-12-31

### Fixed
- Fixed the bodySOR loader opening as a blank or invisible window on Windows. The loader now writes a startup log to %LOCALAPPDATA%\bodySOR\loader.log, falls back to a standard window if rounded corners or custom fonts fail, and shows an error dialog instead of closing silently.
- Separated bodySOR completely from viseSOR so both mods install, update, uninstall, and run side by side without overwriting or interfering with each other.
- bodySOR now uses its own dedicated version.dll proxy (leaving winmm.dll for viseSOR) and chain-loads any existing mod's version.dll via version.orig.dll instead of replacing it.
- Stopped disabling plugins/vise-menu.asi on install and automatically restores it if an older version moved it aside.
- Input blocking now only applies while the bodySOR menu is open and the game window is in the foreground, and leaves other mods' function-key hotkeys (such as F8 for viseSOR) untouched.
- Added a list of detected other mods and loaders to the loader debug report.

## v0.09 - 2026-12-31

### Changed
- The loader window has a new look in the same style as the bodySOR menu: matte black, a red glowing edge, the red b logo, and red buttons.
- The loader is now a compact window with its own title bar. You can drag it by the title bar, and minimize or close it from the top right.
- The left side shows the logo, the version, and a status line with a coloured dot: waiting, ready, game found, loaded in game, update available, downloading, or an error.
- The main action is one large red button: Install, Reinstall, or Update Trainer. Change folder and Uninstall sit just below it.
- Small cards show the game status, the bodySOR version, the menu key (F3), and that bodySOR works alongside viseSOR.
- Updates have their own section with a progress bar and an Update now button.
- The changelog is on the right and scrolls smoothly. Quick links open the reports folder and the data folder, and the language, update check, zip install and debug report stay available.

### Fixed
- The loader now shows the bodySOR name and the current version, instead of the old viseSOR name and v0.01.
- The loader follows the Windows display scaling from 100% to 200%.
- The loader uses the keyboard (Tab, Enter, arrows) and a controller, and it redraws only when something changes, so it stays quiet while idle.
- The loader now shows the game folder below the status, with clear space above the main button. The progress bar only appears while an update is downloading.

## v0.08 - 2026-12-31

### Changed
- New sidebar: a separate panel with a glowing red edge, the bodySOR logo at the top, larger filled icons and bigger text. Hairstyles now has a scissors icon.
- The active page is shown as a red highlight that slides smoothly between pages. Keyboard and controller focus has its own clear outline.
- On small screens, the sidebar shrinks to icons only and shows a page name when you hover over or focus an icon.
- The controller hints and notifications now stay in the main area, to the right of the sidebar.

### Fixed
- Cleaned up spacing, text alignment, button styles and capitalization across all pages and dialogs.
- Management, Saved Looks and Body presets no longer show text too close to the top of their cards or rows.
- Prices and your balance now use thousands separators, and all clothing bag actions remain available while previewing an outfit.
- Mouse and wheel input now use the actual width of the menu at 1440p and 4K.

## v0.07 - 2026-12-31

### Added
- Real item photos: when a piece is shown on your character (while browsing, on hover preview, when trying it on, or when wearing it), bodySOR saves a photo of it and uses that photo in the lists instead of the simple picture. Pieces without a photo keep the simple picture.
- The photo is cropped to the part of the character where the piece is, such as the head for hats, the upper body for tops, or the feet for shoes, once the camera has settled and the piece has finished loading.
- Settings has a "Save item photos while browsing" switch, which is on by default, and a "Clear item photos" button.
- Right-click a piece and choose "Retake photo", or press the left stick on a controller, to take a new photo of that piece. The controller hints show "Retake photo" on item pages.

### Changed
- Item photos are saved quietly in the background: only after a piece has been shown for about half a second, at most one photo per second, and never while you are scrolling. The menu does not hide while a photo is taken, so there is no blink.
- Photos are skipped in a vehicle, in a cutscene, while clothing is still loading, while the camera is moving, and while a dialog covers the view.
- Saved item photos are limited to 2,000 files, and the oldest are removed first. Photos load in the background.
- List pictures are a little smaller, about the size in the design mockup, and the red glow around the menu panel is a little stronger.

### Fixed
- Lists now really scroll smoothly by pixels, including the catalog, wardrobe, outfits, saved looks, settings, management and the category menu. Partial rows are clipped at the edges, keyboard and controller focus scroll the selected row into view, and clicks select the row under the cursor.

## v0.06 - 2026-12-31

### Changed
- New look for the menu: a dark panel with a red glowing border, a red logo, icons in the sidebar, a red outline on the active page and the selected item, and a Buy button with a cart icon. The game view next to the menu stays completely clear.
- The search, Show and Sort controls, the category picker, the buy options, the controller hints and the camera bar all use the same new style.
- Lists scroll smoothly instead of jumping row by row, and every button reacts the moment you hover or press it.
- The menu scales cleanly at 1080p, 1440p, 4K and on ultrawide screens.

### Added
- Every clothing item and accessory shows a small picture of its type (t-shirt, tank, hoodie, pants, shoes, hat, glasses and more) in its own colour, so you can see right away what it is.
- The import screen for shared outfits shows small pictures of the pieces.

## v0.05

### Added
- Online 12-character outfit share codes: sharing an outfit from your clothing bag now creates a short 12-character code (like KY9F-W2H7-EE58) and copies it straight to your clipboard. Codes stay active for 180 days and work between different players.
- Automatic offline fallback: if you are offline or the share service is busy, bodySOR automatically falls back to a self-contained offline code that you can copy and paste anywhere. The Import screen accepts both 12-character codes and offline codes, with a live preview of owned and missing pieces before saving.
- Instant controller mode: pressing any button or moving either stick immediately switches the studio into controller mode with a clear focus highlight and button hints along the bottom of the panel (A to select, B to go back, LB and RB for categories or tabs, left stick or D-pad to move, right stick for camera look, and triggers to zoom). Moving the mouse or pressing a key switches right back.
- Full controller support across every page, slider, and dialog, including Xbox and PlayStation DualSense controllers with hot-plug support, clipboard paste (X) and live outfit preview (Y) inside the Import dialog.

### Changed
- Share code uploads and lookups run in the background with short timeouts so the menu stays smooth and never freezes.
- While the studio is open, controller sticks, triggers, and buttons are kept from moving or acting in the game so navigating the menu never moves your character.
## v0.04

### Added
- In-game wardrobe sync: clothing bought through bodySOR is committed into GTA VI's own in-game wardrobe via the verified 1.0.2.1 transaction route (quiet reason to avoid HUD spam), paced at >= 650 ms between commits and respecting the ~5,700 shared slot pool with a 32-slot safety margin. Unsynced items resume automatically after restart while bodySOR's wardrobe remains the source of truth.
- In-game wardrobe sync status and Retry failed / Sync now control in Settings, plus full sync breakdown (supported, synced, pending, skipped/no-slot items, pool occupancy) in the troubleshooting debug report.
- Toggleable outfit change animation (Settings -> Outfit change animation): runs a staged take-off, midpoint outfit swap, and put-on sequence using verified GTA VI 1.0.2.1 task/clothing natives, and automatically skips or aborts cleanly whenever unsafe (vehicle, swimming, combat, cutscene, or ragdoll).
- Outfit share codes with pluggable 12-character online lookup backend interface (`ShareBackend`) and immediate offline fallback (`BSOR1-...` self-contained codes, ~64 chars for a 5-piece outfit / ~88 chars for a 10-piece outfit).
- Share button on each clothing bag outfit (copies code to the Windows clipboard) and Import modal in Outfits with Paste button / Ctrl+V support, live decoded preview of outfit name, character, and owned vs. missing pieces, plus live character Preview before importing.

### Changed
- Added `IS_PED_RAGDOLL` to unsafe-moment detection alongside vehicle, swimming, combat, and cutscene checks.
- Tightened Outfits header buttons (`Import`, `Take outfit off`, `Save look`) so there is clear breathing room beside the Clothing bag tab.

### Fixed
- Items that have no in-game wardrobe slot (such as grooming/hair slots or unsupported builds) are marked plainly as skipped instead of being faked or retried indefinitely.
## v0.03

### Added
- Category camera focus points: picking a category smoothly frames that part of your character (headgear to head, glasses and masks to face, tops and jackets to torso, gloves and watches to hands, pants to legs, shoes to feet). You can still zoom in and out from any focus point.
- Free camera look while the studio is open: hold right mouse and drag, or move the right stick on a controller, to orbit around your character without clashing with menu clicks. Scrolling over the character area zooms the camera.
- Combat and weapon actions (punching, shooting, aiming, drawing or switching weapons, weapon wheel, phone, map, emote wheel) are blocked while the studio is open so menu clicks never trigger gameplay actions.
- Outfit thumbnails in the clothing bag: saving or updating an outfit captures your character without the menu, saves a cropped thumbnail locally, and caches it in memory so browsing stays fast.
- Refresh button on each clothing bag outfit retakes its thumbnail, and Preview lets you try an outfit on your character before wearing it.

### Changed
- Redesigned clothing bag rows with rounded thumbnails, proper top padding below the tab row, taller rows, hairline dividers, and a clean action bar.
- Keyboard and controller focus outlines now appear only when navigating with keys or a controller, keeping the interface cleaner for mouse users.

### Fixed
- Fixed the first row on the Outfits and Clothing bag pages sitting too close to the tab bar.
- Fixed the stray outline around the Outfit sets tab and other first controls when opening a page with the mouse.

## v0.02

### Changed
- The studio has a cleaner, calmer look: a softer dark panel, larger type, a slimmer sidebar with full names, and fewer boxes and borders.
- Categories are chosen from one selector, with previous, next, and a list, instead of a wall of small chips.
- Clothing rows show the item name, one short detail, and the price. The buy or wear button appears on the row you are on.
- Outfit sets, the clothing bag, saved looks, settings, and management use the same quieter style.
- Dialogs and notices are rounded, and settings text is shorter and easier to read.

### Added
- Buy this category, buy this section, or buy everything, each with a confirmation that shows the count and the price.
- The clothing bag holds up to 50 outfits for Jason and 50 for Lucia. You can name, update, rename, duplicate, delete, and wear them.
- Keep this outfit on, in Settings, puts your last worn outfit back if the game changes it. It waits and slows down if the game keeps changing it, and it pauses in vehicles, while swimming, in combat, and in cutscenes.
- The last outfit you wore is saved as soon as it changes, separately for Jason and Lucia, and is put back on when the game starts again.
- If bodySOR closes unexpectedly, the next launch says so. The troubleshooting report includes recent steps and clothing failures, with the item name, id, step, and reason.

## v0.01

### Added
- Standalone single-player character appearance studio for GTA VI with a dark charcoal and crimson red interface.
- Eleven appearance sections: Overview, Wardrobe, Clothing Store, Outfits, Body Customization, Hairstyles, Makeup for Lucia, Face and Details, Accessories, Saved Characters, and Settings.
- Local Management page with optional user-set PIN or local toggle, item pricing and visibility controls, item and outfit grants, slider limits, character reset, and an audit log.
- Personal wardrobe and clothing store covering more than 6,300 catalog items across clothing, headwear, eyewear, masks, jewelry, hairstyles, hair colors, makeup, facial hair, and tattoos.
- Preview while browsing option that shows items on your character immediately while scrolling, requires one more click to wear or buy, and restores your previous look if you cancel or close the menu.
- Purchase confirmation prompts, duplicate-purchase protection, and prorated pricing on pre-made outfits when you already own some of their pieces.
- Custom outfit creator with save, equip, update, duplicate, rename, and delete actions, plus a quick toggle to hide or restore your outer outfit while keeping base body layers intact.
- Live body customization with 36 body shape sliders across six groups, character height from 100% to 125%, 8 clothes fit sliders, 30 facial bone sliders, body presets, and save or cancel controls.
- Preview camera with Full Body, Front, Side, Back, and Face views, rotation, and zoom framed beside the studio panel.
- Automatic loading of saved appearances when entering the game or switching between Jason and Lucia, with safe saves and rolling backups.
- Automatic import of saved Jason and Lucia body shape sliders from viseSOR.
- Full mouse, keyboard, text entry, hotkey rebinding (default F3), and controller support, scaling cleanly at 1080p and 1440p.
- Diagnostic report shortcut (Ctrl+Shift+F9) that saves a sanitized log of dressing, slider, and camera steps.
- Standalone Windows loader and updater that works alongside viseSOR v0.08 in either load order.
