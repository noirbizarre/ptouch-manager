<h1 align="center">ptouch-manager</h1>

<p align="center"><strong>GTK4/LibAdwaita UI for Brother P-Touch printers</strong></p>

<p align="center">
  <a href="https://github.com/noirbizarre/ptouch-manager/actions/workflows/ci.yaml">
    <img src="https://github.com/noirbizarre/ptouch-manager/actions/workflows/ci.yaml/badge.svg" alt="CI">
  </a>
  <a href="https://codecov.io/gh/noirbizarre/ptouch-manager">
    <img src="https://codecov.io/gh/noirbizarre/ptouch-manager/graph/badge.svg" alt="Codecov">
  </a>
  <img src="https://img.shields.io/github/v/release/noirbizarre/ptouch-manager" alt="Release">
  <img src="https://img.shields.io/github/license/noirbizarre/ptouch-manager" alt="License">
</p>

---

A GTK4 and libadwaita user interface for Brother P-Touch label printers on Linux,
using [ptouch-rs](https://github.com/vowstar/ptouch-rs).
It detects Brother P-touch printers on USB and shows their status and tape. A new
label takes the width of the installed tape and is 50 mm long. You can add text
boxes, then select, move and resize them. You cannot change their content, add
images or print yet.

## Installation

```bash
paru -S ptouch-manager-bin  # or your AUR helper of choice
```

Or download the x86_64 Linux archive from the
[latest release](https://github.com/noirbizarre/ptouch-manager/releases/latest).
It is built on Arch Linux and needs GTK4 and libadwaita installed.

## Usage

```bash
ptouch-manager
```

| Shortcut | Action |
|---|---|
| `Ctrl+N` | New label |
| `F5` | Refresh the printers |
| `F9` | Show or hide the properties |
| `Ctrl++`, `Ctrl+-` | Zoom in or out |
| `Ctrl+0` | Fit the label to the window |
| `F10` | Open the main menu |
| `Ctrl+W` | Close the window |
| `Ctrl+Q` | Quit |

## Label canvas

Click an object to select it, drag it to move it, and drag a handle to resize it.
`Ctrl` with the mouse wheel zooms around the pointer. With the canvas focused:

| Key | Action |
| --- | --- |
| `Tab`, `Shift+Tab` | Select the next or previous object |
| Arrows | Move the selected object by 1 mm |
| `Shift` + arrows | Move it by 0.1 mm |
| `Alt` + arrows | Resize it by 1 mm |
| `Escape` | Deselect |

## USB access

The AUR package installs a udev rule that gives the user of the local session
access to the printer. Reconnect the printer after installing the package. If you
build from source, install the rule yourself:

```bash
sudo install -Dm644 data/70-ptouch-manager.rules /etc/udev/rules.d/70-ptouch-manager.rules
sudo udevadm control --reload-rules
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

GPL-3.0-or-later — see [LICENSE](LICENSE). Copyright (c) 2026 Axel Haustant.
