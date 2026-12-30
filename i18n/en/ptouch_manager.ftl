# P-Touch Manager. English, the fallback and the source of truth.

## document/code

shorten-the-content-or-lower-the-error = Shorten the content, or lower the error correction.
shorten-the-content = Shorten the content.
code-128-takes-unaccented-letters-digits-and = Code 128 takes unaccented letters, digits and punctuation.
code-39-takes-letters-digits-spaces-and = Code 39 takes letters, digits, spaces and - . $ / + %.
code-93-takes-letters-digits-spaces-and = Code 93 takes letters, digits, spaces and - . $ / + %.
ean-13-takes-12-digits-or-13 = EAN-13 takes 12 digits, or 13 with the right check digit.
ean-8-takes-7-digits-or-8 = EAN-8 takes 7 digits, or 8 with the right check digit.
upc-a-takes-11-digits-or-12 = UPC-A takes 11 digits, or 12 with the right check digit.
itf-takes-digits-only = ITF takes digits only.
codabar-takes-digits-and-between-a-b = Codabar takes digits and - $ : / . + between A, B, C or D.

## document/file

document-file-read = cannot read { $name }: { $source }
document-file-read-help = Check that the file still exists and that you can open it.
document-file-write = cannot save { $name }: { $source }
document-file-write-help = Check the free space and your rights on the folder, or save the label elsewhere.
document-file-format = { $name }: { $source }
the-file-is-larger-than-256-mb = the file is larger than 256 MB

## document/format

document-newer-format = the label was saved in format { $found }, newer than the format { $read } read here
document-newer-format-help = Update P-Touch Manager, then open the label again.
document-malformed = this is not a readable label: { $cause }
document-malformed-help = Check that the file is a label saved by P-Touch Manager and is complete.
document-duplicate-id = two objects of the label share the id { $cause }
document-duplicate-id-help = Give each object of the file its own id.

## document/load

document-image-too-large = { $name } is larger than 64 MB
document-image-too-large-help = Reduce the size of the image, then add it again.
document-image-format = { $name } is not a readable image
document-image-format-help = Choose a PNG, JPEG, SVG, BMP, GIF, TIFF or WebP file.

## document/render

document-render = the label could not be drawn: { $cause }
document-render-help = Check the images and fonts of the label, and enlarge very small objects.

## document/units

decimal-separator = .

## document/validate

document-label-size-width = the label width is { $value }
document-label-size-length = the label length is { $value }
width-by-height = { $width } by { $height }
width-wide = { $width } wide
document-label-size-help = Use a value above 0 mm and at most 1000 mm.
document-margins = the margins leave no room on the label
document-margins-help = Reduce the margins, or make the label larger. A margin cannot be negative.
document-tape-width = the label is designed for { $label } tape, and the tape is { $tape }
document-tape-width-help = Install a { $label } tape, or change the label width to { $tape }.
document-object-geometry = object { $id } has no usable size or position
document-object-geometry-help = Give it a width and a height above 0 mm, within 1000 mm of the label.
document-outside-label = object { $id } extends outside the label
document-outside-label-help = Move it or make it smaller, or make the label longer.
document-in-margins = object { $id } extends into the margins
document-in-margins-help = Move it or make it smaller, or reduce the margins.
document-unprintable = object { $id } extends beyond what the printer can print on this tape
document-unprintable-help = Keep it within the middle { $printable } of the tape, or use a wider tape.
document-font-size = the font size of object { $id } is out of range
document-font-size-help = Use a size from 0.1 to 512 points, or let the text fit its box.
document-invisible-shape = object { $id } has neither a usable outline nor a fill
document-invisible-shape-help = Give it an outline from 0 to 1000 mm thick, or a fill.
document-frame-size = the thickness or the corners of object { $id } are out of range
document-frame-size-help = Use a thickness from 0.05 to 20 mm and corners from 0.5 to 50 mm.
document-code-content = the content of object { $id } does not suit its type of code
document-code-fit = the code of object { $id } does not fit in its box
document-code-fit-help = Make it at least { $needed }, or shorten its content.
document-code-small = the code of object { $id } may be too small to be scanned
document-code-slanted = the code of object { $id } is slanted and may not be scanned
document-code-slanted-help = Turn it by a quarter turn: 0, 90, 180 or 270°.
document-table-grid = the cells of table { $id } do not make a grid
document-table-grid-help = Delete the table and add it again.
document-cell-room = the text of row { $row }, column { $column } of table { $id } has no room
document-cell-room-help = Enlarge the row or the column, or reduce the size of the text.
document-empty-image = object { $id } has no image
document-empty-image-help = Choose an image file again, or delete the object.

