# Manual print test on a PT-E560BT

The automated tests use a simulated printer. Run this test on a real one after a
change to rendering, printing or the USB code.

## Before you start

- Connect a PT-E560BT over USB and turn it on.
- Insert a 12 mm laminated cassette.
- Install the udev rule, as described in the README.

Each print uses about 5 cm of tape, plus the tape the printer feeds before it.

## Print a horizontal label

1. Run `ptouch-manager` and create a label.
2. Add a text, and type a text that reads differently when mirrored, such as
   `Port 1`.
3. Add an image near one end of the label.
4. Press `Ctrl+P`. The preview shows the label, the printer and the tape.
5. Press **Print**.

Check on the printed label:

- [ ] The text is not mirrored or upside down.
- [ ] The text and the image are where the preview shows them.
- [ ] The label is cut once, after its end.
- [ ] The window shows that it is printing, then that the label is printed.

Measure and write down:

- the length of the printed label, expected 50 mm;
- the blank tape before the first position of the label;
- the blank tape after its end, expected at least 2 mm.

## Print a vertical label

Set the orientation of the label to **Vertical**, then print again. Check that
the text reads from top to bottom when the start of the tape is at the top.

## Failures

For each case, no label comes out and the message says what to do.

- [ ] Remove the cassette, then open the preview: printing is not possible.
- [ ] Insert a cassette of another width: printing is not possible.
- [ ] Open the preview, unplug the printer, then look at the preview: **Print**
      is no longer available.
- [ ] Open the cover, then print.

This case can use tape: unplug the printer while it prints a long label. The
message asks to check what came out.
