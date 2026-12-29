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
- the distance from the start of the label to the text, the same as the **Left**
  value in the properties;
- any piece of blank tape that comes out before the label.

The printer adds 2 mm at each end of what it receives. Where an object is within
2 mm of an end, the label comes out 2 mm longer for that end.

## Print a vertical label

Set the orientation of the label to **Vertical**, then print again. Check that
the text reads from top to bottom when the start of the tape is at the top.

## Print settings

Use a short label, 25 mm long, to save tape. Print each line and check it.

- [ ] 3 copies, **Half cut**: three labels of 25 mm that hold together by the
      backing, cut off after the last. The window counts the copies.
- [ ] 3 copies, **Full cut**: three separate labels of 25 mm.
- [ ] 3 copies, **No cut, one strip**: one strip, cut after the last label. Write
      down the blank tape between two labels.
- [ ] 1 copy, **Never cut**: the label comes out and is not cut. Cut it off with
      the button of the printer or with scissors.
- [ ] 1 copy, **Mirror**: the text reads backwards.
- [ ] 1 copy, **High Resolution**: the label is 25 mm long, and its text is in the
      same place as in standard resolution.
- [ ] 2 copies, **High Resolution** and **Half cut**: two labels of 25 mm.

## Failures

For each case, no label comes out and the message says what to do.

- [ ] Remove the cassette, then open the preview: printing is not possible.
- [ ] Insert a cassette of another width: printing is not possible.
- [ ] Open the preview, unplug the printer, then look at the preview: **Print**
      is no longer available.
- [ ] Open the cover, then print.

This case can use tape: unplug the printer while it prints a long label. The
message asks to check what came out.
