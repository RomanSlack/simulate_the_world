
// ---- appended by tools/landform-looks/creek.py: Site and Channel per point in, height added out ----
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[1]).unwrap();
    let w: Vec<u32> = b.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    let f = |v: u32| f32::from_bits(v);
    let (head, body) = w.split_at(5);
    let metric = [[f(head[1]), f(head[2])], [f(head[3]), f(head[4])]];
    let mut out = Vec::new();
    for p in body.chunks_exact(20) {
        let s = Site { face: head[0] as u8, i: p[0], j: p[1], metric, elev: f(p[2]), grad: [f(p[3]), f(p[4])],
            curv: [f(p[5]), f(p[6])], area: f(p[7]), above_channel: f(p[8]), cliff_above: f(p[9]), ground: Ground::Alluvium, rock: f(p[10]), ..Site::flat(0.0, 0.0, [0.0; 2], Ground::Alluvium) };
        let c = Channel { chain: 7, cyc: f(p[12]), len: f(p[13]), across: f(p[14]), half_width: f(p[15]), depth: f(p[16]),
            slope: f(p[17]), over: f(p[18]), fill: f(p[19]) };
        let k = weight(&c);
        let dh = if k > 0.0 { creek(&s, &c, [11, 22, 33, 44]).relief.dh * k } else { 0.0 };
        out.extend(dh.to_le_bytes()); out.extend(k.to_le_bytes());
    }
    std::fs::write(&a[2], out).unwrap();
}
