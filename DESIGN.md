# Orbit desktop launcher

The first frame has one target. Earth rotates in black space. Leave the title,
controls and locations hidden until the user interacts. The edge is an 18 px
radius hairline, square when maximized. Hover the top 48 px to reveal a single
glass capsule with minimize, maximize and close. Drag the unused part of this
band to move the window. Drag a 6 px edge to resize. F11 toggles fullscreen.

## Location

Drag Earth or use the arrow keys. A click selects the geographic point under
the pointer. Enter selects the center. The camera moves the chosen point to
the center of the window. Keep the ring at 50% on both axes throughout.
Projecting it through two differently eased camera motions caused an outward
bounce near the limb. Drag again to place a different point under the ring.
Escape or a click in space returns to orbit. Respect reduced motion.

Only selection reveals the two translucent panels. At narrow portrait widths
they sit above and below the globe. Use the local system sans, tabular numbers,
a light edge and a soft highlight that follows the pointer. Leave the center
open. The left panel shows coordinates and bookmarks. The right panel sets
solar time and weather, opens launch settings and starts Walk or Fly. Approach
is a closer orbital view. The globe is a map, with illustrative clouds and
lighting. The simulation supplies its own atmospheric and surface data.

## Desktop integration

GTK 3 owns the window and player lifecycle. WebKitGTK 4.1 draws the globe
from local data and sends a limited set of commands to the launcher. The
session panel waits for the player's first frame before it enables live
controls. Use Stop world to finish a clip and return to the selection.
Closing the launcher during a live run minimizes it so the recording continues.

The app icon uses the same shader with a transparent background, centered
at 38° N, 99° W. Keep the limb inside the icon bounds. See the
[launcher notes](apps/stw/README.md#orbit-desktop-launcher) for setup.

## Menus and launch progress

Use the same glass listbox for saved views, weather, display, capture and live
time choices. Arrow keys move the highlight. Home and End jump to the ends.
Enter or Space commits. Escape dismisses the list before the enclosing dialog.
Labels and check marks distinguish the current choice from the highlighted one.
The time slider follows the light from sunrise through dusk.

When the player starts, frame the chosen hemisphere in a ten-stage orbit. The
arc follows the most recent startup event, with the final segment reserved for
the first presented frame. Some scenes skip stages. Never estimate a percentage
from elapsed time. The clock and a pulsing marker keep a slow stage legible.
Reduced motion keeps the arc and removes the pulse and easing.

Keep the globe still under a fixed selection. Schedule draws only for movement,
input, layout or resize. Redraw on the frame following a change of loading
layout as well. WebKitGTK can otherwise show the previous globe size under
the new progress arc.
