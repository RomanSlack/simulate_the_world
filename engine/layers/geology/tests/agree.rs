//! Rule 4 for rock faces: the drawn far forms keep the light, colour and share of the near one. The
//! tools compile the real shaders to C++ and run them on the CPU (python3 with numpy, g++, slangc).

use std::process::Command;

fn check(tool: &str, args: &[&str]) {
    let ready = |c: &str, a: &[&str]| Command::new(c).args(a).output().is_ok_and(|o| o.status.success());
    if !ready("python3", &["-c", "import numpy"]) || !ready("g++", &["--version"]) {
        eprintln!("skipped: needs python3 with numpy, and g++");
        return;
    }
    let o = Command::new("python3").arg(format!("{}/tools/{tool}", env!("CARGO_MANIFEST_DIR"))).args(args).output().unwrap();
    assert!(o.status.success(), "{tool}\n{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
}

/// Quartzite from 5 m to 17 km, three faces, five suns.
#[test]
fn far_rock_keeps_the_light_of_near_rock() {
    check("agree_rock.py", &["--quick", "--check"]);
}

/// The drawn share of rock is the masks' measured one from 0.1 to 2.3 m a pixel.
#[test]
fn drawn_rock_keeps_the_measured_share() {
    let data = std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into());
    if !std::path::Path::new(&data).join("derived/geology/rock/v21q/M18.masks").is_file() {
        eprintln!("skipped: no rock field");
        return;
    }
    check("cover_share.py", &[]);
}