## editor/commands

text = Text

## editor/label

margin-top = Top
margin-right = Right
margin-bottom = Bottom
margin-left = Left

## error

error-start = cannot start P-Touch Manager: { $cause }
error-start-help = Check that a D-Bus session is running, or start without a file.

## printer/mod

usb-bus-bus-device-address = USB, bus { $bus }, device { $address }

## printer/problem

printer-access-denied = Access to the printer is denied
printer-access-denied-help = Install the udev rule 70-ptouch-manager.rules, shipped with the package, then reconnect the printer.
printer-busy = The printer is used by another application
printer-busy-help = Close the other application, then refresh.
printer-editor-lite = The printer is in Editor Lite mode
printer-editor-lite-help = Turn Editor Lite off on the printer.
printer-unsupported = This printer model is not supported (USB ID { $usb_id })
printer-unsupported-help = Report this USB ID to request support for the model.
printer-no-reply = The printer does not reply
printer-no-reply-help = Check that the printer is on and idle, then refresh.
printer-reported = The printer reports: { $message }
printer-reported-help = Fix the problem on the printer, then refresh.
printer-disconnected = The printer is disconnected
printer-disconnected-help = Reconnect the printer.
printer-no-tape = No tape cassette is installed
printer-no-tape-help = Insert a tape cassette and close the cover.
printer-wrong-tape = The printer holds a { $installed_mm } mm tape, and the label is for { $label_mm } mm tape
printer-wrong-tape-help = Install the tape of the label, or change the tape width of the label.
printer-tape-settings = The tape in the printer does not allow the chosen settings
printer-tape-settings-help = Open the preview again and choose what this tape allows.
printer-interrupted = Printing failed: { $message }
printer-interrupted-help = Check what came out of the printer before printing again.
printer-unconfirmed = The label was sent, but the printer did not confirm that it printed
printer-unconfirmed-help = Check the printer before printing again: the label may already be out.
printer-usb = USB communication failed: { $message }
printer-usb-help = Reconnect the printer, then refresh.
access-denied = Access denied
in-use = In use
editor-lite-mode = Editor Lite mode
not-supported = Not supported
no-reply = No reply
printer-error = Printer error
disconnected = Disconnected
no-tape = No tape
other-tape = Other tape
printing-failed = Printing failed
unconfirmed = Unconfirmed
usb-error = USB error

## printer/state

available = Available
reading-status = Reading status…
ready = Ready
printing-copy-of-copies = Printing { $copy } of { $copies }…
printing = Printing…

## ui/canvas

label-canvas = Label canvas
duplicate-mnemonic = _Duplicate
delete-mnemonic = Dele_te
bring-to-front-mnemonic = Bring to _Front
send-to-back-mnemonic = Send to _Back
no-label = No label
label-of-width-by-length-nothing-selected = Label of { $width } by { $length }, nothing selected
object-selected-width-by-height = { $object } selected, { $width } by { $height }
cannot-be-drawn = ⚠ Cannot be drawn
image = Image
line = Line
frame = Frame
table = Table
rectangle = Rectangle
ellipse = Ellipse
triangle = Triangle

## ui/files

