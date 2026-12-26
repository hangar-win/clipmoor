# Clipmoor

An encrypted clipboard history for Windows and macOS. On Windows it replaces Win+V.

<p align="center"><img src="docs/screenshots/list-dark.png" width="380" alt="Clipmoor panel, List layout, dark theme"></p>

## What it does

- **One shortcut away.** On Windows a low-level keyboard hook catches Win+V before Windows does; you can turn the takeover off. On macOS the panel opens with ⇧⌘V. You can choose another shortcut on both.
- **Never steals focus.** The panel is a non-activating overlay, so the app you were typing in keeps focus and its open menus and popups stay open. Choosing an item pastes straight into that app.
- **Opens at the caret.** You can also place it at the mouse pointer or in the centre of the screen.
- **Three layouts plus a compact mode:** List, Shelf (a horizontal strip of cards) and Palette (a list with a detail pane). Compact mode shows one line per item.
- **Detects each item's type automatically:** text, image, link, colour or code. Each type gets its own colour band.
- **Pins and pin groups.** Pinned items never expire. Put them in named groups by dragging a card onto a group pill, or with right-click → Move to group.
- **Search and filters.** Typing searches straight away. The filter button opens type, group and source filters; Tab cycles the type and Ctrl+K (⌘K) picks the source app.
- **Preview** of any item in a separate window (Ctrl+Space, or ⌘Space on macOS).
- **Quick pin and delete.** Hover a card to pin or delete it. Deleting a single item is immediate and can't be undone.
- **Locks secrets for you.** API keys, tokens and text that looks like a password are masked and locked automatically. See [Privacy and security](#privacy-and-security).
- **Quick numbers.** Ctrl+1–9 (⌘1–9 on macOS) pastes one of the first nine visible items.
- **Plain paste** drops formatting (HTML, RTF and images) and pastes only the text.
- **Keep open.** The panel stays open after pasting and when you click elsewhere. With keep-open on, Esc collapses it to a small bar.
- **Configurable shortcuts**, with checks for clashes and for shortcuts the system reserves.
- **Themes and colours:** light, dark or follow the system, five preset palettes, and your own colours for each theme.
- **Retention.** History keeps the last 500 items or 30 days by default, whichever limit is reached first. Pins don't count toward the limit.
- **English and Turkish UI.**

| List, light | Compact list |
|---|---|
| ![List layout, light theme](docs/screenshots/list-light.png) | ![Compact list](docs/screenshots/compact-list-dark.png) |

**Shelf**

![Shelf layout](docs/screenshots/shelf-dark.png)

**Palette**

![Palette layout](docs/screenshots/palette-dark.png)

**Settings → Appearance**

![Settings, Appearance page](docs/screenshots/settings-appearance-dark.png)

## Privacy and security

- **Your clipboard stays on your computer.** No account, no sync, no analytics. The only network traffic is the update check: at start and every 6 hours Clipmoor asks GitHub Releases for a newer version, and it downloads one only when you choose to update. Data is stored in `%LOCALAPPDATA%\app.clipmoor` on Windows and `~/Library/Application Support/app.clipmoor` on macOS.
- **Encrypted at rest.** Every item is sealed with AES-256-GCM using its own key, derived with HKDF-SHA512 from a 512-bit master key. Duplicates are detected with a keyed HMAC, never with the plain content.
- **Master key protection.** On Windows the master key is wrapped by an RSA key in the TPM (Microsoft Platform Crypto Provider), or by DPAPI under your Windows account if there is no TPM. On macOS it is kept in your login Keychain. Settings → Security shows which method is in use. If the key is lost, for example because the TPM was reset or the system was reinstalled, the history cannot be recovered.
- **Locks.** You can lock a single item, a whole pin group, or all history, and open them with Windows Hello (Touch ID or your Mac password on macOS), a Clipmoor password, or either one. A locked item's key needs the master key plus a lock key. On Windows only a Windows Hello signature or the Clipmoor password (Argon2id, 64 MiB) can open that lock key. On macOS its secret is kept in the Keychain, and Clipmoor asks for Touch ID or your Mac password before using it. The password is never stored and can't be recovered; wrong tries wait longer each time, up to 15 minutes. How long an unlock lasts is configurable: ask every time, 5 minutes, 10 minutes, or while the app runs. Items lock again on screen lock, sleep and user switch unless you turn that off.
- **Sensitive items lock themselves.** API keys, tokens, private keys, connection strings with a password and text that looks like a password are masked in the panel and need an unlock to paste. Until your first unlock after a lock or restart they are sealed with the master key only; the unlock adds the lock key. Certain matches are deleted 1 day after last use unless pinned. Detection is by shape, so simple passwords are missed. You can turn it off in Settings → Security, and it stays off where no unlock method is set up.
- **Kept out of other clipboard histories.** When you paste a locked item, Clipmoor marks it as private so that Windows clipboard history and clipboard managers that respect the mark skip it. If Windows clipboard history is turned on, the Security page warns you, because Windows keeps its own unencrypted copies.
- **Excluded apps.** Anything copied from apps on this list is never saved, matched by process name. Copies that a password manager marks as private are skipped too. You can also pause capture from the tray or menu bar icon.

## Default shortcuts

All of these can be changed in Settings → Shortcuts.

| Action | Windows | macOS |
|---|---|---|
| Open the panel | Win+V | ⇧⌘V |
| Paste the selected item | Enter | Return |
| Copy only (no paste) | Shift+Enter | ⇧Return |
| Plain paste | Ctrl+Shift+Enter | ⇧⌘Return |
| Pin / unpin | Ctrl+P | ⌘P |
| Preview | Ctrl+Space | ⌘Space |
| Source filter | Ctrl+K | ⌘K |
| Close | Esc | Esc |
| Quick number | Ctrl+1–9 | ⌘1–9 |

These keys can't be changed: the arrow keys (move the selection), Home/End, Tab and Shift+Tab (cycle the type filter), Backspace, typing (search), and Ctrl+A/C/X/V (⌘ on macOS), which select, copy, cut and paste the search text. A mouse click pastes, and right-click opens the item menu.

## Install

### Windows

Windows 10 or 11, x64.

1. Download `Clipmoor_<version>_x64-setup.exe` from [GitHub Releases](../../releases).
2. Run it. It installs for your user account only (`%LOCALAPPDATA%\Clipmoor`) and doesn't ask for administrator rights.
3. The installer is unsigned, so SmartScreen shows "Windows protected your PC". Click **More info**, then **Run anyway**.
4. The **Start with Windows** box on the last page is unchecked by default. You can change it later in Settings.

Good to know:

- Unsigned apps don't run on machines with **Smart App Control** turned on.
- If a window running as administrator is in the foreground, Win+V opens the Windows clipboard panel instead.
- Uninstalling removes the Start with Windows entry. Your data is kept unless you tick the delete application data box on the uninstall screen.

### macOS

Apple silicon and Intel, from version 0.1.5.

1. Download the `.dmg` from [GitHub Releases](../../releases), open it and drag Clipmoor to Applications.
2. The app is not notarized by Apple, so macOS blocks it the first time. Open it once, then go to **System Settings → Privacy & Security** and click **Open Anyway**.
3. Allow Clipmoor under **Privacy & Security → Accessibility**. It needs this to catch the shortcut, read keys while the panel is open and paste into other apps.
4. Press ⇧⌘V.

If the shortcut stops working after an update, remove Clipmoor from the Accessibility list and add it again.

## Build from source

Prerequisites:

- Rust (stable)
- Node.js 24 and pnpm 10
- Windows: Visual Studio C++ build tools with the Windows SDK, and the WebView2 runtime (already installed on Windows 11)
- macOS: Xcode Command Line Tools

```sh
pnpm install
pnpm tauri dev      # run with hot reload

# Windows: NSIS installer in src-tauri/target/release/bundle/nsis
pnpm tauri build

# macOS: app and .dmg in src-tauri/target/release/bundle
pnpm tauri build --bundles app,dmg --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

Tests:

```sh
pnpm test                                   # frontend (Vitest)
cargo test --manifest-path src-tauri/Cargo.toml
```

## Releasing

Push a tag named `vX.Y.Z`. The [Release workflow](.github/workflows/release.yml) sets the app version from the tag, runs both test suites on Windows and macOS, and creates a **draft** GitHub release with the Windows installer and a universal macOS `.dmg` attached. The macOS app is signed ad hoc, not notarized, so macOS blocks it on first open until it is allowed in System Settings → Privacy & Security. Publish the draft by hand.

## Project structure

```
src/                    React UI (one bundle for every window)
  app/                  window entry points: panel, settings, preview
  components/           panel (layouts: list, shelf, palette), settings, preview, unlock, ui
  services/             typed wrappers around Tauri commands and events
  types/  utils/        shared types; pure logic (state, shortcuts, colours), unit tested
  locale/  lib/         TR/EN strings; tokens, themes, StyleX helpers
src-tauri/src/          Rust backend: capture, store (SQLite), crypto, locks, keys, settings, tray, updates
  win/                  Win32: keyboard hook, caret, paste, clipboard, Hello, TPM/DPAPI key wrap
  mac/                  AppKit: event tap, caret, paste, clipboard, Touch ID, Keychain
design-system/          design tokens (tokens.dtcg.json) and component notes
```

## Status

Early version (0.1.x) for Windows 10/11 (x64) and macOS. macOS support is new.

License: TBD.
