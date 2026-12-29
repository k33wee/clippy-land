# clippy-land

![GitHub License](https://img.shields.io/github/license/k33wee/clippy-land)
![GitHub Repo stars](https://img.shields.io/github/stars/k33wee/clippy-land)

COSMIC panel applet for keeping a history of recently copied text and images.

Search your clipboard, pin entries for later, and preview text or images before copying them.

<img src="./resources/example.png" alt="Clippy Land history with Clippy and the main features shown as clipboard entries" width="360">

## Usage

Install **Clippy Land** from [COSMIC Store](https://github.com/pop-os/cosmic-store)
under **COSMIC Applets**, or use one of the installation guides below.

Open **COSMIC Settings → Desktop → Panel → Applets** and add "Clippy Land" to your panel.
You might need to log out and back in to see the applet in the list of available applets.

Click the panel icon to open history. Select an entry to copy it and, by default,
paste it into the active app. Use the pin to keep an entry, the eye to preview it,
and the top-right gear to open Settings. The padlock next to the gear switches
**Private mode**: while it is on, new clips are not added to the history.
You can also [set up a keyboard shortcut](#keyboard-shortcut).

## Guides

<details>
<summary>Features and keyboard controls</summary>

## Main features

- Keep a history of recent clipboard entries (text + images), with configurable limits
- Copy an entry with a single click or Enter, optionally paste it into the previously focused app, and auto-close the popup
- Remove individual entries from the history
- About and Settings sit on top, above a search field that shares its row with a small **Clear** action removing only unpinned entries
- Pin important entries to the top of the history (configurable pin limit); pinned entries always survive app restarts and reboots, and the rest of the history does too while **Keep history between restarts** is on
- **Private mode** pauses the history: switch it with the padlock in the popup header or in Settings, and nothing new is recorded until it is switched off. Existing entries stay available, the panel icon turns into a padlock, and the switch is remembered across restarts
- In-popup **Settings** panel to adjust limits and apply them immediately:
  - max history entries
  - max pinned entries
  - whether to save the whole history between restarts, or only pinned entries
  - whether to record new images (text-only history when disabled)
  - whether to record new clips (private mode)
  - max image byte size
  - max image dimensions
  - paste into the active app after selection
  - close the popup after selection
- One card per entry, with a little space between entries and a wider gap after the pinned ones:
  - every row has the same compact height, text or image, so about six entries fit in the list; a text row shows two lines of its excerpt and never changes height on hover or keyboard focus
  - URL styling remains copy-on-selection, and the eye button opens the full-text preview
  - each row keeps pin, preview, and delete in a rail on the right, top to bottom in that order so delete is never next to pin; on rows with nothing to preview, delete moves up and a dimmed, slashed eye that cannot be activated takes the last place
  - image rows are as tall as text rows, with contain-fit thumbnails; original dimensions appear in an image badge on hover or keyboard focus, with format and file size in its tooltip
  - image rows have an eye button for a larger, contain-fit preview, decoded on demand with bounded memory
  - empty history and unmatched searches show a centered status and a helpful hint
- Move between entries with keyboard ( **up/down** or **k/j** to navigate rows; **left/right** or **h/l** to move between the entry and its row actions: copy, pin, preview (when available), delete)
- Keyboard activation and escape behavior:
  - press **Enter** on an entry to copy it and, by default, paste it into the previously focused app
  - press **Enter** on the focused row action (including the preview eye button) to activate that action
  - while the text preview overlay is open, use **up/down** or **k/j** to scroll it
  - press **Q** to close either preview overlay
  - press **Esc** to return from a preview, Settings, or About to history; press it again to close the popup
- An **About** view shows the app version, author, source repository, issue tracker, and license
- Adds keyboard shortcuts for opening the history (see [Keyboard Shortcut](#keyboard-shortcut))

</details>

<details>
<summary>More screenshots</summary>

Screenshots use Clippy and feature descriptions as sample clipboard entries.
Colors follow your COSMIC theme. They are captured at the popup's own 360 px width with the compact rows, over a plain desktop. These captures use the local cosmic-panel blur fix currently being tested.

| Settings | Image preview |
| --- | --- |
| <img src="./resources/screenshots/settings.png" alt="Compact Settings with history, image limits, and behavior controls" width="300" loading="lazy"> | <img src="./resources/screenshots/image-preview.png" alt="Image preview with original dimensions, format, and file size" width="300" loading="lazy"> |

| About | Frosted shortcut popup |
| --- | --- |
| <img src="./resources/screenshots/about.png" alt="About page with version, source, issue tracker, and license" width="300" loading="lazy"> | <img src="./resources/screenshots/shortcut-popup.png" alt="Shortcut popup with Clippy, feature entries, and background blur" width="300" loading="lazy"> |

</details>

<details>
<summary>Install from COSMIC Store</summary>

## Cosmic Store

The applet is officially published on [Cosmic Store](https://github.com/pop-os/cosmic-store). In COSMIC Store it should be under the "COSMIC Applets" category.

If it does not show up in your app store, you'll need to add `cosmic-flatpak` as a source:

```sh
flatpak remote-add --if-not-exists --user cosmic https://apt.pop-os.org/cosmic/cosmic.flatpakrepo
```

Just install it from the store and you'll have the flatpak sandbox installed!

</details>

<details>
<summary>Set up a keyboard shortcut</summary>

## Keyboard Shortcut

You can open the clipboard history with a keyboard shortcut via the `--toggle` flag. The command uses the session D-Bus to notify the running applet without background polling.

Go to **COSMIC Settings → Keyboard → Custom Shortcuts**, add a new shortcut with:

- **Name:** Toggle ClippyLand
- **Command:** `cosmic-applet-clippy-land --toggle` (or `flatpak run io.github.k33wee.clippy-land --toggle` if installed via Flatpak)
- **Shortcut:** your preferred key combo (e.g. `Super+V`)

The shortcut popup closes when it loses keyboard focus (for example, after clicking another window). Esc and the shortcut itself also close it.

> **Note:** Due to a current limitation in the COSMIC panel, opening a popup without a pointer event (i.e. without actually clicking the applet icon) is not natively supported. As a workaround, `--toggle` opens the history as a layer surface rather than as the usual dropdown under the icon. When the focused window is known (via the `cosmic-toplevel-info` protocol), the visible popup appears near the center of that window, including when hosted by COSMIC Panel. Opposing layer-shell anchors and output-relative margins keep the actual surface near that window while working around the panel proxy's configure limitation. Otherwise it falls back to the top strip on the **active monitor** (the compositor tracks which output you are working on, even with no windows open). The desktop entry requests privileged compositor access with `X-HostWaylandDisplay=true`. When launched by a supporting COSMIC Panel, native and Flatpak applets share its granted connection for clipboard capture/publishing, focused-window tracking, and auto-paste. If that connection or the required protocols are unavailable (including a direct sandbox launch), the applet keeps the active-monitor placement fallback.

For local development, the binary also supports:

- `--standalone`: force open popup on startup
- `--no-standalone`: disable auto-open behavior

</details>

<details>
<summary>Settings, limits, and stored data</summary>

## Settings

You can open the in-popup settings panel with the top-right gear button. Compact rows group history, image, and behavior controls; hover a label for range or behavior details. Numeric changes use the fixed **Apply** button; behavior switches still save immediately.

Image size is displayed in **MiB** (0.25–64), while the existing configuration continues to store `max_image_bytes` in bytes. Fractional values are supported and opening/saving Settings preserves existing byte limits.

Settings are validated before apply/save. Current allowed ranges are:

- `max_history`: `30..=5000`
- `max_pinned`: `0..=500` and must be `<= max_history`
- `persist_history`: save the whole history and restore it on the next start; off, only pinned entries are saved
- `capture_images`: record new images (including local image files offered by the clipboard); disabling it skips image transfers/decoding and keeps existing history and pins. File URIs offered as text can still appear as text.
- `private_mode`: record nothing; new clips are dropped until private mode is switched off, while existing history and pins are kept
- `max_image_bytes`: `262144..=67108864`
- `max_image_dimension_px`: `512..=16384`
- `paste_on_action`: paste an activated entry with Ctrl+V, or Ctrl+Shift+V in recognized terminals
- `close_popup_on_action`: close the popup after activating an entry

By default, Clippy Land starts with:

- `capture_images = true`
- `private_mode = false`
- `persist_history = true`
- `paste_on_action = true`
- `close_popup_on_action = true`
- `max_history = 200`
- `max_pinned = 20`
- `max_image_bytes = 8 MiB`
- `max_image_dimension_px = 8192`

Config is stored at `~/.config/clippy-land/config.toml` (or `$XDG_CONFIG_HOME/clippy-land/config.toml`), and can be overridden with `CLIPPY_LAND_CONFIG`.

Auto-paste uses Ctrl+V for normal apps and Ctrl+Shift+V for recognized terminals (including COSMIC Terminal), selected from the focused window's app ID after closing the popup. This lets the terminal handle clipboard/bracketed paste into shells and nvim, rather than typing clipboard text as keystrokes. Unknown app IDs or unavailable toplevel tracking retain Ctrl+V; custom terminal keybindings may require manual paste. `wl-paste` only reads the clipboard and cannot paste into another window.

Auto-paste requires the compositor to expose the `zwp_virtual_keyboard_v1` Wayland protocol. If virtual-keyboard access is unavailable, Clippy Land still copies the entry and closes the popup, but does not inject a paste shortcut. COSMIC restricts this protocol on ordinary sandbox connections, but permits the privileged connection granted to panel applets. The grant is applet-level access, not a per-protocol permission dialog; no additional broad filesystem permission is needed. Without it, Flatpak installations retain the copy-only fallback.

The history is stored as app state so it survives app restarts and reboots: pinned entries always, and the other entries while `persist_history` is on. Text entries are saved in a small TOML manifest, while images store metadata in the manifest and their bytes and thumbnails as blobs beside it, named by content so each is written once. The manifest is rewritten in the background after a change, at most one write at a time and never on a timer, so an idle applet does no work for it; the file and its blobs are readable by the owner only. Clips copied while private mode is on are never saved. By default, the history is stored at `$XDG_STATE_HOME/clippy-land/history.toml` or `~/.local/state/clippy-land/history.toml`; `CLIPPY_LAND_HISTORY` overrides the path, and `CLIPPY_LAND_PINNED_HISTORY` (the name from versions that saved pins only) still works. A `pinned-history.toml` left by an older version is read once and replaced by the first save.

The **Clear History** action removes only unpinned entries. To remove a pinned entry, unpin it or delete that entry directly.

</details>

<details>
<summary>Install with Flatpak</summary>

## Install with Flatpak

1. Add the required remotes (if not already added):

```bash
flatpak remote-add --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
```

2. Download the latest `.flatpak` from the [releases page](https://github.com/k33wee/clippy-land/releases/).
3. In a terminal, navigate to the directory where you downloaded the `.flatpak` file and run:

```bash
flatpak install --user ./clippy-land_<version>.flatpak
```

This will install the applet for your user. If you encounter missing runtime errors, ensure the remotes above are added and try again.

</details>

<details>
<summary>Install for Debian/Ubuntu</summary>

## Install for Debian/Ubuntu

Download the latest .deb from the [releases page](https://github.com/k33wee/clippy-land/releases/):
In a terminal, navigate to the directory where you downloaded the .deb file and run:

```bash
sudo apt install ./cosmic-applet-clippy-land_<version>_amd64.deb
```

The packaged desktop entry now points directly at `/usr/bin/cosmic-applet-clippy-land`, so COSMIC will not accidentally launch an older binary from your `$PATH` during upgrades.

</details>

<details>
<summary>Install for Fedora</summary>

## Install for Fedora

Thanks to [lorduskordus](https://github.com/lorduskordus) there is now an RPM package on COPR.

- [copr.fedorainfracloud.org/coprs/kordus/cosmic-applets](https://copr.fedorainfracloud.org/coprs/kordus/cosmic-applets)

Traditional Fedora

```sh
sudo dnf copr enable kordus/cosmic-applets
sudo dnf install cosmic-applet-clippy-land
```

Fedora Atomic

```sh
sudo wget \
    https://copr.fedorainfracloud.org/coprs/kordus/cosmic-applets/repo/fedora/kordus-cosmic-applets.repo \
    -O /etc/yum.repos.d/_copr:copr.fedorainfracloud.org:kordus:cosmic-applets.repo
rpm-ostree install cosmic-applet-clippy-land
```

</details>

<details>
<summary>Build and install with just</summary>

## Build/Install with just

### Dependencies

- Wayland clipboard support (via `wl-clipboard-rs`)
- Build dependencies for libcosmic:

```bash
sudo apt install cargo cmake just libexpat1-dev libfontconfig-dev libfreetype-dev libxkbcommon-dev pkgconf
```

```bash
# build
just build

# install system-wide under /usr
sudo just install

# uninstall the system-wide source install
sudo just uninstall
```

`just install` now renders the desktop entry with an absolute `Exec=` path for the chosen prefix, so the applet launcher stays tied to that exact install instead of whichever `cosmic-applet-clippy-land` happens to appear first in `$PATH`.

</details>

<details>
<summary>Run the tests</summary>

## Testing

Use the provided `just` recipes:

```bash
# unit/integration tests
just test

# tests intended for Wayland runtime environments
just test-wayland

# end-to-end Wayland interaction checks
just e2e
```

E2E tests need a Wayland session and a session bus: they start the applet with an isolated bus name and config, drive the popup over D-Bus (no keystrokes are injected into other windows, auto-paste is disabled), and restore the clipboard afterwards.

</details>

<details>
<summary>Custom install paths and cleanup</summary>

## Install with custom paths

Pass a `prefix` variable to install everything under a custom root:

```bash
# install under ~/.local for the current user without sudo
just prefix="$HOME/.local" install

# uninstall the current user's ~/.local source install
just uninstall-user

# equivalent explicit form
just prefix="$HOME/.local" uninstall
```

If an older user-local install was created with `sudo just prefix=~/.local install`, its files may be owned by root. Remove that old root-owned local install once with `sudo just prefix="$HOME/.local" uninstall`, then use the non-sudo `~/.local` commands above for future user-local installs.

All paths are derived from `prefix`:

| Path                                         | Default                  |
| -------------------------------------------- | ------------------------ |
| `<prefix>/bin`                               | binary + launcher script |
| `<prefix>/share/applications`                | `.desktop` file          |
| `<prefix>/share/icons/hicolor/scalable/apps` | app icon                 |
| `<prefix>/share/metainfo`                    | MetaInfo file            |
| `<prefix>/share/licenses/<appid>`            | license                  |

If you previously installed Clippy Land under `~/.local` and then switched to the `.deb` or another system install, remove the older user-local install first with `just uninstall-user`. Per the desktop entry spec, a user-local desktop file with the same ID overrides the system one, and older applet installs could also leave behind a stale `~/.local/bin/cosmic-applet-clippy-land` binary.

</details>

<details>
<summary>Technical notes</summary>

## Notes

This applet listens for Wayland data-control selection events and updates the
history only when the clipboard contents change.

- App ID is currently `io.github.k33wee.clippy-land`.
- Debug wrapper log path defaults to `${XDG_STATE_HOME:-$HOME/.local/state}/clippy-land/panel-debug.log`.

</details>

## Contributing docs

- For issue reporting and panel-log collection, see [DEBUGGING.md](./DEBUGGING.md).
- For adding or updating translations, see [TRANSLATION.md](./TRANSLATION.md).

## Attribution

- "Cosmic Icons" by System76 is licensed under CC-SA-4.0
