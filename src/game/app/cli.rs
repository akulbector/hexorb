use super::*;
use crate::coarse::ViewDistance;
use crate::planet::{PlanetSize, SIZES};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum NetSmoke {
    Host,
    Guest,
}

/// Command-line options.
pub(super) struct Cli {
    pub(super) smoke: bool,
    pub(super) uncapped: bool,
    /// show a window during smoke tests (default: headless, nothing on screen)
    pub(super) window: bool,
    pub(super) net_smoke: Option<NetSmoke>,
    pub(super) host: bool,
    pub(super) join: Option<String>,
    pub(super) name: String,
    pub(super) port: u16,
    pub(super) pvp: bool,
    pub(super) size: PlanetSize,
    pub(super) view_distance: ViewDistance,
    /// world to play, by name; created with `size` and `seed` if it does not exist
    pub(super) world: Option<String>,
    pub(super) seed: Option<u64>,
}

impl Cli {
    pub(super) fn parse() -> Result<Cli, String> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut c = Cli { smoke: false, uncapped: false, window: false, net_smoke: None, host: false, join: None, name: lan::default_name(), port: net::DEFAULT_PORT, pvp: false, size: PlanetSize::STANDARD, view_distance: ViewDistance::default(), world: None, seed: None };
        let mut i = 0;
        while i < args.len() {
            let a = args[i].as_str();
            let mut value = || -> Result<String, String> {
                i += 1;
                args.get(i).cloned().ok_or_else(|| format!("{a} needs a value"))
            };
            match a {
                "--smoke-test" => c.smoke = true,
                "--uncapped" => c.uncapped = true,
                "--window" => c.window = true,
                "--smoke-test-net" => c.net_smoke = Some(NetSmoke::Host),
                "--smoke-test-net-guest" => c.net_smoke = Some(NetSmoke::Guest),
                "--host" => c.host = true,
                "--join" => c.join = Some(value()?),
                "--name" => c.name = lan::clean_name(&value()?),
                "--port" => c.port = value()?.parse().map_err(|_| "--port needs a number".to_string())?,
                "--pvp" => c.pvp = true,
                "--size" => c.size = parse_size(&value()?)?,
                "--view-distance" => c.view_distance = parse_view_distance(&value()?)?,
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
                    println!("hexorb [--world NAME [--size SIZE] [--seed N]] [--view-distance DIST] [--host [--port N] [--pvp]] [--join ADDRESS[:PORT]] [--name NAME]");
                    println!("       sizes: {}; view distances: {}", size_names(), view_distance_names());
                    println!("       hexorb --smoke-test | --smoke-test-net   (scripted tests; no window unless --window)");
                    std::process::exit(0);
                }
                _ => return Err(format!("unknown option {a} (try --help)")),
            }
            i += 1;
        }
        Ok(c)
    }

    /// The world named by `--world`, made new if it does not exist; without
    /// it, the most recently played world, or a new one.
    pub(super) fn choose_place(&self) -> Option<Place> {
        let seed = self.seed.unwrap_or(SEED);
        if let Some(name) = &self.world {
            return Some(Place::open(name).unwrap_or_else(|| Place::create(name, self.size, seed)));
        }
        list_worlds().into_iter().next().or_else(|| Some(Place::create("Planet", self.size, seed)))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_view_distances_parse_by_name_in_any_case() {
        assert_eq!(parse_size("small").map(|s| s.freq), Ok(40));
        assert_eq!(parse_size("huge").map(|s| s.freq), Ok(2560));
        assert_eq!(parse_size("Small").map(|s| s.name), Ok("Small"));
        assert!(parse_size("tiny").unwrap_err().contains("Standard"));
        assert_eq!(parse_view_distance("near"), Ok(ViewDistance::Near));
        assert_eq!(parse_view_distance("HORIZON"), Ok(ViewDistance::Horizon));
        assert!(parse_view_distance("infinite").unwrap_err().contains("Far"));
    }
}
