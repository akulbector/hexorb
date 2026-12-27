//! Voices of Hollowheart: its creatures, its gates and the Heartkeeper.

use super::{Sfx, SfxPool, Voice, Wave};

fn tone(wave: Wave, f0: f32, f1: f32, dur: f32, gain: f32, delay: f32) -> Voice {
    let mut t = SfxPool::voice(wave, f0, f1, dur, gain);
    t.delay = delay;
    t
}

pub(super) fn push(v: &mut Vec<Voice>, s: Sfx) {
    match s {
        Sfx::VeilbackCall(g) => {
            // a soft rising then falling whistle, airy like wind over a sail
            for (delay, f0, f1) in [(0.0, 520.0, 700.0), (0.3, 690.0, 560.0)] {
                let mut w = tone(Wave::Sine, f0, f1, 0.34, 0.16 * g, delay);
                w.attack = 0.09;
                w.vibrato = 0.012;
                v.push(w);
            }
            let mut air = tone(Wave::Noise, 0.0, 0.0, 0.6, 0.05 * g, 0.0);
            air.lp = 0.3;
            air.attack = 0.15;
            v.push(air);
        }
        Sfx::HushhoundCall(g) => {
            let mut hum = tone(Wave::Saw, 82.0, 76.0, 0.7, 0.07 * g, 0.0);
            hum.attack = 0.2;
            hum.vibrato = 0.03;
            v.push(hum);
            let mut breath = tone(Wave::Noise, 0.0, 0.0, 0.6, 0.12 * g, 0.05);
            breath.lp = 0.05;
            breath.attack = 0.2;
            v.push(breath);
        }
        Sfx::HushhoundWarn(g) => {
            // its plates ring, faster and higher, just before it lunges
            for (i, delay) in [0.0, 0.16, 0.28, 0.37, 0.44].into_iter().enumerate() {
                let f = 980.0 + 160.0 * i as f32;
                v.push(tone(Wave::Sine, f, f * 0.98, 0.22, 0.08 * g, delay));
            }
        }
        Sfx::KeeperTell(attack) => keeper_tell(v, attack),
        Sfx::KeeperBoom => {
            v.push(tone(Wave::Sine, 62.0, 28.0, 0.8, 0.5, 0.0));
            let mut n = tone(Wave::Noise, 0.0, 0.0, 0.6, 0.3, 0.0);
            n.lp = 0.05;
            v.push(n);
        }
        Sfx::KeeperClank => {
            v.push(tone(Wave::Square, 1400.0, 1300.0, 0.08, 0.06, 0.0));
            v.push(tone(Wave::Sine, 720.0, 700.0, 0.4, 0.14, 0.0));
        }
        Sfx::KeeperCry => {
            for (delay, f0, f1) in [(0.0, 330.0, 180.0), (0.05, 495.0, 270.0), (0.1, 660.0, 360.0)] {
                let mut c = tone(Wave::Saw, f0, f1, 0.8, 0.07, delay);
                c.attack = 0.1;
                c.vibrato = 0.02;
                c.lp = 0.3;
                v.push(c);
            }
        }
        Sfx::GateOpen => {
            for (delay, f) in [(0.0, 392.0), (0.15, 494.0), (0.3, 587.0), (0.45, 784.0)] {
                let mut b = tone(Wave::Sine, f, f, 0.5, 0.12, delay);
                b.attack = 0.02;
                v.push(b);
            }
            let mut low = tone(Wave::Sine, 98.0, 98.0, 0.9, 0.2, 0.0);
            low.attack = 0.3;
            v.push(low);
        }
        _ => {}
    }
}

/// Each attack has its own warning sound, so a player who has heard it once
/// can tell which attack is coming without looking.
fn keeper_tell(v: &mut Vec<Voice>, attack: u8) {
    match attack {
        // volley: a rising whine as the core brightens
        0 => {
            let mut w = tone(Wave::Saw, 220.0, 880.0, 0.85, 0.06, 0.0);
            w.lp = 0.25;
            w.attack = 0.25;
            v.push(w);
        }
        // slam: a deep falling groan as it rises to drop
        1 => {
            let mut g = tone(Wave::Saw, 140.0, 70.0, 0.85, 0.1, 0.0);
            g.lp = 0.15;
            g.attack = 0.2;
            v.push(g);
        }
        // wave: three low pulses, the last one the strike
        _ => {
            for delay in [0.0, 0.3, 0.6] {
                v.push(tone(Wave::Sine, 110.0, 90.0, 0.25, 0.3, delay));
            }
        }
    }
}