save-changes = Save Changes?
the-changes-to-this-label-are-lost = The changes to this label are lost if you do not save them.
cancel-mnemonic = _Cancel
discard-mnemonic = _Discard
save-mnemonic = _Save
cannot-open-label = Cannot Open Label
saving-failed = Saving Failed
replace-file = Replace File?
name-already-exists = { $name } already exists.
replace-mnemonic = _Replace
the-file-is-not-on-this-computer = The file is not on this computer. Copy it here, or choose another folder.
close-mnemonic = _Close
the-task-that-writes-the-file-stopped = the task that writes the file stopped
open-label = Open Label
save-label = Save Label
file-name-label = label
labels = Labels
all-files = All Files

## ui/in_place

text-on-the-label = Text on the label

## ui/inspector/code

type = Type
content = Content
blank-zone = Blank Zone
helps-scanners-but-makes-the-code-smaller = Helps scanners, but makes the code smaller
text-under-the-bars = Text Under the Bars
check-digit = Check Digit
bars-above-and-below = Bars Above and Below
error-correction = Error Correction
error-correction-low = Low
error-correction-medium = Medium
error-correction-quartile = Quartile
error-correction-high = High
two-dimensional-code = Two-Dimensional Code
barcode = Barcode
qr-code = QR Code
itf-2-of-5 = ITF (2 of 5)

## ui/inspector/frame

style = Style
thickness-mm = Thickness (mm)
corners-mm = Corners (mm)
background = Background
background-none = None
background-white = White
follow-the-label = Follow the Label
stay-inside-the-margins-as-the-label = Stay inside the margins as the label changes
simple = Simple
double = Double
thick-and-thin = Thick and Thin
rounded = Rounded
chamfered = Chamfered
notched = Notched
brackets = Brackets
stitched = Stitched
corner-stars = Corner Stars
corner-diamonds = Corner Diamonds
corner-scrolls = Corner Scrolls
pearl-border = Pearl Border
scalloped = Scalloped
badge = Badge

## ui/inspector/geometry

duplicate = Duplicate
delete = Delete
position-and-size = Position and Size
left-mm = Left (mm)
top-mm = Top (mm)
width-mm = Width (mm)
height-mm = Height (mm)
rotation = Rotation (°)
length-mm = Length (mm)

## ui/inspector/image

the-image-keeps-its-proportions = The image keeps its proportions.
source = Source
replace-image-file-mnemonic = _Replace…

## ui/inspector/label

label = Label
tape-width = Tape Width
length-follows-content = Follow the Content
orientation = Orientation
orientation-horizontal = Horizontal
orientation-vertical = Vertical
margins-mm = Margins (mm)

## ui/inspector/printer

refresh-f5 = Refresh (F5)
refresh = Refresh
printer = Printer
no-printer-detected = No printer detected
connect-a-brother-p-touch-over-usb = Connect a Brother P-touch over USB and turn it on.
no-serial-number = No serial number
status = Status
tape = Tape
connection = Connection
width-mm-kind = { $width } mm, { $kind }
no-tape-reported = No tape reported
unknown = Unknown
not-connected = Not connected

## ui/inspector/problems

problems = Problems

## ui/inspector/stroke

pattern = Pattern
line-pattern-solid = Solid
line-pattern-dashed = Dashed
line-pattern-dotted = Dotted
fill = Fill
fill-none = None
fill-black = Black
fill-white = White
shape = Shape

## ui/inspector/table

font = Font
fit-to-cells = Fit to Cells
size-points = Size (points)
bold = Bold
italic = Italic
underline = Underline
alignment = Alignment
alignment-left = Left
alignment-center = Center
alignment-right = Right
border-mm = Border (mm)
inner-lines-mm = Inner Lines (mm)
cell = Cell
column-width-mm = Column Width (mm)
row-height-mm = Row Height (mm)
insert-row = Insert Row
insert-row-above-button = Above
insert-row-above = Insert Row Above
insert-row-below-button = Below
insert-row-below = Insert Row Below
insert-column = Insert Column
insert-column-left-button = Left
insert-column-on-the-left = Insert Column on the Left
insert-column-right-button = Right
insert-column-on-the-right = Insert Column on the Right
table-delete = Delete
delete-row-button = Row
delete-row = Delete Row
delete-column-button = Column
delete-column = Delete Column
merge = Merge
merge-right-button = Right
merge-with-the-cells-on-the-right = Merge with the Cells on the Right
merge-down-button = Down
merge-with-the-cells-below = Merge with the Cells Below
merge-split-button = Split
split-the-cell = Split the Cell
make-equal = Make Equal
equalize-rows-button = Rows
make-rows-equal = Make Rows Equal
equalize-columns-button = Columns
make-columns-equal = Make Columns Equal
row-row-column-column = Row { $row }, column { $column }
click-a-cell-to-change-it = Click a cell to change it.

