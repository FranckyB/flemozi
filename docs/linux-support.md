# Linux (X11) support

This document describes the initial Linux port of the Rust/iced Flemozi and,
importantly, what still needs on-device testing.

## Status

Flemozi now **compiles and links for Linux** (`x86_64-unknown-linux-gnu`). The
Linux platform layer lives in [`src/linux.rs`] and is aliased as `platform` in
`app.rs` exactly like [`src/win32.rs`] and [`src/macos.rs`].

Runtime behaviour has **not** been verified yet (see the test plan below) — the
port is code-complete and builds warning-free, but focus/paste/positioning are
inherently machine- and window-manager-specific and must be exercised on a real
X11 desktop.

## Design (how Linux differs from Windows/macOS)

| Concern | Windows / macOS | Linux (this port) |
|---|---|---|
| Keyboard capture | Global low-level hook (`WH_KEYBOARD_LL` / `CGEventTap`) feeding an internal channel | Window takes focus; iced's own `keyboard::Event`s are translated to `HookKeyEvent` (`from_iced_key`) |
| Overlay focus | Shown **without** activating (target keeps focus) | Overlay **takes** focus; previous window is remembered and refocused on hide |
| Paste | Clipboard + synthetic Ctrl/Cmd+V | Clipboard (arboard) + synthetic Ctrl+V via the **XTEST** extension |
| Tray icon | `tray-icon` (Show/Exit menu) | **None** — `tray-icon` pulls GTK on Linux, which does not co-exist with the winit/iced loop. The app lives in the background; quit from the **Settings → Exit** button |
| Window show/hide | Raw `ShowWindow` / `NSWindow` | iced `window` commands (`set_mode`/`move_to`/`gain_focus`) so winit renders; `x11rb` only for EWMH hints, focus-restore and paste |
| Config storage | `%APPDATA%\flemozi` | `$XDG_CONFIG_HOME/flemozi` (→ `~/.config/flemozi/config.json`) |
| Launch at startup | Start-Menu `.lnk` via PowerShell | XDG autostart entry at `$XDG_CONFIG_HOME/autostart/flemozi.desktop` |

Rationale: a global X11 keyboard grab is fragile and clashes with the WM. Letting
the overlay take focus and translating iced key events keeps everything inside
one event loop, at the cost of a brief focus switch that we undo before pasting.

## Dependencies

* `x11rb` (with the `xtest` feature) — X11 window management + synthetic paste.
  Pure Rust, already present transitively via winit, so no new C build deps.
* `tray-icon` is now a **non-Linux** dependency (`cfg(not(target_os = "linux"))`),
  which also avoids compiling `muda`'s GTK backend on Linux.
* The global hotkey still works on X11 via the existing `global-hotkey` crate.

No extra system `-dev` packages are required to build the Linux target.

## Known limitations (first cut)

1. **Wayland is not supported.** X11 only. Under a Wayland session most of this
   (global hotkey, XTEST paste, `_NET_ACTIVE_WINDOW`) will not work. Run under an
   X11 session, or use `GDK_BACKEND=x11`/an X11 login. Wayland needs a separate
   design (portals + compositor-specific global-shortcut protocols).
2. **GIF paste is degraded.** Real "paste a GIF file" needs owning the X11
   selection with a `text/uri-list` target, which arboard cannot do. As a
   stop-gap the GIF is written to a temp file and its `file://` URI is pasted as
   text. Emoji/emoticon (text) paste is full-featured.
3. **Single X screen** for placement. `get_screen_size()` returns the whole X
   screen; per-monitor placement via RandR is a future refinement.
4. **No tray icon.** Summon with the global hotkey; quit from Settings → Exit.

## On-device test plan (X11 session)

Build & run:

```sh
cargo run                      # or: RUST_LOG=flemozi=info cargo run
```

Then verify, in order:

1. **Starts clean:** no panic; process stays alive with no visible window.
2. **Summon:** press the global hotkey (default `Ctrl+Alt+.`). The picker should
   appear near the cursor, on top, and **take keyboard focus**.
   - ⚠️ *Primary risk:* the window is mapped via raw X11 (`map_window`) while
     winit believes it is hidden. If it shows up **black/unrendered**, the fix is
     to drive show/hide through iced's `window` commands instead of raw
     map/unmap. This is the first thing to check.
3. **Type to search:** characters, Shift symbols, Backspace/Delete, arrows,
   Ctrl+A/Ctrl+C, Home/End all reach the custom search box.
4. **Copy/paste:** select an emoji, press Enter. Window hides, focus returns to
   the previous app, and the emoji is pasted there (XTEST Ctrl+V).
5. **Escape:** clears the query, then (when empty) hides the window.
6. **Quit:** Settings tab → "Exit Flemozi" cleanly terminates the process.
7. **GIF tab:** trending/search load; selecting one pastes the file URI (see
   limitation #2).

Capture `RUST_LOG=flemozi=info` output while testing — `src/linux.rs` logs each
X11 step (`show_no_activate`, `foreground_window`, `paste_emoji`, …), which makes
focus/paste issues easy to localise.
