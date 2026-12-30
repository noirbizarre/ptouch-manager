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
label takes the width of the installed tape and is 50 mm long. You can add texts,
images, lines, shapes, frames, tables, barcodes and QR codes, select, move, resize, rotate,
duplicate and delete them, and change the settings of the label. You can save a label to a file and open it again, and
preview it and print it on a USB printer.

## Installation

```bash
paru -S ptouch-manager-bin  # or your AUR helper of choice
```

Or download the x86_64 Linux archive from the
[latest release](https://github.com/noirbizarre/ptouch-manager/releases/latest).
It is built on Arch Linux and needs GTK4 and libadwaita installed.

## Usage

```bash
ptouch-manager              # start with no label open
ptouch-manager port.ptlabel # open a label
```

| Shortcut | Action |
|---|---|
| `Ctrl+N` | New label |
| `Ctrl+O` | Open a label |
| `Ctrl+S`, `Ctrl+Shift+S` | Save the label, or save it under another name |
| `Ctrl+Z`, `Ctrl+Shift+Z` or `Ctrl+Y` | Undo or redo |
| `Delete` | Delete the selected object |
| `Ctrl+D` | Duplicate the selected object |
| `Ctrl+P` | Preview and print the label |
| `F5` | Refresh the printers |
| `F9` | Show or hide the properties |
| `Ctrl++`, `Ctrl+-` | Zoom in or out |
| `Ctrl+0` | Fit the label to the window |
| `F10` | Open the main menu |
| `Ctrl+W` | Close the window |
| `Ctrl+Q` | Quit |

## Languages

The application follows the language of the desktop. It is available in English
and French, and stays in English for other languages. There is no setting for it.

## Label files

A label is saved in a `.ptlabel` file. Its images are inside the file, so the
label stays complete when the file moves to another computer. The title shows a
dot while the label has changes to save, and you are asked before they are lost.
A file saved by a newer version is refused: update P-Touch Manager to open it.

## Barcodes and QR codes

A code is a QR Code or a Data Matrix, or a Code 128, Code 39, Code 93, EAN-13,
EAN-8, UPC-A, ITF or Codabar barcode. Its type and content are in the
properties, with the blank zone around the code, the text under the bars, the error correction of a QR code, the
check digit of Code 39 and the bars above and below ITF. A code always has a
white background, and a QR Code or a Data Matrix stays square. The blank zone is
kept unless you turn it off: the code is then larger in the same box, but may be
harder to scan.

A code grows by whole printer dots, so it does not always fill its box. You are
told when the content does not suit the type, or when the code does not fit in its
box: printing waits until then. You are warned when a code
may be too small to be scanned, or is turned by other than a quarter turn. Scan a
printed label before making many.

## Tables

A new table has two rows and three columns. Click it to select it, then click a
cell to choose it, or double-click a cell to type its text. `Tab` and
`Shift+Tab` type in the next or previous cell. Drag a line between two cells to
share their size differently.

The properties hold the font, style and alignment of the whole table and the
thickness of its border and inner lines, zero drawing none. For the chosen cell,
they set the width of its column and the height of its row, insert or delete
rows and columns, and merge or split cells. All the texts have one size, the
largest with which each fits its cell, unless you set it.

## Label length

A new label follows its content: it holds it with the margins at both ends,
from 4.4 mm to 1000 mm, and the content moves to stay between them. A text grows
along the tape as you type, its letters keeping their size. A frame that follows
the label surrounds the content. The length is recomputed at the end of a drag,
and an empty label keeps its length. Turn off **Follow the Content** in the
properties of the label to choose a fixed length.

## Label canvas

Click an object to select it, drag it to move it, and drag a handle to resize it.
An image keeps its proportions, and holding `Shift` keeps those of any object. A
line has a handle at each end: dragging one changes its length and its angle. A
shape without a fill is selected by its outline, so that what it surrounds stays
reachable.

A frame has 14 styles, and keeps its thickness and corners when resized. A new one
surrounds the label inside its margins and follows it as the label changes, until
you move, resize or rotate it. Double-click a text to type it on the label: `Esc`, `Ctrl+Enter` or a click
elsewhere ends the typing. Double-click a code to edit its content, and
right-click an object to duplicate, delete or reorder it. The properties show the
settings of the selected object, or those of the label when nothing is selected.
`Ctrl` with the mouse wheel zooms around the pointer. With the canvas focused:

| Key | Action |
| --- | --- |
| `Tab`, `Shift+Tab` | Select the next or previous object |
| Arrows | Move the selected object by 1 mm |
| `Shift` + arrows | Move it by 0.1 mm |
| `Alt` + arrows | Resize it by 1 mm |
| `Enter` | Type the selected text or cell, or edit the content of a code |
| `Menu`, `Shift+F10` | Open the menu of the selected object |
| `Escape` | Deselect |

## Printing

**Print** shows the dots that are sent to the printer, across the whole width of
the tape, with the unprinted band along both edges in grey. A vertical label is
shown turned, as it comes out of the printer. The tape in the printer must be as
wide as the label.

The same window sets the job:

- **Copies**, from 1 to 99.
- **Cut Between Copies**: half cut (through the label, not its backing), full
  cut, no cut (one strip), or never cut. The choices depend on the model and the
  tape.
- **Mirror**, for a clear tape read from the other side.
- **High Resolution**, 180 × 360 dpi, on a PT-E560BT with laminated tape.

The choices are kept until the application closes, except the copies.

On the PT-E560BT, the printer adds 2 mm before and after the dots it receives.
The blank ends of a label make up for them. A label with an object within 2 mm of
an end comes out 2 mm longer for that end.

Printing has not been tested on all models. The manual test for the PT-E560BT is
in [docs/printing-test.md](docs/printing-test.md).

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
