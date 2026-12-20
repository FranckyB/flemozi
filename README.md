<p align="center"><img width="200" src="assets/logo.png"></p>
<h1 align="center">Flemozi</h1>

<p align="center">
    A simple✨, fast⚡ and lightweight🪶 emoji picker for desktop operating systems🫶
    <br>
    Available for Linux🐧, Windows🪟 and macOS🍎.
</p>

## Highlights🚀

- Native Rust app built with [Iced](https://iced.rs/), not Electron or Flutter
- Configurable global shortcut to open the emoji picker
- Launches on system startup, runs in the background, and can be invoked from anywhere
- Emoji, GIF, and text-emoticon tabs, including classic ASCII faces and Japanese kaomoji
- Copies the selected item and closes the picker
- Recents for emoji, emoticons, and GIFs

## Rust rewrite

This version is a Rust rewrite of the earlier Flutter Flemozi. The goal is to keep the picker light and native, while bringing the look and behavior back toward the previous app and the Windows emoji/kaomoji picker.

### Closer to the previous version

- Dark, slightly translucent window with rounded corners
- Two-tone layout: lighter title bar and sidebar, darker content area
- Teal accent on the active tab, settings gear, search line, and close button
- Settings gear sits at the bottom of the sidebar
- Search field shows a text caret when it is focused
- Emoji, emoticon, and GIF views are grouped instead of shown as one mixed list
- Emoticons follow Windows-style categories, with bunched strings split into separate items
- GIF results use a masonry layout instead of a rigid equal-size grid
- Opening the picker clears the previous search
- Clicking outside the picker, or leaving it unfocused, hides the window

### Improvements

- Search results show every matching emoji, including gender variants such as person, man, and woman facepalming
- On open, search is focused so you can type immediately
- On Linux, the picker takes keyboard focus so typing goes into Flemozi rather than the previous app
- Recents are stored per user and shown first in each tab
- GIF tab shows recent GIFs first, then trending
- Emoticon chips use a bundled font so Japanese kaomoji render correctly
- Tighter emoji grid, thinner scrollbar, and extra space before the scrollbar
- Linux X11/XWayland support, with config and recents under the user config directory

## Installation📦

<!-- Table listing all the available downloads -->

| Linux                                                                   | Windows                                                       | macOS                                               |
| ----------------------------------------------------------------------- | ------------------------------------------------------------- | --------------------------------------------------- |
| [AppImage⚙️][AppImage]                                                   | [exe🪟][exe]                                                   | [DMG💿][dmg]                                         |
| [Debian🍥/Ubuntu⭕][deb]                                                | WinGet🪟🌈 <br>`winget install KRTirtho.flemozi` | Homebrew🍺 (Soon)<!-- <br>`brew install flemozi` --> |
| [Fedora🎩/OpenSuse🦎][rpm]                                              | Chocolatey🍫 (Soon)<!-- <br>`choco install flemozi`  -->       |                                                     |
| [Tarball][tar]                                                          |                                                               |                                                     |
| [Flatpak📦][Flatpak] <br>`flatpak install dev.krtirtho.Flemozi`                    |                                                               |                                                     |
| [AUR🌁][AUR] <br>`yay -S flemozi`                                       |                                                               |                                                     |

## Sponsor☕💘

[!["Buy Me A Coffee"](https://www.buymeacoffee.com/assets/img/custom_images/orange_img.png)](https://www.buymeacoffee.com/krtirtho)
<a href="https://patreon.com/krtirtho"><img src="https://user-images.githubusercontent.com/61944859/180249027-678b01b8-c336-451e-b147-6d84a5b9d0e7.png" width="250"/></a>

## Screenshots
![Flemozi emoji picker](/assets/screenshots/one.png)

## Contributing🤝

Contributions are always welcome! Please read the [contribution guidelines](CONTRIBUTING.md) first.

## Building from source🛠️

#### Prerequisites📋

- Rust 1.85+ (edition 2024)

#### Building🏗️

```bash
$ git clone https://github.com/KRTirtho/flemozi.git
$ cd flemozi
$ cargo build --release
```

Twemoji PNGs must exist in `assets/twemoji/` for the build-time codegen step.

Built with [Iced](https://iced.rs/), a cross-platform GUI library for Rust.

## Credits🙇

- Kingkor Roy Tirtho (Developer) [@KRTirtho](https://github.com/KRTirtho)

## Acknowledgements🙏

- [Twitter Emoji (Twemoji)](https://twemoji.twitter.com/)


## License📜

This project is licensed under the [GPLv3](LICENSE) license.

<pre align="center">
  Copyright© 2023 Kingkor Roy Tirtho
</pre>

[AppImage]: https://github.com/KRTirtho/flemozi/releases/latest/download/Flemozi-linux-x86_64.AppImage
[tar]: https://github.com/KRTirtho/flemozi/releases/latest
[deb]: https://github.com/KRTirtho/flemozi/releases/latest/download/Flemozi-linux-x86_64.deb
[rpm]: https://github.com/KRTirtho/flemozi/releases/latest/download/Flemozi-linux-x86_64.rpm
[exe]: https://github.com/KRTirtho/flemozi/releases/latest/download/Flemozi-windows-x86_64-setup.exe
[dmg]: https://github.com/KRTirtho/flemozi/releases/latest/download/Flemozi-macos-universal.dmg
[AUR]: https://aur.archlinux.org/packages/flemozi
[Flatpak]: https://flathub.org/apps/dev.krtirtho.Flemozi
