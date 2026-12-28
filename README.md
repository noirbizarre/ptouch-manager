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
You can open a new label and see the editor layout, but you cannot edit or print
it yet.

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
| `F9` | Show or hide the properties |
| `F10` | Open the main menu |
| `Ctrl+W` | Close the window |
| `Ctrl+Q` | Quit |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

GPL-3.0-or-later — see [LICENSE](LICENSE). Copyright (c) 2026 Axel Haustant.
