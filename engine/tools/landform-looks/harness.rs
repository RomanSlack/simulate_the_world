
// ---- appended by tools/landform-looks/look.py: raw points in, height added and weight out ----
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let grounds = [Ground::Quartzite, Ground::Granite, Ground::Limestone, Ground::Shale, Ground::Till,
        Ground::Colluvium, Ground::Alluvium, Ground::LakeBeds, Ground::Playa, Ground::Sand];
    let b = std::fs::read(&a[1]).unwrap();
    let w: Vec<u32> = b.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    let f = |v: u32| f32::from_bits(v);
    let (head, body) = w.split_at(5);
    let metric = [[f(head[1]), f(head[2])], [f(head[3]), f(head[4])]];
    let mode = a[3].as_str();
    let pts: Vec<&[u32]> = body.chunks_exact(13).collect();
    let mut out = vec![[0.0f32; 2]; pts.len()];
    let n = pts.len().div_ceil(2);
    std::thread::scope(|t| for (p, o) in pts.chunks(n).zip(out.chunks_mut(n)) { t.spawn(move || for (p, o) in p.iter().zip(o) {
        let mut s = Site { face: head[0] as u8, i: p[0], j: p[1], metric, elev: f(p[2]), grad: [f(p[3]), f(p[4])],
            curv: [f(p[5]), f(p[6])], area: f(p[7]), above_channel: f(p[8]), cliff_above: f(p[9]),
            ground: grounds[p[11] as usize], rock: f(p[10]), ..Site::flat(0.0, 0.0, [0.0; 2], Ground::Till) };
        s.twist = f(p[12]);
        let w = weight(&s);
        let dh = if w <= 0.0 { 0.0 } else { match mode {
            "full" => relief(&s, [11, 22, 33, 44]).dh, "raw" => raw(&s, [11, 22, 33, 44]), _ => 0.0 } };
        *o = [dh * w, w];
    }); });
    let mut b = Vec::with_capacity(out.len() * 8);
    for o in out { b.extend(o[0].to_le_bytes()); b.extend(o[1].to_le_bytes()); }
    std::fs::write(&a[2], b).unwrap();
}
