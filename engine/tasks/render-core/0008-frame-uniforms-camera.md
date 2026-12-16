---
id: render-core-0008
layer: render-core
title: frame.uniforms carries inverse view-projection and pre_exposure
status: open
owner:
branch:
claimed_at:
depends: [render-core-0003, camera-optics-0002]
metric: none (contract)
---

## Goal

atmosphere-0004's sky passes had to bring their own uniform buffer because `frame.uniforms` lacks the inverse view-projection matrix and `pre_exposure`. ADR 0013 (accepted) makes camera-optics the owner of `pre_exposure`. Add both to `frame.uniforms` (pre_exposure written from camera-optics' published value), switch the atmosphere sky passes to it, and delete their private buffer.

## Acceptance

- Atmosphere sky gate test unchanged (8.50% luminance, 0.0080 u'v' within noise).
- No layer keeps a private copy of camera matrices or exposure (grep).
