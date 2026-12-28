# Design, slice and print: the GcodeCraft manual

This manual takes you from an empty plate to a finished print. It covers the **Design** tab
in detail, then slicing in **Prepare** and **Preview**, then printing from **Device**.

All lengths are in millimetres. The screenshots and print times come from the Creality
Ender-3 V3 KE preset (220 x 220 x 240 mm plate) with PLA and the Standard (0.20 mm) quality.
Yours will differ with another printer or filament.

## Contents

1. [Quick tour](#1-quick-tour)
2. [The basics you use every time](#2-the-basics-you-use-every-time)
3. [Example 1: a mounting plate with four screw holes](#3-example-1-a-mounting-plate-with-four-screw-holes)
4. [Example 2: a pen tray with a divider](#4-example-2-a-pen-tray-with-a-divider)
5. [Example 3: a phone stand from a sketch](#5-example-3-a-phone-stand-from-a-sketch)
6. [Example 4: a knob, by turning a sketch](#6-example-4-a-knob-by-turning-a-sketch)
7. [Example 5: a box with a snap lid and a label](#7-example-5-a-box-with-a-snap-lid-and-a-label)
8. [Example 6: a desk tray, drawn with the mouse](#8-example-6-a-desk-tray-drawn-with-the-mouse)
9. [Example 7: a picture and a pattern](#9-example-7-a-picture-and-a-pattern)
10. [More tools worth knowing](#10-more-tools-worth-knowing)
11. [Check the design before you print](#11-check-the-design-before-you-print)
12. [Slice it](#12-slice-it)
13. [Example 8: a part that needs support](#13-example-8-a-part-that-needs-support)
14. [Print it](#14-print-it)
15. [Save and export](#15-save-and-export)
16. [Which settings to change, and when](#16-which-settings-to-change-and-when)
17. [Troubleshooting](#17-troubleshooting)
18. [Keys and mouse](#18-keys-and-mouse)

---

## 1. Quick tour

Start the program with the Design tab open:

```bash
cargo run --release -- --design
```

Or start it normally and click **Design** at the top.

![The empty Design tab](images/01-design-tab.png)

The four tabs at the top are the four stages of a print:

| Tab | What you do there |
| --- | --- |
| **Design** | Build the part |
| **Prepare** | Choose printer, filament and print settings |
| **Preview** | Look through the sliced layers, see time and filament |
| **Device** | Connect to the printer, send the print, watch it |

In the Design tab:

- **Left:** the tools. The small letter on each one is its key.
- **Middle:** the plate. The red, green and blue arrows are X (left to right), Y (front to
  back) and Z (up).
- **Top right of the view:** **Top**, **Front** and **Home** put the view back in a known
  place.
- **Right:** the cards. Scroll the panel to reach them all.
- **Bottom left of the view:** where the mouse is on the plate.
- **Bottom right of the view:** **Slice plate** and **Send to Prepare**.

The cards, from top to bottom:

| Card | What it is for |
| --- | --- |
| Objects | Everything on the plate. Click to select; the eye hides, the padlock locks |
| Properties | Name, position, size, rotation, colour and actions for what is selected |
| Shapes | Nine basic shapes, and **Image**, which brings in a picture |
| Parts | Ready-made adjustable parts: flat shapes, screws, boxes, gears, text and more |
| My shapes | Shapes you saved for later |
| Print check | Finds problems before you slice, and shows volume and weight |
| Workplane, Guides, Notes | Work on a face, line things up, leave reminders |
| View, Export | Units and detail; save as STL, 3MF, STEP and others |

Some tools add a card of their own, such as **Edges and faces**, **Draw** or **Sketch**.

## 2. The basics you use every time

### Move the view

| To | Do this |
| --- | --- |
| Turn the view | Drag an empty part of the view |
| Slide the view | Drag with the right mouse button |
| Zoom | Scroll, or press `+` and `-` |
| See every shape | Press `Ctrl+K` and choose **Fit to shapes** |
| Start again | Click **Home** |

### Find anything by name

Press `Ctrl+K`, type a few letters, press `Enter`. This works for shapes, parts, tools and
commands.

![The command search showing results for "lid"](images/02-command-search.png)

The star keeps a command beside the menus. Click a command's keys to change them.

### Type exact numbers

Dragging is quick, but typing is exact. Click a number on the **Properties** card, type a
new one and press `Enter`.

- **Position** is measured from the front left corner of the plate. The middle of a
  220 x 220 plate is X 110, Y 110.
- **Position**, **Size** and **Rotate** each have a box for X, Y and Z. This manual writes the
  **X** box in the **Size** row as **Size X**.
- **Lock X to Y** keeps the proportions while you type a size.
- **Position of** chooses which point those numbers describe: the **Middle** of the shape,
  or its **Left, front, bottom** corner.
- **Size Z** grows upwards. The underside stays where it is.

### Add, cut, join

Nearly every part is made with three ideas:

1. **Add** shapes.
2. Mark a shape as a **hole** with `H`. It now cuts instead of adding.
3. Select the shapes and **group** them with `G`. The holes are cut out.

A hole cuts nothing until it is in a group with a solid shape.

To select several shapes, hold `Ctrl` or `Shift` and click them, in the view or on the
Objects card.

### Undo

`Ctrl+Z` undoes and `Ctrl+Y` redoes. `Ctrl+H` looks back at earlier states of the design.

---

## 3. Example 1: a mounting plate with four screw holes

**You will make:** an 80 x 50 x 5 mm plate with rounded corners and four 4.5 mm holes, which
M4 screws pass through.

**You will learn:** typing sizes, rounding edges, holes, repeating, grouping, measuring.

### Make the plate

1. Click **Box** on the Shapes card.
2. On the Properties card set **Name** to `Plate`, **Size X** `80`, **Size Y** `50`,
   **Size Z** `5`.

![An 80 x 50 x 5 mm box with its properties](images/03-plate-box.png)

### Round the four corners

1. Press `E` for the Edges tool.
2. Turn the view until one corner points towards you. Move the mouse over its short upright
   edge. The edge turns white when it is about to be picked.

   ![The upright corner edge, lit white under the mouse](images/04-pick-corner.png)

3. Click it. Then turn the view to the next corner and click that edge too, until the card
   says **4 edges picked**.
4. On the Edges and faces card set the number beside **Fillet** to `8`, then click
   **Fillet**.

![The plate with 8 mm rounded corners](images/05-plate-rounded.png)

> **The edge will not light up?** Turn the view so that you see the faces on both sides of
> it, and try again. An edge behind the shape cannot be picked.

The rounding is now listed on the Properties card. You can change its size there, or remove
it, at any time.

### Make one screw hole

1. Press `M` to go back to the Move tool.
2. Press `Ctrl+K`, type `cylinder`, press `Enter`.
3. Set **Name** `Screw hole`, **Size X** `4.5`, **Size Z** `10`, **Position X** `78`,
   **Position Y** `93`, **Position Z** `2.5`. Size Y follows Size X.
4. Press `H`. The cylinder becomes a hole.

![A cylinder marked as a hole near one corner](images/06-screw-hole.png)

The hole is 10 mm tall in a 5 mm plate on purpose. A hole should stick out on both sides, so
it cuts cleanly through.

### Repeat it four times

1. With the hole selected, click **grid** beside **Repeat in a**.
2. Set **Copies across** `2`, **Copies back** `2`, **Step X** `64`, **Step Y** `34`.

![Four holes in a 2 by 2 grid](images/07-hole-grid.png)

The first hole stays where you put it, and the others follow. Changing a step later moves
them all.

### Cut the holes

1. Hold `Ctrl` and click **Plate** on the Objects card, so both are selected.
2. Press `G`.
3. Name the group `Mounting plate`.

![The finished mounting plate](images/08-mounting-plate.png)

The parts inside a group stay listed under it. To change one of them, press `Ctrl+Shift+G` to
ungroup, change it, then select them all and press `G` again.

### Measure it

Press `T` and click two points. The distance shows in the view and on the Measure card. Here
the tape goes from the edge of one hole to the edge of the next.

![Measuring between two holes](images/09-measure.png)

The card also has a **Square** and a **Protractor**. Hold `Alt` to measure from any place
instead of a corner or edge.

**Slices to:** 25 layers, about 45 min, 12 g.

### Try it yourself

- Ungroup the plate, then set the hole's Size X to `3.4` for M3 screws.
- To sink the screw heads, add a second, wider hole at the top of each one, or look under
  **Parts > Holes for bought parts**.
- Give the top edge a small **Chamfer** of 1 mm.

---

## 4. Example 2: a pen tray with a divider

**You will make:** a 120 x 60 x 30 mm open tray with 2 mm walls and one divider.

**You will learn:** hollowing a solid, and joining shapes.

1. Add a **Box**. Name it `Tray`, size `120` x `60` x `30`.
2. Press `E` and pick the four upright corner edges, as in example 1.
3. Set **Fillet** to `10` and click **Fillet**.
4. Click the top face. The card says **1 face picked**.

   ![The top face picked, ready to be left open](images/11-tray-open-face.png)

5. Leave **Hollow** at `2.0 mm` and click **Hollow**. The inside is emptied, and the face you
   picked is left open.

   ![The hollow tray](images/12-tray-hollow.png)

   > Round the corners **before** you hollow. The inside then follows the rounding and the
   > wall is equally thick all the way round.

6. Press `M`, add another **Box** and name it `Divider`. Set size `2` x `58` x `26` and
   position X `130`, Y `110`, Z `14`.

   ![The divider in place](images/13-tray-divider.png)

7. `Ctrl`-click **Tray** on the Objects card, press `G`, and name the group `Pen tray`.

   ![The finished pen tray](images/14-pen-tray.png)

**Why those divider numbers?** The space inside is 56 mm deep. The divider is 58 mm, so it
goes 1 mm into the wall at each end, and it also goes 1 mm into the floor. A small overlap is
the safe way to make sure that two shapes become one.

![The pen tray in Preview, cut at layer 85](images/33-preview-tray.png)

**Slices to:** 150 layers, about 3 h 7 min, 38 g.

### Try it yourself

- Ungroup the tray first with `Ctrl+Shift+G`, and group it again afterwards.
- Change the hollow's thickness on the Properties card of `Tray` to `1.2` for a lighter tray.
- Repeat the divider in a **line** to make more compartments.

---

## 5. Example 3: a phone stand from a sketch

**You will make:** a stand with an 80 mm base, a leaning back and a lip that holds the phone.

**You will learn:** drawing an outline with exact lengths and angles, and pulling it up into
a solid.

Use a sketch when the part is really one outline with a thickness.

### Draw the outline

1. Press `K` for the Sketch tool. The **Line** pen is ready.
2. Click **Look straight at it** on the Sketch card, so you see the drawing from above.
3. Type each row below and press `Enter` after it. The first is a point (X, Y). The rest are
   a length and an angle.

   | Type | What it draws |
   | --- | --- |
   | `0,0` | The starting point |
   | `80,0` | The base, 80 mm to the right |
   | `12,90` | The front of the lip, 12 mm up |
   | `5,180` | The top of the lip |
   | `7,270` | The back of the lip, down to the base |
   | `20,180` | The shelf the phone stands on |
   | `70,110` | The leaning back |
   | `5,200` | The top of the back |
   | `68.18,290` | The rear of the back, down to the base |
   | `49.68,180` | The top of the base, back to the left |

   ![Typing a length and an angle while drawing](images/15-sketch-typing.png)

4. Click the starting point to close the outline. The card now says **It has 1 closed area
   with 0 holes**.

   ![The closed outline](images/16-sketch-closed.png)

Angles go anticlockwise: 0 is right, 90 is up, 180 is left, 270 is down.

### Make it solid

1. Set the number beside **Extrude** to `70`.
2. Click **Extrude**.
3. Name it `Phone stand` and set Position X `110` and Y `110` to centre it on the plate.

![The phone stand](images/17-phone-stand.png)

**Leave it lying on its side.** Every layer is then the same outline, so it needs no support,
and the layers run along the back instead of across it. That makes it much harder to snap.

To change the shape later, click **Edit sketch** on the Properties card.

![The phone stand in Preview](images/31-preview-stand.png)

**Slices to:** 350 layers, about 2 h 57 min, 36 g.

### Other pens

**Arc**, **Rectangle**, **Circle**, **Polygon** and **Curve** draw what they say. **Trim**
cuts a line back to where it crosses another. **Pick** selects and moves what you have
drawn. The hint by the mouse says what to type next. **Add a file...** brings in an SVG or
DXF drawing, or traces a PNG or JPEG picture.

**Hatch** fills a closed outline with parallel lines. See
[example 7](#9-example-7-a-picture-and-a-pattern).

---

## 6. Example 4: a knob, by turning a sketch

**You will make:** a 30 mm knob with a 12 mm stem.

**You will learn:** revolving half an outline around an axis. Use this for anything round:
knobs, feet, vases, wheels.

1. Press `K`, then click **Look straight at it**.
2. Type these, with `Enter` after each: `0,0`, `15,0`, `8,90`, `9,180`, `12,90`, `6,180`.
3. Click the starting point to close the outline. This is half of the knob, seen from the
   side.

   ![Half of the knob's outline](images/18-knob-sketch.png)

4. On the **Revolve** row leave `360°` about **Y**, then click **Revolve**.
5. The knob is lying down. Set **Rotate X** to `90` to stand it up.
6. Set **Position Z** to `10`, half its height, so that it stands on the plate.

![The finished knob](images/19-knob.png)

Keep the whole outline on one side of the axis it turns about.

![The knob in Preview](images/54-preview-knob.png)

**Slices to:** 100 layers, about 27 min, 4 g.

---

## 7. Example 5: a box with a snap lid and a label

**You will make:** a box with 60 x 40 x 30 mm inside, a lid that snaps on, and raised letters
on the front.

**You will learn:** ready-made parts, workplanes and text.

### Add the box and lid

1. Press `Ctrl+K`, type `box for a lid`, press `Enter`.
2. Press `Ctrl+K`, type `lid`, press `Enter`.
3. They start in the same place. Select the lid and set **Position Y** `75`. Select the box
   and set **Position Y** `130`. Name them `Lid` and `Box`.

![The box and its lid, side by side](images/20-box-and-lid.png)

Further down the Properties card are the part's own sizes: inner length, width and height,
corners, wall, floor and the kind of lid (**Plain**, **Snap**, **Latch** or **Gasket**).

> The box and the lid are separate parts. If you change the inner length, width, corners,
> wall or lid kind of one, change the other to match.

The lid's **Gap** starts at 0.15 mm. If your printed lid is too tight, raise it by 0.05 at a
time. If it is loose, lower it.

### Put a label on the front

1. Press `W` and click the front of the box. An orange grid appears on it. New shapes now
   go on that face.

   ![A workplane on the front of the box](images/21-workplane.png)

2. Press `Ctrl+K`, type `text`, press `Enter`.
3. On the Properties card set **Text** to `SCREWS` and **Thickness** to `1`.

   ![The text on the box](images/22-text.png)

4. `Ctrl`-click **Box** on the Objects card and press `G`. Name the group `Screw box`.

![The labelled box and its lid](images/23-screw-box.png)

To go back to working on the plate, click **Plate** on the Workplane card.

![The box and lid in Preview](images/32-preview-box.png)

**Slices to:** 158 layers, about 2 h 10 min, 27 g for both.

### Try it yourself

- For sunken letters, press `H` on the text and move it into the wall before grouping.
  Keep them shallower than the 2.4 mm wall.
- Look through the other **Parts** families: screws and threads, holes for magnets and heat-set
  inserts, hinges, gears, fan plates, springs and vases.

---

## 8. Example 6: a desk tray, drawn with the mouse

**You will make:** a 100 x 60 x 8 mm tray with a round pocket for coins and a square one for
keys.

**You will learn:** the Draw tool, which is the quickest way to make flat shapes and pockets.

### Draw the base

1. Press `D` for the Draw tool. On the Draw card choose **Rectangle** and **Solid**, and set
   **Height** to `8`.
2. Drag a rectangle on the plate. Any size will do.
3. On the Properties card set **Name** `Desk tray`, **Position X** `110`, **Position Y**
   `110`, **Size X** `100`, **Size Y** `60` and **Corner radius** `10`.

![The base, with the Draw card above its properties](images/39-draw-base.png)

### Draw the pockets

1. On the Draw card choose **Circle** and **Pocket**, and set **Height** to `5`.
2. Drag across the left half of the base until the label says `40.00 mm across`.

   ![Dragging out a round pocket](images/40-draw-pocket.png)

3. Let go. The pocket is cut at once, and the line at the bottom says *Circle cut out of Desk
   tray*.
4. Choose **Rectangle** and drag a pocket about 40 x 48 mm on the right half.
5. Press `M` to go back to the Move tool.

![The finished desk tray](images/41-desk-tray.png)

The pockets are 5 mm deep in an 8 mm base, so a 3 mm floor is left. If a pocket lands in the
wrong place, press `Ctrl+Z` and draw it again.

> A pocket is cut at once only when it is drawn over exactly one solid. Otherwise it stays a
> hole that cuts nothing until you select it and a solid and press `G`.

![The desk tray in Preview, cut at layer 29](images/42-preview-desk-tray.png)

**Slices to:** 40 layers, about 1 h 16 min, 20 g.

### More about drawing

- The Draw tool also makes an **Ellipse**, **Line**, **Triangle** and **Polygon**.
- Hold `Shift` for equal sides, or for a line in 45 degree steps. Hold `Alt` to leave the grid.
- The same shapes are under **Parts > Flat shapes**, for typing instead of dragging.
- **Offset** makes the outline larger or smaller. With **Keep original**, only the wall between
  the two outlines is left.
- With a workplane on a face, you draw on that face.

---

## 9. Example 7: a picture and a pattern

**You will make:** a round plaque from a picture, and a coaster with a ribbed top.

**You will learn:** reliefs, clipping one shape with another, and hatching.

### Turn a picture into a relief

You need a PNG or JPEG file. Simple pictures with strong light and dark work best. This one
was used here:

![The picture: dark hills under a light sky](images/55-picture.png)

1. Click **Image** on the Shapes card and choose your file. The **Add a picture** window opens.

   ![The window that asks what to make of a picture](images/56-add-picture.png)

2. Leave **Make a relief** chosen. Set the **Width** and the two heights, or keep them as they
   are. The depth follows from the picture.
3. Click **Place it**. The picture now follows the mouse over the plate.

   ![The picture following the mouse](images/57-place-picture.png)

4. Click where it should go, or press `Enter` to put it in the middle. `Esc` leaves it out, and
   holding `Alt` leaves out the grid.

The relief is thick where the picture is dark and thin where it is light. It is selected, so
its settings are on the Properties card:

![The relief and its settings](images/43-relief.png)

| Setting | What it does |
| --- | --- |
| Minimum height | The thickness of the lightest places. Starts at 0.8 mm |
| Maximum height | The thickness of the darkest places. Starts at 3 mm |
| Invert | Makes the light places high instead |
| Resolution | How fine the detail is |
| Dithering | **None** gives smooth heights. The others use only two heights, in dots |

If the program warns that the dots are smaller than the nozzle, lower the resolution.

Other ways to bring in a picture:

- **Open model** at the top right, or dropping the file on the window, opens the same **Add a
  picture** window. Several files are asked about one after the other.
- With a workplane on a face, the relief goes on that face.
- **Trace in a sketch** in that window puts the picture under a sketch instead. Draw over it, or
  click **Trace** on the Sketch card. While the Sketch tool is in use, a picture that you open
  or drop goes straight under the sketch.

### Make it round

1. Press `Ctrl+K`, type `circle`, press `Enter`. Set its **Diameter** to `60`.
2. `Ctrl`-click the relief on the Objects card, so both are selected.
3. Click **Intersect** on the Properties card. Only what is inside both shapes is left.
4. Name it `Round picture`.

![The relief, clipped to a circle](images/44-relief-round.png)

![The round picture in Preview](images/45-preview-relief.png)

**Slices to:** 13 layers, about 20 min, 5 g. The full picture takes 14 layers, 47 min and 13 g.

### Make a ribbed coaster

Start on an empty plate.

1. Press `Ctrl+K`, type `circle`, press `Enter`. Name it `Coaster`, and set **Diameter** `90`
   and **Height** `3`.
2. Press `W` and click the top of it. New sketches now go there.
3. Press `K` and choose **Circle**. Type `0,0` and `Enter` for the middle, then `40` and
   `Enter` for the radius.

   ![The circle to be hatched, and the Hatch row on the Sketch card](images/46-hatch-sketch.png)

4. Click **Hatch**. The circle is filled with raised lines, 0.6 mm high, 0.8 mm wide and
   1.6 mm apart.
5. `Ctrl`-click **Coaster** on the Objects card and press `G`.

![The finished coaster](images/47-coaster.png)

![The coaster in Preview](images/48-preview-coaster.png)

**Slices to:** 18 layers, about 1 h 5 min, 15 g.

You can change the height, width, spacing and direction of the lines on the Properties card
before you group. To cut grooves instead, press `H` on the hatch **and** make its height
negative, such as `-0.6`, so that the lines go down into the coaster.

---

## 10. More tools worth knowing

### Give one shape its own print settings

1. Select the shape. On the Properties card untick **Use plate settings**, beside **Print**.
2. Click **Add a setting...**, choose one such as **Walls**, and type its value.

![A box with five walls of its own](images/49-print-settings.png)

The setting goes with the shape to Prepare, and wins over a value set there for the same
thing. Use it to make only the part that carries the load stronger. A group uses the settings
of the group, not those of the shapes in it.

### Change several shapes at once

Select them all. The Properties card then moves, turns and colours them together, and shows
the measurements they share. `---` means that they differ; type a number there to make them
the same.

![Three rectangles given the same height](images/50-several-shapes.png)

The **Align** buttons on the same card line them up with the shape that you selected first.
These keys do the same:

| Line up | Key | | Line up | Key |
| --- | --- | --- | --- | --- |
| Left sides | `Alt+L` | | Backs | `Alt+T` |
| Middles, left to right | `Alt+C` | | Middles, front to back | `Alt+V` |
| Right sides | `Alt+R` | | Fronts | `Alt+O` |

**Bundle** (`Ctrl+G`) keeps shapes together without joining them.

### Copy, turn and convert with the right mouse button

Right-click a shape for this menu:

![The right-click menu with its Turn list](images/51-right-click.png)

- **Cut**, **Copy** and **Paste** also work from one plate or project to another. From the menu,
  the copy lands where you clicked.
- **Turn** turns by 45, 90 or 180 degrees.
- **Outline to sketch** makes a sketch of the shape seen from above. Use it to change an
  outline, or to pull it up again with another height.
- **To rectangle** puts one flat rectangle in place of what is selected.

### Text in your own fonts

![Text on two lines](images/52-text-lines.png)

- Press `Shift+Enter` in the **Text** box to start a new line.
- **Installed font** lists the fonts on your computer. **Bold** and **Italic** are below it.
- **Thicker by** makes thin letters wider, so that they print better.

A font that is missing on another computer is replaced by a built-in one, with a warning.

### Parts for machines

![A sprocket, a timing pulley, an L-bracket and a U-bracket](images/53-new-parts.png)

The **Parts** card also has sprockets for common roller chains, timing pulleys, L- and
U-brackets, and gears with a list of standard sizes. Choose the chain or size first, then the
number of teeth. The timing pulleys have simplified teeth, so test one with your belt first.

---

## 11. Check the design before you print

Scroll to the **Print check** card and click **Check**.

![Print check with nothing found](images/10-print-check-ok.png)

*Nothing found that would print badly* means you can go on. Otherwise you get a list, with
the height of each problem:

| Finding | What it means | What to do |
| --- | --- | --- |
| Not a closed shape | The surface has gaps | Repair or rebuild that shape |
| Outside the plate | It will not fit | Move it, make it smaller or split it |
| Starts in the air | Nothing underneath it | Move it down, join it on, or use support |
| Little to stand on | It may come loose | Turn it over, or use a brim |
| Overhang | Too steep to print in the air | Turn the part, or use support |
| Thin wall | May be too thin to print | Make it thicker |

This bracket is upside down, so most of its flat plate hangs in the air:

![Print check reporting two overhangs](images/25-print-check-overhang.png)

Tick **Hatch overhangs** and look from below. The trouble spots are striped red:

![The overhang striped in red, seen from below](images/24-overhang-hatch.png)

The best fix is nearly always to **turn the part**. The right way up, this bracket goes from
2111 mm² of overhang to 9 mm², which is just the roof of its small side hole. Overhangs that
small print fine. If you cannot turn a part, use support, as in
[example 8](#13-example-8-a-part-that-needs-support).

To see whether two parts have room between them, select both and click **Clearance**. It
says how far apart they are, or that they touch or collide.

The weight on this card is for solid plastic. The real print is lighter, because it is
partly hollow inside.

---

## 12. Slice it

Slicing turns the shape into layers the printer can follow.

- **Slice plate** slices straight away with the current settings.
- **Send to Prepare** lets you look at the settings first. Use this one while you are
  learning.

You can send again after changing the design. The old copy is replaced, and the settings you
gave the object are kept. Hidden shapes are not sent.

> A change to the design reaches the print only when you send or slice it from the Design page.
> Until then, Prepare, Preview and Device warn that the design has changed.

> Shapes that are not grouped are sent one by one, and any that float are set down on the
> plate. Group shapes that belong together.

### Choose the settings

![The Prepare tab](images/28-prepare.png)

Go through these in order:

1. **Printer** (top left): choose your printer and its **nozzle diameter**. Wrong here
   means wrong everywhere.
2. **Filament** (right): choose what is loaded.
3. **Process**: choose a quality.
4. **Support** and **Adhesion**: only if the part needs them.
5. Click **Slice plate**.

| Filament | Nozzle | Plate | Good for |
| --- | --- | --- | --- |
| PLA | 210 °C | 60 °C | Most things indoors. Start here |
| PETG | 240 °C | 80 °C | Tougher, and copes with more heat |
| ABS | 250 °C | 100 °C | Heat and knocks. Needs an enclosure and fresh air |
| ASA | 250 °C | 100 °C | Like ABS, and better in sunlight |
| TPU | 225 °C | 50 °C | Bendy parts. Print it slowly |

These are the program's starting values. If the label on your spool says otherwise, follow
the label.

| Quality | Layer | Walls | Use it for |
| --- | --- | --- | --- |
| Fine | 0.12 mm | 3 | Small details and curved tops |
| Standard | 0.20 mm | 2 | Nearly everything |
| Draft | 0.28 mm | 3 | Quick tests of size and fit |

Settings under **Global** are for the whole plate. **Objects** gives one object its own.
**Advanced** shows more settings.
You can also set them on a shape in the Design tab, as in
[section 10](#10-more-tools-worth-knowing).

### Look at the result

The **Preview** tab opens when slicing is done.

![The sliced mounting plate](images/29-preview.png)

The right side shows the print time, filament, weight, cost and layer count. Each colour is
a kind of line, and you can untick the ones you want out of the way.

Drag the slider down to look inside, or step with the `Up` and `Down` keys:

![Layer 4 of the mounting plate](images/30-preview-layer.png)

Check three things before every print:

1. **The first layer.** Is every part on the plate?
2. **The holes.** Are they open all the way through?
3. **The middle.** Does anything start in the air with no support under it?

---

## 13. Example 8: a part that needs support

The program has a finished bracket you can practise with:

```bash
cargo run --release -- --design-fixture bracket
```

1. Set **Rotate X** to `180`. The bracket is now upside down, with its plate in the air.
2. Click **Send to Prepare**.
3. Tick **Enable support**.

   ![Support switched on in Prepare](images/26-prepare-support.png)

4. Click **Slice plate**.

![The bracket with its support in light blue](images/27-preview-support.png)

The support is light blue. You pull it off after printing. Compare the cost:

| | Time | Filament |
| --- | --- | --- |
| Upside down, no support (would fail) | 1 h 18 min | 13 g |
| Upside down, with support | 1 h 52 min | 33 g |

More than half of that plastic is thrown away. The right way up, this bracket needs no
support under its plate, so turn a part first and use support second.

**Overhang angle** decides how steep is too steep. **Style** chooses **Grid** or **Tree**. Tree
usually suits rounded shapes. **On build plate only** keeps support from standing on the part
itself.

---

## 14. Print it

> The screenshots here were made with a pretend printer that runs on the same computer. That
> is why its address is `127.0.0.1` and its camera shows a drawing. On your printer, the file
> name, temperatures and progress are the real ones.

Before any print: is the plate clean and empty, is the right filament loaded, and is there
enough of it?

### Over the network

1. Open the **Device** tab.

   ![The Device tab before connecting](images/34-device-connect.png)

2. Click **Find printers on Wi-Fi** and choose yours. If it is not found, type the address
   shown in the printer's own network menu and click **Connect**. PrusaLink and OctoPrint
   also need a **password or API key**.
3. When it is connected you see its camera, if it has one, its temperatures and what it is
   doing.

   ![A connected printer](images/35-device-connected.png)

4. Under **Send the sliced plate**, click **Print on this printer**.
5. Read the question, check the plate, and click **Send and print**.

   ![The question before a print starts](images/36-start-printing.png)

**Send print** in Prepare and Preview is a shortcut: it slices if needed and then asks the
same question.

This works with printers that run Klipper (Moonraker), PrusaLink, OctoPrint or Duet, and with
Creality printers on the network.

### While it prints

![A print in progress](images/37-printing.png)

- **Pause** and **Stop** are under the progress bar. A stopped print cannot be continued.
- Temperatures, fan and speed can be changed as it prints.
- Moving the print head by hand is locked until the print is done.

**Watch the first layer.** Most failed prints fail there. If the lines do not stick, stop,
clean the plate and try again.

### Over a USB cable

1. On the **Printer on a USB cable** card choose the **Protocol**, the port and the speed.
2. Click **Connect**, then send the plate as above.

The computer sends the print line by line, so keep it awake until the print is done.

### With an SD card or USB stick

1. Click **Export G-code** at the top right.
2. Save the file to the card.
3. Put the card in the printer and start the file from its own menu.

MakerBot-style printers that run Sailfish need X3G files instead. With one of those chosen in
Prepare, the button says **Export X3G**.

### When it is finished

1. Let the plate cool. Many parts come off by themselves.
2. Pull off any support.
3. Test the fit, change the number that was wrong and print again. This is normal: most
   parts that must fit something take two or three tries.

---

## 15. Save and export

`Ctrl+S` saves the project as a `.gcodecraft` file. Keep this one: the design in it stays
adjustable.

To use the part in other programs, scroll to the **Export** card at the bottom of the Design
panel.

![The Export card](images/38-export.png)

| Format | Use it for |
| --- | --- |
| STL, OBJ | Other slicers and sharing. Shape only |
| 3MF | Other slicers |
| STEP | Other CAD programs |
| Outline SVG, DXF | Laser cutters and drawing programs |
| View SVG, PNG | A picture of the design |
| Drawing PDF, SVG | A drawing on paper: A4, A3, Letter or Tabloid |

**Only what is selected** leaves the rest out.

To use a shape again in another design, select it and click **Save what is selected** on the
My shapes card.

---

## 16. Which settings to change, and when

| You want | Change this |
| --- | --- |
| A stronger part | More **walls** first (3 or 4), then more infill |
| A smoother curved top | **Fine** quality |
| A quicker print | **Draft** quality, or less infill |
| A part that stays on the plate | **Adhesion: Brim** |
| A lighter part | 10 to 15 % infill |

### Sizes that work

These are common rules of thumb for a 0.4 mm nozzle. Print a small test piece when the fit
matters.

| Feature | Good size |
| --- | --- |
| Thinnest wall | 0.8 mm, and 1.2 mm or more if it carries load |
| Hole for an M3, M4 or M5 screw to pass through | 3.4, 4.5 or 5.5 mm |
| Gap between parts that slide | 0.2 to 0.4 mm |
| Gap between parts that press together | 0.1 to 0.15 mm |
| Raised letters | 8 mm tall or more, 0.6 to 1 mm thick |
| Overhang without support | Up to about 45 to 50 degrees |

Printed holes often come out slightly small. If a screw will not go in, make the hole 0.2 mm
wider.

---

## 17. Troubleshooting

### In the Design tab

| Problem | Do this |
| --- | --- |
| An edge will not light up with the Edges tool | Turn the view so that you see the faces on both sides of it |
| *These edges can't be rounded by 8 mm* | Use a smaller radius, and check that you picked only the edges you meant. A 5 mm thick plate cannot have an 8 mm rounding on its bottom edge |
| The hole does not cut | Select the hole **and** the solid, then press `G` |
| A shape inside a group cannot be selected | Press `Ctrl+Shift+G` to ungroup, change it, then group again |
| A setting in Prepare does nothing for one shape | The shape has its own. Look at **Print** on its Properties card |
| *Select two or more shapes first* | Hold `Ctrl` and click the other shape |
| The sketch cannot be extruded | The outline is open. The card says where. Click the starting point to close it |
| A new shape lands on a face, not on the plate | Click **Plate** on the Workplane card |
| A picture that you drop goes under a sketch | The Sketch tool is in use. Press `M` first, or click **Image** on the Shapes card |
| The shape will not go exactly where you drag it | Hold `Alt` to turn off snapping, or type the position |
| You are lost in the view | Click **Home** |

### In the print

| Problem | Do this |
| --- | --- |
| The first layer does not stick | Clean the plate, add a brim, check the plate temperature |
| Corners lift | Add a brim. With ABS or ASA, use an enclosure |
| Strings between parts | Dry the filament, and try a slightly lower nozzle temperature |
| Parts do not fit together | Raise the gap by 0.05 to 0.1 mm |
| The part snaps between layers | Turn it so the force does not pull the layers apart |
| The printer is not found | Put both on the same network, and type the address |

---

## 18. Keys and mouse

| Tool | Key | | Action | Key |
| --- | --- | --- | --- | --- |
| Move | `M` | | Find a command | `Ctrl+K` |
| Scale | `S` | | Hole or solid | `H` |
| Rotate | `R` | | Group | `G` |
| Set down on a face | `F` | | Ungroup | `Ctrl+Shift+G` |
| Workplane | `W` | | Duplicate | `Ctrl+D` |
| Align faces | `A` | | Delete | `Delete` |
| Measure | `T` | | Undo, redo | `Ctrl+Z`, `Ctrl+Y` |
| Edges | `E` | | Look back | `Ctrl+H` |
| Draw | `D` | | Cut, copy, paste | `Ctrl+X`, `Ctrl+C`, `Ctrl+V` |
| Sketch | `K` | | Save | `Ctrl+S` |
| Paint | `P` | | Leave what you are doing | `Esc` |
| Bundle | `Ctrl+G` | | Zoom in, out | `+`, `-` |
| Align | `Alt+L`, `R`, `T`, `O`, `C`, `V` | | Less, more detail | `[`, `]` |

| With the mouse | Do this |
| --- | --- |
| Select several | `Ctrl`-click or `Shift`-click |
| Copy | `Alt`-drag a shape |
| Move without snapping | Hold `Alt` while dragging |
| Rotate freely, not in 15 degree steps | Hold `Ctrl` while turning |
| Focus on the design, presentation | `F11`, `F5` |
