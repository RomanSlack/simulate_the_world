#!/usr/bin/env python3
"""patch.py ENGINE_DIR: adds the flight-check hook to a copy of any commit's apps/stw (never committed to the engine).
STW_FLIGHT="name=path,first,end,step;..." STW_FLIGHT_OUT=DIR STW_FLIGHT_WARM=N: plays several paths in one process and
writes DIR/<name>.rgb (every frame, 8 bit), .depth (f32, every second pixel), .jsonl (camera)."""
import re, sys
from pathlib import Path
src = Path(sys.argv[1]) / "apps/stw/src"
e = (src / "engine.rs").read_text()
if not re.search(r"^    pub taa_prev:", e, re.M):
    assert e.count("\n    taa_prev:") == 1; e = e.replace("\n    taa_prev:", "\n    pub taa_prev:")
    (src / "engine.rs").write_text(e)
reset = "run.engine.restart_scene();" if "pub fn restart_scene" in e else "run.engine.taa_reset = true;"
m = (src / "main.rs").read_text(); at = "    let mut pop_out = run.args.pop_out.as_ref()"
assert m.count(at) == 1
hook = r'''    if let Ok(spec) = std::env::var("STW_FLIGHT") {
        let dir = PathBuf::from(std::env::var("STW_FLIGHT_OUT").expect("STW_FLIGHT_OUT"));
        let warm: u32 = std::env::var("STW_FLIGHT_WARM").map_or(100, |v| v.parse().unwrap());
        for clip in spec.split(';') {
            let (name, rest) = clip.split_once('=').expect("name=path,first,end,step");
            let v: Vec<&str> = rest.split(',').collect();
            let n = |i: usize| v[i].parse::<u64>().expect("frame");
            run.ctl = Controller::new(load_path(v[0], &run.args.planet), n(1), n(2), n(3), false);
            RESET
            run.ctl.paused = true;
            let [mut rgb, mut depth, mut pose] = ["rgb", "depth", "jsonl"].map(|x| std::io::BufWriter::new(std::fs::File::create(dir.join(format!("{name}.{x}"))).expect("flight out")));
            let mut k = 0u32;
            loop {
                if k == warm { run.ctl.paused = false; }
                let view = target.create_view(&Default::default());
                if !run.frame(&gpu, (view, w, h)) { break; }
                k += 1;
                if k <= warm { continue; }
                read(&mut pixels);
                let c: Vec<u8> = pixels.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
                rgb.write_all(&c).expect("flight out");
                let d = dump_texture(&gpu, run.engine.graph.resources().texture(stw_render_core::vis::VIS_DEPTH), 4, wgpu::TextureAspect::DepthOnly);
                for y in (0..h as usize).step_by(2) {
                    for x in (0..w as usize).step_by(2) {
                        let o = (y * w as usize + x) * 4;
                        depth.write_all(&d[o..o + 4]).expect("flight out");
                    }
                }
                let (cam, vp, _) = run.engine.last_view;
                let vp = run.engine.taa_prev.map_or(vp, |(v, ..)| v);
                let i = &run.last_info;
                let j = serde_json::json!({"path_frame": run.last_cs.as_ref().map_or(0, |c| c.frame_index), "size": [w, h], "cam": cam.to_array(), "vp_cols": vp.to_cols_array(),
                    "d_m": run.last_cs.as_ref().map_or(0.0, |c| c.d_raw_m), "fallback": i.sel.fallback, "missing": i.sel.missing, "stale": i.sel.stale, "ev100": i.ev100});
                writeln!(pose, "{j}").expect("flight out");
            }
            eprintln!("stw: flight {name}: {} frames", k.saturating_sub(warm));
            FAILED
        }
        return DONE;
    }
'''.replace("RESET", reset).replace("DONE", "Ok(())" if "fn headless(args: Args) -> Result" in m else "").replace("return ;", "return;").replace("FAILED", 'if let Some(e) = run.failed.take() { return Err(format!("flight {name}: {e}")); }' if "    failed: Option<String>" in m else "")
(src / "main.rs").write_text(m.replace(at, hook + at))
print("patched with", reset)
