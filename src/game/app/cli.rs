use super::*;
use crate::coarse::ViewDistance;
use crate::planet::{PlanetSize, SIZES};
use crate::settings::{AtmosphereQuality, GraphicsSettings, ParticleAmount, ShadowQuality, WaterQuality, parse_bool};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum NetSmoke {
    Host,
    Guest,
}

/// Command-line options.
pub(super) struct Cli {
    pub(super) smoke: bool,
    /// the short smoke run of the core realm, `--smoke-realm`
    pub(super) realm_smoke: bool,
    /// the smoke run of the Quakeback fight, `--smoke-quake`
    pub(super) quake_smoke: bool,
    /// write every inventory picture to `icon_sheet.png` and exit, `--icon-sheet`
    pub(super) icon_sheet: bool,
    /// render every music piece and ambience as WAV files into this directory and exit
    pub(super) render_audio: Option<std::path::PathBuf>,
    /// load replacement PNG pictures from this directory instead of the embedded ones
    pub(super) assets: Option<std::path::PathBuf>,
    /// write per-frame timing samples to this CSV file and print a summary on exit
    pub(super) frame_log: Option<std::path::PathBuf>,
    pub(super) uncapped: bool,
    /// show a window during smoke tests (default: headless, nothing on screen)
    pub(super) window: bool,
    pub(super) net_smoke: Option<NetSmoke>,
    pub(super) host: bool,
    pub(super) join: Option<String>,
    pub(super) name: String,
    pub(super) port: u16,
    pub(super) pvp: bool,
    pub(super) creative: bool,
    pub(super) size: PlanetSize,
    pub(super) settings: GraphicsSettings,
    /// world to play, by name; created with `size` and `seed` if it does not exist
    pub(super) world: Option<String>,
    pub(super) seed: Option<u64>,
}

impl Cli {
    pub(super) fn parse() -> Result<Cli, String> {
        Self::parse_args(&std::env::args().skip(1).collect::<Vec<_>>())
    }

