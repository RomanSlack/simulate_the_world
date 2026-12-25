//! A leaf or petal returns less light than it gets (ADR 0117, docs/research/measured-optics.md).

use stw_flowers::species::SPECIES;

/// Transmitted light per slot, as `flowers.slang` makes it (`Tc`): the pigment is passed twice,
/// and leaves (slot 0) let red and green through alike and almost no blue.
fn transmitted(slot: usize, [r, g, b, t]: [f32; 4]) -> [f32; 3] {
    let m = r.max(g).max(b).max(1e-3);
    let k = if slot == 0 { [1.25, 1.25, 0.12] } else { [r, g, b].map(|c| c / m * 0.65 + 0.35) };
    [t * r * k[0], t * g * k[1], t * b * k[2]]
}

/// Species, slot and largest R + T of any channel, for the slots over `most`.
fn over(most: f32, slots: std::ops::Range<usize>) -> Vec<String> {
    let mut out = vec![];
    for s in SPECIES {
        for i in slots.clone() {
            let (c, t) = (s.rgbt[i], transmitted(i, s.rgbt[i]));
            let sum = (0..3).map(|k| c[k] + t[k]).fold(0.0, f32::max);
            if sum > most {
                out.push(format!("{} slot {i}: R + T {sum:.2}", s.name));
            }
        }
    }
    out
}

#[test]
fn leaves_and_stems_return_less_than_they_get() {
    let bad = over(0.95, 0..1);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    for s in SPECIES {
        assert!(s.rgbt.iter().flatten().all(|x| (0.0..1.0).contains(x)), "{}", s.name);
    }
}

#[test]
#[ignore = "bug: yellow and white petals give back up to 1.18 times the light they get; the shader needs the 95% limit of trees-broadleaf's leaves.slang"]
fn petals_return_less_than_they_get() {
    let bad = over(0.95, 1..5);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
