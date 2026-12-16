//! Firmware system profiles. Each profile maps a ROM folder to a ScreenScraper
//! system and the files Retroloom identifies there.
//!
//! KNULLI is the first profile. Folder names and extensions follow KNULLI's
//! `es_systems.yml`; ScreenScraper IDs follow KNULLI's own scraper
//! (`es-app/src/scrapers/ScreenScraper.cpp`). Other firmware can add a profile
//! table here without touching scanning or scraping.

/// How a system's games are identified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Identity {
    /// Hash the raw ROM or the ROM inside a ZIP, 7z or gzip file.
    Cartridge,
    /// Look up the archive's set name (`sf2.zip`). Contents aren't hashed: set
    /// archives hold many chip dumps, and their container hashes vary by packer.
    Arcade,
    /// Listed for reference only. Disc images need disc-specific identification.
    Disc,
}

pub struct System {
    pub folder: &'static str,
    pub screenscraper: u32,
    pub identity: Identity,
    /// ROM extensions, without the archive formats a cartridge system also accepts.
    pub extensions: &'static [&'static str],
}

const fn cart(folder: &'static str, id: u32, extensions: &'static [&'static str]) -> System {
    System {
        folder,
        screenscraper: id,
        identity: Identity::Cartridge,
        extensions,
    }
}
const fn arcade(folder: &'static str, id: u32) -> System {
    System {
        folder,
        screenscraper: id,
        identity: Identity::Arcade,
        extensions: &["zip", "7z"],
    }
}
const fn disc(folder: &'static str, id: u32, extensions: &'static [&'static str]) -> System {
    System {
        folder,
        screenscraper: id,
        identity: Identity::Disc,
        extensions,
    }
}

/// Archives a cartridge system accepts around a single ROM.
pub const ARCHIVES: &[&str] = &["zip", "7z", "gz"];

pub const KNULLI: &[System] = &[
    // Nintendo
    cart("nes", 3, &["nes", "unif", "unf"]),
    cart("fds", 106, &["fds"]),
    cart("snes", 4, &["sfc", "smc", "fig", "swc"]),
    cart("n64", 14, &["z64", "n64", "v64"]),
    cart("gb", 9, &["gb"]),
    cart("gbc", 10, &["gbc"]),
    cart("gba", 12, &["gba"]),
    cart("nds", 15, &["nds", "bin"]),
    cart("virtualboy", 11, &["vb"]),
    cart("pokemini", 211, &["min"]),
    // Sega
    cart("sg1000", 109, &["sg", "bin"]),
    cart("mastersystem", 2, &["sms", "bin"]),
    cart("megadrive", 1, &["md", "gen", "smd", "bin"]),
    cart("sega32x", 19, &["32x", "smd", "md", "bin"]),
    cart("gamegear", 21, &["gg", "bin"]),
    disc("segacd", 20, &["cue", "chd", "iso", "m3u"]),
    disc("megacd", 20, &["cue", "chd", "iso", "m3u"]),
    // NEC
    cart("pcengine", 31, &["pce", "bin"]),
    cart("supergrafx", 105, &["pce", "sgx"]),
    disc("pcenginecd", 114, &["cue", "ccd", "chd", "m3u"]),
    // SNK
    cart("ngp", 25, &["ngp"]),
    cart("ngpc", 82, &["ngc"]),
    // Bandai
    cart("wswan", 45, &["ws"]),
    cart("wswanc", 46, &["wsc"]),
    // Atari
    cart("atari2600", 26, &["a26", "bin"]),
    cart("atari5200", 40, &["a52", "car", "rom", "bin"]),
    cart("atari7800", 41, &["a78", "bin"]),
    cart("lynx", 28, &["lnx", "lyx"]),
    // Others
    cart("colecovision", 48, &["col", "rom", "bin"]),
    cart("msx1", 113, &["rom", "mx1"]),
    cart("msx2", 116, &["rom", "mx2"]),
    // Arcade. ScreenScraper files MAME and FBNeo sets under Arcade (75).
    arcade("mame", 75),
    arcade("fbneo", 75),
    arcade("arcade", 75),
    arcade("neogeo", 142),
    // Sony
    disc("psx", 57, &["cue", "chd", "pbp", "m3u"]),
];

/// The KNULLI profile entry for a ROM folder (after aliases are applied).
pub fn find(folder: &str) -> Option<&'static System> {
    KNULLI.iter().find(|s| s.folder == folder)
}

impl System {
    /// Every extension discovery lists for this system.
    pub fn accepts(&self, ext: &str) -> bool {
        self.extensions.contains(&ext)
            || (self.identity == Identity::Cartridge && ARCHIVES.contains(&ext))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_are_unique_and_lowercase() {
        let mut seen = std::collections::HashSet::new();
        for system in KNULLI {
            assert!(seen.insert(system.folder), "{}", system.folder);
            assert_eq!(system.folder, system.folder.to_ascii_lowercase());
            assert!(
                system
                    .extensions
                    .iter()
                    .all(|e| !ARCHIVES.contains(e) || system.identity == Identity::Arcade)
            );
        }
    }
    #[test]
    fn identities() {
        assert!(find("gba").unwrap().accepts("7z"));
        assert!(find("mame").unwrap().accepts("zip"));
        assert!(!find("mame").unwrap().accepts("gz"));
        assert!(!find("psx").unwrap().accepts("zip"));
        assert_eq!(find("wswanc").unwrap().screenscraper, 46);
        assert!(find("unknown").is_none());
    }
}
