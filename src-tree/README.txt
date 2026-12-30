viseSOR v0.03 - standalone trainer menu for Windows
===================================================

HOW TO LAUNCH
-------------
1. Run viseSOR-Injector.exe.
2. Click Install and choose your game folder (for example vodka-continued).
3. Start the game normally — viseSOR loads automatically.
4. In-game, open the menu with F8 (controller: RB + A).

The trainer is embedded inside viseSOR-Injector.exe. Do not place an old
loose DLL beside the exe unless you intentionally want to override it.

DEFAULT OPEN KEYS
-----------------
Keyboard:   F8
Controller: RB + A
You can change the open key in Keybinds.

CONTROLS
--------
Mouse:      Hover and click rows, header pills, and rail items; wheel scroll;
            drag sliders; drag the header to move the menu; right-click Back.
Keyboard:   Arrows / Enter / Backspace / Esc; Tab = rail & header focus;
            H or F = Favorite; Ctrl+Shift+F10 = Save debug report.
Controller: D-pad / sticks; A Select; B Back; LB/RB categories; R3 Favorite.

KEYBINDS
--------
Open Keybinds from the side rail.
Quick keybinds: master switch for custom binds while the menu is closed.
On a bindable row, press B to choose a key. Press Delete to clear it.
You can use a key, Ctrl/Shift/Alt plus a key, Mouse4 or Mouse5.
If the key is already used, the bind is refused and the message names
what uses it. Clear or rebind that one first.
Built-in keys that stay reserved: F8 menu open, F1 settings overlay,
F6 presets, Y emote sync, Z emote wheel, Ctrl+F search,
Ctrl+Shift+F10 debug report.
Binds are saved in viseSOR-Setting.toml.

PERFORMANCE OVERLAY
-------------------
Open it from Settings > Overlay > Performance Overlay, or from the top
of Display.
It is off by default. Turn on Enable Performance Overlay.
It shows base FPS, frame time, average FPS, 1% low FPS, a frame-time
graph, CPU, RAM, GPU and VRAM. A stat that cannot be read is hidden.
Base FPS counts the game's own frames. It does not add frames created
by frame generation.
You can choose which stats show, the corner, the size and the opacity.
The overlay can be bound to a key like any other toggle.
This is separate from Trainer Perf, which shows the trainer's own cost.

NAVIGATION & DISPLAY
--------------------
Header:     Live active-feature status chip (opens On now), Favorites, Recent,
            and Search quick-access buttons.
Rail:       Player, Vehicle, NPC, Weapon, Teleport, World, Weather, Fun, Misc,
            Display, Keybinds and Settings.
Display:    Performance Overlay, theme presets, category accent tint, icon style,
            opacity, size, and per-slot colour editor.

LOADER
------
Single page: Installation and Changelog together on one screen.
Updates:     Checks for new versions automatically. When a newer release is
             available, a prominent Update button appears with its notes.
             After updating, the loader refreshes the installed trainer DLL
             automatically on launch. You can also install a zip with
             Install zip.

INPUT BLOCKING
--------------
While the menu is open, in-game keyboard, mouse and controller input is
blocked so navigating the menu never moves or shoots in game. Releases
always pass through so keys never get stuck.
You can turn this off under Settings -> Block game input (on by default).

DEBUG REPORT
------------
In-menu:    Settings -> Save debug report (or Ctrl+Shift+F10)
            Saved to %LOCALAPPDATA%\viseSOR\reports\
Loader:     Click Debug report to generate and open it in Explorer.

REMEMBER FEATURES
-----------------
Settings -> Remember features is on by default.
Safe gameplay toggles and values, such as God mode, abilities, weapons,
vehicle handling and HUD choices, are saved shortly after you change
them and restored next launch once you are in the world. A short notice
says how many were restored. Features you turn off are not saved.
Vehicle features wait until you enter a vehicle. If you change a feature
while it is being restored, your change is kept.
Settings -> Forget saved features clears those saved gameplay features
and stops a restore that is still running. Turning Remember features off
does the same.
Hold Shift while the trainer starts, or when restoring is about to
start, to skip restoring once.

Not restored: noclip, freecam, pause, freeze, slow motion, recording,
riot and fun chaos toys, WIP items, one-shot actions, and money or
stats that ask for confirmation.

Keybinds, the open key, theme, overlay settings, favourites, recent
items and menu position are saved as well.

SETTINGS & LOGS
---------------
%LOCALAPPDATA%\viseSOR\
Settings from v0.01 are migrated automatically on first run.
