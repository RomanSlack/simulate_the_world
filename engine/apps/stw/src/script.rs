//! Input scripts for the window (valley-view-0002): recorded keys, mouse buttons and mouse
//! motion replayed on the wall clock through the same handlers the keyboard and mouse
//! use, so a scripted run exercises the live windowed path (wall-clock camera steps,
//! non-deterministic streaming) instead of the headless one.
//!
//! One event per line, `#` starts a comment, times in seconds since the first frame:
//!
//! ```text
//! 0.5  button right down     # mouse buttons: left | right, down | up
//! 1.0  key W down            # keys: W A S D Q E C F V Space Shift Ctrl Tab Esc Up Down Left Right,
//!                            #   clock keys T G R H Period Comma 1 to 7, scene keys F1 to F3
//! 3.0  look 90 0             # mouse motion: yaw and pitch rate in deg/s (right, up), held
//! 4.0  look 0 0
//! 9.0  quit
//! ```
//!
//! `look` is turned into raw mouse counts with the app's mouse sensitivity and fed in
//! as device motion each frame (counts = rate x time held since the last frame), so the same
//! script turns the view by the same angle whatever the sensitivity.

use winit::keyboard::KeyCode;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Key(KeyCode, bool),
    Wheel(i32),
    /// Mouse button: right (true) or left (false), pressed.
    Button(bool, bool),
    /// Look rate: yaw and pitch, degrees per second (right and up positive).
    Look(f64, f64),
    Quit,
}

pub struct Script {
    events: Vec<(f64, Action)>,
    next: usize,
    look: (f64, f64),
    /// Time of the last `due`, and the degrees looked since the last `mouse`.
    now: f64,
    looked: (f64, f64),
}

fn key(name: &str) -> Option<KeyCode> {
    Some(match name.to_ascii_lowercase().as_str() {
        "w" => KeyCode::KeyW,
        "a" => KeyCode::KeyA,
        "s" => KeyCode::KeyS,
        "d" => KeyCode::KeyD,
        "q" => KeyCode::KeyQ,
        "e" => KeyCode::KeyE,
        "c" => KeyCode::KeyC,
        "m" => KeyCode::KeyM,
        "i" => KeyCode::KeyI,
        "z" => KeyCode::KeyZ,
        "x" => KeyCode::KeyX,
        "y" => KeyCode::KeyY,
        "f" => KeyCode::KeyF,
        "v" => KeyCode::KeyV,
        "space" => KeyCode::Space,
        "shift" => KeyCode::ShiftLeft,
        "ctrl" => KeyCode::ControlLeft,
        "tab" => KeyCode::Tab,
        "esc" => KeyCode::Escape,
        "up" => KeyCode::ArrowUp,
        "down" => KeyCode::ArrowDown,
        "left" => KeyCode::ArrowLeft,
        "right" => KeyCode::ArrowRight,
        // clock keys (ADR 0039)
        "t" => KeyCode::KeyT,
        "g" => KeyCode::KeyG,
        "r" => KeyCode::KeyR,
        "h" => KeyCode::KeyH,
        "period" => KeyCode::Period,
        "comma" => KeyCode::Comma,
        "1" => KeyCode::Digit1,
        "2" => KeyCode::Digit2,
        "3" => KeyCode::Digit3,
        "4" => KeyCode::Digit4,
        "5" => KeyCode::Digit5,
        "6" => KeyCode::Digit6,
        "7" => KeyCode::Digit7,
        "f1" => KeyCode::F1,
        "f2" => KeyCode::F2,
        "f3" => KeyCode::F3,
        _ => return None,
    })
}