## ui/inspector/text

font-default = Default
fit-to-box = Fit to Box

## ui/palette

add-text = Add Text
add-image = Add Image
add-line = Add Line
add-rectangle = Add Rectangle
add-ellipse = Add Ellipse
add-triangle = Add Triangle
add-frame = Add Frame
add-table = Add Table
add-barcode = Add Barcode
add-qr-code = Add QR Code

## ui/print/mod

preview-of-the-label = Preview of the label
print-mnemonic = _Print
print = Print
the-label-could-not-be-drawn = The label could not be drawn.
no-printer-is-selected-connect-one-over = No printer is selected. Connect one over USB, or choose it in the properties.
refresh-the-printers-f5 = Refresh the printers (F5).
reading-the-status-of-the-printer = Reading the status of the printer…
the-printer-is-printing = The printer is printing.
the-printer-is-disconnected-reconnect-it = The printer is disconnected. Reconnect it.
no-tape-cassette-is-installed-insert-one = No tape cassette is installed. Insert one.
this-printer-cannot-print-on-width-mm = This printer cannot print on { $width } mm tape. Install a TZe tape.
the-label-is-not-as-wide-as = The label is not as wide as any tape.
printer-tape-detail = { " " }· { $width } mm { $kind }
printer-label-width-length = { $printer } · label { $width } × { $length }

## ui/print/settings

copies = Copies
cut-between-copies = Cut Between Copies
mirror = Mirror
for-a-clear-tape-read-from-the = For a clear tape read from the other side
high-resolution = High Resolution
this-tape-cannot-be-half-cut = This tape cannot be half cut
needs-a-laminated-tape = Needs a laminated tape
half-cut = Half cut
full-cut = Full cut
no-cut-one-strip = No cut, one strip
never-cut = Never cut

## ui/printers

the-printer-task-crashed = the printer task crashed

## ui/window

properties-f9 = Properties (F9)
properties = Properties
printing-indicator = Printing
label-printed = Label printed
copies-label-printed =
    { $copies ->
        [one] { $copies } label printed
       *[other] { $copies } labels printed
    }
the-window-closes-when-the-label-is = The window closes when the label is printed
check-the-printer = Check the Printer
printing-failed-title = Printing Failed
confirmed-of-copies-copy-was-printed =
    { $copies ->
        [one] { $confirmed } of { $copies } copy was printed.
       *[other] { $confirmed } of { $copies } copies were printed.
    }
zoom-out = Zoom Out
fit-label = Fit Label
zoom-in = Zoom In
replace-image = Replace Image
images = Images
untitled-label = Untitled Label
no-printer = No printer
no-printer-selected = No printer selected
new-label-ctrl-n = New Label (Ctrl+N)
new-label = New Label
new-label-mnemonic = _New Label
open-mnemonic = _Open…
save-as-mnemonic = Save _As…
undo-mnemonic = _Undo
redo-mnemonic = Re_do
properties-mnemonic = _Properties
zoom-in-mnemonic = Zoom _In
zoom-out-mnemonic = Zoom _Out
fit-label-mnemonic = _Fit Label
refresh-printers-mnemonic = _Refresh Printers
about-p-touch-manager-mnemonic = _About P-Touch Manager
main-menu-f10 = Main Menu (F10)
main-menu = Main Menu
open-label-mnemonic = _Open Label…
no-label-open = No Label Open
create-a-label-or-open-one-you = Create a label, or open one you saved.
