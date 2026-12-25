//! A block keeps its colour where the ground under it changes (AGENTS.md rule 4): on ground with no
//! rock mapped, talus.slang's own grey shows instead of the rock field's end member.

#[test]
fn block_grey_is_the_rock_fields_end_member() {
    let src = include_str!("../shaders/talus.slang");
    let body = &src[src.find("float3 rock_mean(").unwrap()..src.find("struct TalusPixel").unwrap()];
    let grey = |start: &str| -> Vec<f64> {
        let t = &body[body.find(start).unwrap()..];
        let t = &t[t.find("float3(").unwrap() + 7..];
        t[..t.find(')').unwrap()].split(',').map(|x| x.trim().parse().unwrap()).collect()
    };
    let Ok(rock) = stw_geology::RockField::open(&stw_geology::RockField::default_dir()) else {
        eprintln!("no rock field here: not checked");
        return;
    };
    for (lith, start) in [(5, "lith == 5u"), (3, "lith == 3u"), (2, "\n    return")] {
        let (g, e) = (grey(start), rock.end_members[lith]);
        assert_eq!(e[3], 1.0, "lithology {lith} has no measured end member");
        for c in 0..3 {
            let k = g[c] / e[c] as f64;
            assert!((k - 1.0).abs() < 0.03, "lithology {lith} channel {c}: {} against {}, {k:.2}", g[c], e[c]);
        }
    }
}
