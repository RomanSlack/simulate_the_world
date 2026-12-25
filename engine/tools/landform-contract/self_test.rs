//! `run.sh --self-test`: the good generator passes, every broken one is caught by the rule it breaks.
mod broken;
mod contract;
mod site;
fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    let (mode, path) = (std::env::args().nth(1).unwrap(), std::env::args().nth(2).unwrap_or_default());
    let mut bad = 0;
    for (name, g, want) in broken::CASES {
        let file = format!("{path}.{name}");
        if mode == "dump" { if name != "edge_panic" { std::fs::write(file, format!("{:?}", contract::dump(g))).unwrap(); } continue; }
        if mode == "compare" {
            let same = name == "edge_panic" || name == "state" || std::fs::read_to_string(file).unwrap() == format!("{:?}", contract::dump(g));
            if same == (name == "build") { bad += 1; println!("MISSED {name}: -O0 against -O3 same bits: {same}"); }
            continue;
        }
        let rep = contract::check(g);
        let got: Vec<_> = rep.fails.iter().map(|f| f.0).collect();
        let ok = if want.is_empty() { got.is_empty() } else { want.iter().all(|w| got.contains(w)) };
        bad += u32::from(!ok);
        println!("{} {name}: wanted {want:?}, got {got:?}", if ok { "ok    " } else { "MISSED" });
        if !ok || mode == "all" { for f in &rep.fails { println!("         {:?} {}", f.0, f.1); } for m in &rep.info { println!("         {m}"); } }
    }
    println!("{mode}: {bad} wrong");
}
