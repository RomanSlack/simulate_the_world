# Wasatch desktop launcher

This guide covers the GTK launcher in `tools/wasatch-launcher`. It is a desktop control surface for exploring the simulation and recording clips. The first decision is whether to walk or fly. Once the world is running, the controls switch to managing the session.

## Direction

Quiet, precise, cinematic. A dark instrument panel takes its warmth from the winter light on the Wasatch. The signature is a wide strip of the real engine scene anchoring the window above the controls. Keep the mountain silhouette legible and use a charcoal fallback when the preview is missing.

## Type and palette

Lato carries the location and controls. Ubuntu Mono aligns changing numerical readouts. Use installed fonts with local fallbacks. GTK 3 uses named sRGB colors in `tools/wasatch.css`.

| Role | Value |
|---|---|
| Window | #121416 |
| Control surface | #202326 |
| Edge | #35393d |
| Text | #ecefed |
| Secondary | #a7afb5 |
| Primary action | #e6bb86 |

## Layout and interaction

Align the title, status, controls and footer to the same inset. Group compactly inside each row and use larger gaps between functions. Use a fine edge for separation, with no floating shadows or decorative cards. Let the normal 520 px window narrow to 360 px. Preserve a direct path to both launch modes. Keep optional settings and keyboard help out of the default reading path.

Use text labels and a visible keyboard focus indicator. Updating a choice from an engine event must never send a duplicate command. Loading, recording, failure and cancellation each need explicit wording. Keep the progress indicator for pending work. Avoid decorative animation.

## Implementation and audit, 2026-12-13

Use 32 px bold for the scene, 14 px for controls, 13 px for secondary labels and data, and 11 px tracked capitals for the product name. Use 20 px side insets, 6 to 10 px gaps and 4 px corner radii. Coral #ff998f marks failures, stopping and active recording. Controls use standard GTK arrows and check marks. The shortcuts popover uses a two-column key reference.

Checked idle and live layouts between 360 and 1280 px. No stacked card decoration, glow or decorative icons. Secondary text on raised surfaces measures 7.1:1 and the primary button 10.4:1. Only the launch action carries the full accent. The opening view is 386 px tall at 520 px wide.

### Live flight actions, 2026-12-13

The second row groups Creative (M), Guide (I) and Clouds (Z). Creative changes to Gravity while hovering. The guide temporarily takes the place of the diagnostic HUD so a pilot can check speed and terrain clearance over the scene.

### Valley rain, 2026-12-13

Launch settings offers Valley rain after the three existing starts. The running session takes its initial weather selection from the engine after the first frame. Selecting Rain in the winter scene keeps its snowpack. Starting in Valley rain opens autumn ground.