impl Script {
    pub fn parse(text: &str) -> Result<Script, String> {
        let mut events = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let w: Vec<&str> = line.split_whitespace().collect();
            let err = || format!("input script line {}: {line:?}", n + 1);
            let t: f64 = w[0].parse().map_err(|_| err())?;
            let down = |s: Option<&&str>| match s.copied() {
                Some("down") => Ok(true),
                Some("up") => Ok(false),
                _ => Err(err()),
            };
            let num = |i: usize| w.get(i).and_then(|x| x.parse::<f64>().ok()).ok_or_else(err);
            let a = match w.get(1).copied() {
                Some("wheel") => Action::Wheel(w.get(2).and_then(|n| n.parse().ok()).ok_or_else(err)?),
                Some("key") => Action::Key(w.get(2).and_then(|k| key(k)).ok_or_else(err)?, down(w.get(3))?),
                Some("button") => {
                    let right = match w.get(2).copied() {
                        Some("right") => true,
                        Some("left") => false,
                        _ => return Err(err()),
                    };
                    Action::Button(right, down(w.get(3))?)
                }
                Some("look") => Action::Look(num(2)?, num(3)?),
                Some("quit") => Action::Quit,
                _ => return Err(err()),
            };
            events.push((t, a));
        }
        if events.windows(2).any(|p| p[1].0 < p[0].0) {
            return Err("input script: events must be in time order".into());
        }
        Ok(Script { events, next: 0, look: (0.0, 0.0), now: 0.0, looked: (0.0, 0.0) })
    }

    /// Events due by time `t` (s), in order. `Look` events also set the held rate.
    pub fn due(&mut self, t: f64) -> Vec<Action> {
        let mut out = Vec::new();
        while let Some(&(te, a)) = self.events.get(self.next)
            && te <= t
        {
            if let Action::Look(y, p) = a {
                self.look_until(te);
                self.look = (y, p);
            }
            out.push(a);
            self.next += 1;
        }
        self.look_until(t);
        out
    }

    /// Adds the held look rate up to time `t`, so a look starts and stops at its events'
    /// times and turns by the same angle at any frame rate.
    fn look_until(&mut self, t: f64) {
        let dt = (t - self.now).max(0.0);
        self.looked = (self.looked.0 + self.look.0 * dt, self.looked.1 + self.look.1 * dt);
        self.now = self.now.max(t);
    }

    /// Mouse counts for the look since the last call (x right, y down, as device motion
    /// arrives), for `deg_per_count` sensitivity.
    pub fn mouse(&mut self, deg_per_count: f64) -> (f64, f64) {
        let (yaw, pitch) = std::mem::take(&mut self.looked);
        (yaw / deg_per_count, -pitch / deg_per_count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same script turns the view by the same angle at any frame rate: a held look rate
    /// counts from its event's time, not from the frame that notices it.
    #[test]
    fn look_angle_does_not_depend_on_the_frame_rate() {
        for fps in [7.0, 30.0, 60.0, 144.0] {
            let mut s = Script::parse("1.03 look 240 -30\n2.03 look 0 0\n").unwrap();
            let (mut yaw, mut pitch) = (0.0, 0.0);
            for i in 0..(3.0 * fps) as u32 {
                s.due(f64::from(i) / fps);
                let (x, y) = s.mouse(0.066);
                yaw += x * 0.066;
                pitch -= y * 0.066;
            }
            assert!((yaw - 240.0).abs() < 1e-6 && (pitch + 30.0).abs() < 1e-6, "{fps} fps: {yaw} {pitch}");
        }
    }

    #[test]
    fn parses_and_replays_in_time_order() {
        let mut s = Script::parse("# walk\n0.5 button right down\n1 key W down\n2 look 90 -10 # turn\n3 look 0 0\n4 quit\n").unwrap();
        assert_eq!(s.due(0.4), vec![]);
        assert_eq!(s.due(1.5), vec![Action::Button(true, true), Action::Key(KeyCode::KeyW, true)]);
        assert_eq!(s.due(2.0), vec![Action::Look(90.0, -10.0)]);
        assert_eq!(s.due(2.5), vec![]);
        let (x, y) = s.mouse(0.05);
        assert!((x - 900.0).abs() < 1e-9 && (y - 100.0).abs() < 1e-9);
        assert_eq!(s.due(10.0), vec![Action::Look(0.0, 0.0), Action::Quit]);
        assert!(Script::parse("1 key W\n").is_err());
        assert!(Script::parse("2 quit\n1 quit\n").is_err());
    }
}