    pub(super) fn parse_args(args: &[String]) -> Result<Cli, String> {
        let mut c = Cli {
            smoke: false,
            realm_smoke: false,
            quake_smoke: false,
            icon_sheet: false,
            render_audio: None,
            assets: None,
            frame_log: None,
            uncapped: false,
            window: false,
            net_smoke: None,
            host: false,
            join: None,
            name: lan::default_name(),
            port: net::DEFAULT_PORT,
            pvp: false,
            creative: false,
            size: PlanetSize::STANDARD,
            settings: GraphicsSettings::default(),
            world: None,
            seed: None,
        };
        let mut settings_explicit = false;
        let mut i = 0;
        while i < args.len() {
            let a = args[i].as_str();
            let mut value = || -> Result<String, String> {
                i += 1;
                args.get(i).cloned().ok_or_else(|| format!("{a} needs a value"))
            };
            match a {
                "--smoke-test" => c.smoke = true,
                "--smoke-realm" => (c.smoke, c.realm_smoke) = (true, true),
                "--smoke-quake" => (c.smoke, c.realm_smoke, c.quake_smoke) = (true, true, true),
                "--icon-sheet" => c.icon_sheet = true,
                "--render-audio" => c.render_audio = Some(std::path::PathBuf::from(value()?)),
                "--assets" => c.assets = Some(std::path::PathBuf::from(value()?)),
                "--frame-log" => c.frame_log = Some(std::path::PathBuf::from(value()?)),
                "--uncapped" => c.uncapped = true,
                "--window" => c.window = true,
                "--smoke-test-net" => c.net_smoke = Some(NetSmoke::Host),
                "--smoke-test-net-guest" => c.net_smoke = Some(NetSmoke::Guest),
                "--host" => c.host = true,
                "--join" => c.join = Some(value()?),
                "--name" => c.name = lan::clean_name(&value()?),
                "--port" => c.port = value()?.parse().map_err(|_| "--port needs a number".to_string())?,
                "--pvp" => c.pvp = true,
                "--mode" => c.creative = match value()?.as_str() {
                    "survival" => false,
                    "creative" => true,
                    _ => return Err("--mode needs survival or creative".into()),
                },
                "--size" => c.size = parse_size(&value()?)?,
                "--view-distance" => {
                    c.settings.view_distance = parse_view_distance(&value()?)?;
                    settings_explicit = true;
                }
                "--preset" => {
                    let p = value()?;
                    if p.eq_ignore_ascii_case("fast") {
                        c.settings = GraphicsSettings::fast();
                    } else if p.eq_ignore_ascii_case("default") {
                        c.settings = GraphicsSettings::default();
                    } else {
                        return Err(format!("unknown preset {p} (options: default, fast)"));
                    }
                    settings_explicit = true;
                }
                "--shadows" => {
                    c.settings.shadows = parse_shadows(&value()?)?;
                    settings_explicit = true;
                }
                "--water" => {
                    c.settings.water = parse_water(&value()?)?;
                    settings_explicit = true;
                }
                "--atmosphere" => {
                    c.settings.atmosphere = parse_atmosphere(&value()?)?;
                    settings_explicit = true;
                }
                "--clouds" => {
                    c.settings.clouds = parse_toggle("--clouds", &value()?)?;
                    settings_explicit = true;
                }
                "--particles" => {
                    c.settings.particles = parse_particles(&value()?)?;
                    settings_explicit = true;
                }
                "--view-bob" => {
                    c.settings.view_bob = parse_toggle("--view-bob", &value()?)?;
                    settings_explicit = true;
                }
                "--fov" => {
                    let n: u8 = value()?.parse().map_err(|_| "--fov needs a number (60..=100)".to_string())?;
                    c.settings.fov_deg = GraphicsSettings::clamp_fov(n);
                    settings_explicit = true;
                }
                "--world" => {
                    let name = world::clean_world_name(&value()?);
                    if name.is_empty() {
                        return Err("--world needs a name of letters, digits, spaces, - or _".into());
                    }
                    c.world = Some(name);
                }
                "--seed" => c.seed = Some(value()?.parse().map_err(|_| "--seed needs a number".to_string())?),
                "--version" => {
                    println!("Hexorb {} (LAN protocol {})", net::GAME_VERSION, net::PROTOCOL);
                    std::process::exit(0);
                }
                "--help" | "-h" => {
                    println!("hexorb [--world NAME [--mode survival|creative] [--size SIZE] [--seed N]] [--view-distance DIST] [--host [--port N] [--pvp]] [--join ADDRESS[:PORT]] [--name NAME]");
                    println!("       sizes: {}; view distances: {}", size_names(), view_distance_names());
                    println!("       --preset default|fast --shadows off|low|high --water simple|full --atmosphere simple|full --clouds on|off --particles off|low|full --view-bob on|off --fov 60..100 --assets DIR");
                    println!("       hexorb --smoke-test | --smoke-test-net | --smoke-realm | --smoke-quake | --icon-sheet | --render-audio DIR | --frame-log FILE");
                    std::process::exit(0);
                }
                _ => return Err(format!("unknown option {a} (try --help)")),
            }
            i += 1;
        }
        if !c.any_smoke() && !settings_explicit {
            c.settings = GraphicsSettings::load_default();
        }
        Ok(c)
    }

    /// The world named by `--world`, made new if it does not exist; without
    /// it, the most recently played world, or a new one.
    pub(super) fn choose_place(&self) -> Option<Place> {
        let seed = self.seed.unwrap_or(SEED);
        if let Some(name) = &self.world {
            return Some(Place::open(name).unwrap_or_else(|| Place::create(name, self.size, seed).with_mode(self.creative)));
        }
        list_worlds().into_iter().next().or_else(|| Some(Place::create("Planet", self.size, seed).with_mode(self.creative)))
    }

    pub(super) fn any_smoke(&self) -> bool {
        self.smoke || self.net_smoke.is_some()
    }

    pub(super) fn headless(&self) -> bool {
        self.any_smoke() && !self.window
    }
}

