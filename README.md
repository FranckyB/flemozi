<p align="center"><img width="200" src="assets/logo.png"></p>
<h1 align="center">Flemozi</h1>

<p align="center">
    A simple, fast, and lightweight emoji picker for the desktop.
</p>

Flemozi is a native Rust picker for emoji, GIFs, and text emoticons. A global shortcut opens it, the selected item is copied, and the window closes.

The original project and its notes are in the [official README](https://github.com/KRTirtho/flemozi/blob/main/README.md).

![Flemozi emoji picker](assets/screenshots/one.png)

![Flemozi GIF picker](assets/screenshots/two.png)

![Flemozi emoticon picker](assets/screenshots/three.png)

## This fork

This fork brings the Rust picker back in line with the earlier Flutter release, and makes it work natively on CachyOS. The changes below are ours.

### Linux and CachyOS

- Linux support through X11/XWayland, including focus, hide, and paste
- Wayland global shortcut through the desktop portal
- Follows the Plasma color scheme, accent color, and blur setting
- Config and recents stored in the user config directory
- Single instance: launching again reopens the existing picker
- Default shortcut is Meta+;
- Shortcut can be recorded in Settings

### Picker

- Recents for emoji, emoticons, and GIFs
- Emoji, emoticon, and GIF views grouped by category
- Category jump column, including GIPHY categories
- GIF results in a masonry layout, with recent GIFs before trending
- Search looks through emoji, emoticons, and GIFs together, with the current tab's matches first
- Emoticons have names, so a search such as `flip table` finds the matching face
- An Others group holds the extra emoticons
- Hovering an emoji or emoticon updates the preview; clicking pastes it
- Search can be cleared with the field button, and cut, copy, and paste work in search
- Clearing a GIF search stops that search and restores Recent and Trending
- On Linux, a selected GIF is placed on the clipboard as image data
- The picker hides when it loses focus

## Building

Rust 1.85 or newer.

On Linux, pick one of these:

To install the picker for the current user:

```bash
./install.sh
```

The script builds the release binary and installs `flemozi` to `~/.local/bin`, with a desktop entry and icon under `~/.local/share`. Set `PREFIX` to install somewhere else.

To build an AppImage instead:

```bash
./build-appimage.sh
```

The script builds the release binary, downloads `linuxdeploy` and `appimagetool` into `dist/.appimage-tools` if needed, and writes `dist/Flemozi-x86_64.AppImage`.

`cargo build --release` only writes `target/release/flemozi`. It does not install the picker.

## Credits

Original Flemozi by [Kingkor Roy Tirtho](https://github.com/KRTirtho).

Linux support for the Rust picker by [Adam J. Weigold](https://github.com/aweigold), from the [aweigold/flemozi](https://github.com/aweigold/flemozi) fork.

## License

[GPLv3](LICENSE). Copyright 2023 Kingkor Roy Tirtho.
