//! growth@1 golden fixture: the port reproduces spike S5's own hashes, and
//! the state encoding resumes bit-exactly.

use stw_trees_conifer::growth::v1::{S5_SEED, Stand, decode_state, encode_state, square_stand};

/// `s5-tree-growth grow 45 3` and `grow 80 1` (spike code at commit a2095ab).
const S5_3X3_45: &str = "8e1e15c8c16cf07d1565f31905512527b0ad99b41fae53b05df6a81c9a641a2d";
const S5_1X1_80: &str = "b509713fe0ef19dd6e090206f3f51c0216d4cf2410d8046e4baa5af07c840c8b";

fn grow(s: &mut Stand, years: u16) {
    while s.year < years {
        s.step();
    }
}

#[test]
fn port_reproduces_s5_hashes() {
    let mut s = Stand::s5(S5_SEED, &square_stand(7, 3, 2_500_000));
    grow(&mut s, 45);
    assert_eq!(s.s5_hash(), S5_3X3_45, "3x3 stand, 45 years");
    let mut s = Stand::s5(S5_SEED, &square_stand(7, 1, 2_500_000));
    grow(&mut s, 80);
    assert_eq!(s.s5_hash(), S5_1X1_80, "lone tree, 80 years");
    assert_eq!(s.trees[0].nodes.len(), 103_043, "S5 README: 103,043 segments incl. root");
}

#[test]
fn encoding_resumes_bit_exactly() {
    let mut a = Stand::s5(S5_SEED, &square_stand(7, 3, 2_500_000));
    grow(&mut a, 20);
    let bytes = encode_state(&a);
    let mut b = decode_state(&bytes).unwrap();
    assert_eq!(encode_state(&b), bytes);
    grow(&mut a, 30);
    grow(&mut b, 30);
    assert_eq!(encode_state(&a), encode_state(&b));
    assert_eq!(a.s5_hash(), b.s5_hash());
}