fn size_names() -> String {
    SIZES.iter().map(|s| s.name).collect::<Vec<_>>().join(", ")
}

fn parse_size(name: &str) -> Result<PlanetSize, String> {
    PlanetSize::by_name(name).ok_or_else(|| format!("unknown size {name} (sizes: {})", size_names()))
}

fn view_distance_names() -> String {
    ViewDistance::ALL.iter().map(|v| v.name()).collect::<Vec<_>>().join(", ")
}

fn parse_view_distance(name: &str) -> Result<ViewDistance, String> {
    ViewDistance::by_name(name).ok_or_else(|| format!("unknown view distance {name} (options: {})", view_distance_names()))
}

fn parse_shadows(name: &str) -> Result<ShadowQuality, String> {
    ShadowQuality::by_name(name).ok_or_else(|| format!("unknown shadows {name} (options: off, low, high)"))
}

fn parse_water(name: &str) -> Result<WaterQuality, String> {
    WaterQuality::by_name(name).ok_or_else(|| format!("unknown water {name} (options: simple, full)"))
}

fn parse_atmosphere(name: &str) -> Result<AtmosphereQuality, String> {
    AtmosphereQuality::by_name(name).ok_or_else(|| format!("unknown atmosphere {name} (options: simple, full)"))
}

fn parse_particles(name: &str) -> Result<ParticleAmount, String> {
    ParticleAmount::by_name(name).ok_or_else(|| format!("unknown particles {name} (options: off, low, full)"))
}

fn parse_toggle(flag: &str, v: &str) -> Result<bool, String> {
    parse_bool(v).ok_or_else(|| format!("{flag} expects on or off, got {v}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_world_uses_the_requested_mode() {
        let name = format!("CLI test {}", std::process::id());
        for (mode, expected) in [("survival", world::SURVIVAL), ("creative", world::CREATIVE)] {
            let cli = Cli::parse_args(&["--world".into(), name.clone(), "--mode".into(), mode.into()]).unwrap();
            assert_eq!(cli.choose_place().unwrap().about.mode, expected);
        }
        assert!(Cli::parse_args(&["--mode".into(), "unknown".into()]).is_err());
    }

    #[test]
    fn sizes_and_view_distances_parse_by_name_in_any_case() {
        assert_eq!(parse_size("small").map(|s| s.freq), Ok(40));
        assert_eq!(parse_size("huge").map(|s| s.freq), Ok(2560));
        assert_eq!(parse_size("Small").map(|s| s.name), Ok("Small"));
        assert!(parse_size("tiny").unwrap_err().contains("Standard"));
        assert_eq!(parse_view_distance("near"), Ok(ViewDistance::Near));
        assert_eq!(parse_view_distance("HORIZON"), Ok(ViewDistance::Horizon));
        assert!(parse_view_distance("infinite").unwrap_err().contains("Far"));
        assert_eq!(parse_shadows("off"), Ok(ShadowQuality::Off));
        assert_eq!(parse_shadows("HIGH"), Ok(ShadowQuality::High));
        assert!(parse_shadows("ultra").is_err());
        assert_eq!(parse_water("simple"), Ok(WaterQuality::Simple));
        assert_eq!(parse_atmosphere("simple"), Ok(AtmosphereQuality::Simple));
        assert_eq!(parse_atmosphere("FULL"), Ok(AtmosphereQuality::Full));
        assert_eq!(parse_particles("low"), Ok(ParticleAmount::Low));
        assert_eq!(parse_toggle("--clouds", "off"), Ok(false));
        assert_eq!(parse_toggle("--clouds", "on"), Ok(true));
        assert!(parse_toggle("--clouds", "maybe").is_err());
        let fl = Cli::parse_args(&["--frame-log".into(), "frames.csv".into(), "--assets".into(), "my_assets".into()]).unwrap();
        assert_eq!(fl.frame_log, Some(std::path::PathBuf::from("frames.csv")));
        assert_eq!(fl.assets, Some(std::path::PathBuf::from("my_assets")));
    }
}
