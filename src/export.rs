use crate::metadata::GameMetadata;
use std::{
    io::{self, Write},
    path::{Component, Path},
};

#[derive(Default)]
pub struct GameEntry {
    pub rom: String,
    pub metadata: GameMetadata,
    pub image: Option<String>,
    pub thumbnail: Option<String>,
    pub boxart: Option<String>,
    pub marquee: Option<String>,
    pub video: Option<String>,
    pub fanart: Option<String>,
    /// Scrape time for `<scrap name="ScreenScraper" date="…"/>`, as made by [`es_timestamp`].
    pub scraped: Option<String>,
}

/// The scraper name EmulationStation records in `<scrap name="…">`.
pub const SCRAPER: &str = "ScreenScraper";

/// EmulationStation's `%Y%m%dT%H%M%S` for Unix seconds, in UTC. EmulationStation
/// reads it as local time, so the marker can be off by the UTC offset; it only
/// records that a game was looked up.
pub fn es_timestamp(secs: u64) -> String {
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let rem = secs % 86_400;
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    )
}

fn valid_timestamp(value: &str) -> bool {
    value.len() == 15
        && value.bytes().enumerate().all(|(i, b)| {
            if i == 8 {
                b == b'T'
            } else {
                b.is_ascii_digit()
            }
        })
}

pub(crate) fn relative(value: &str) -> io::Result<String> {
    if value.contains('\\') || value.contains(':') || value.chars().any(char::is_control) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid relative path",
        ));
    }
    let mut parts = Vec::new();
    for component in Path::new(value).components() {
        match component {
            Component::Normal(part) => parts
                .push(part.to_str().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "Non UTF-8 path")
                })?),
            Component::CurDir => {}
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Path must stay within system directory",
                ));
            }
        }
    }
    if parts.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Empty path"));
    }
    Ok(format!("./{}", parts.join("/")))
}

fn element(out: &mut String, tag: &str, value: &str) {
    out.push_str(&format!("    <{tag}>"));
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c if matches!(c, '\t' | '\n' | '\r')
                || (c >= '\u{20}' && c != '\u{fffe}' && c != '\u{ffff}') =>
            {
                out.push(c)
            }
            _ => {}
        }
    }
    out.push_str(&format!("</{tag}>\n"));
}

pub fn render(entries: &[GameEntry]) -> io::Result<String> {
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gameList>\n");
    let mut seen = std::collections::HashSet::new();
    for game in entries {
        let path = relative(&game.rom)?;
        if !seen.insert(path.clone()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Duplicate game path",
            ));
        }
        xml.push_str("  <game>\n");
        element(&mut xml, "path", &path);
        for (tag, value) in [
            ("name", &game.metadata.name),
            ("desc", &game.metadata.description),
            ("developer", &game.metadata.developer),
            ("publisher", &game.metadata.publisher),
            ("players", &game.metadata.players),
            ("genre", &game.metadata.genre),
            ("releasedate", &game.metadata.release_date),
            ("rating", &game.metadata.rating),
        ] {
            if let Some(value) = value {
                element(&mut xml, tag, value);
            }
        }
        for &(tag, _, _) in crate::metadata::CATALOGUE {
            if let Some(value) = game.metadata.catalogue.get(tag) {
                element(&mut xml, tag, value);
            }
        }
        for (tag, value) in [
            ("image", &game.image),
            ("thumbnail", &game.thumbnail),
            ("boxart", &game.boxart),
            ("marquee", &game.marquee),
            ("video", &game.video),
            ("fanart", &game.fanart),
        ] {
            if let Some(value) = value {
                element(&mut xml, tag, &relative(value)?);
            }
        }
        if let Some(date) = &game.scraped {
            if !valid_timestamp(date) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Invalid scrape date",
                ));
            }
            xml.push_str(&format!(
                "    <scrap name=\"{SCRAPER}\" date=\"{date}\" />\n"
            ));
        }
        xml.push_str("  </game>\n");
    }
    xml.push_str("</gameList>\n");
    Ok(xml)
}

/// Initial export only. Existing gamelists are never replaced.
pub fn create_gamelist(system_dir: &Path, entries: &[GameEntry]) -> io::Result<()> {
    let xml = render(entries)?;
    let mut temp = tempfile::NamedTempFile::new_in(system_dir)?;
    temp.write_all(xml.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(system_dir.join("gamelist.xml"))
        .map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_escape_paths() {
        assert!(relative("../other/game.zip").is_err());
        assert!(relative("C:/game.zip").is_err());
        assert_eq!(relative("game.zip").unwrap(), "./game.zip");
    }
    #[test]
    fn timestamps_match_emulationstation() {
        assert_eq!(es_timestamp(0), "19700101T000000");
        assert_eq!(es_timestamp(951_868_800), "20000301T000000");
        assert_eq!(es_timestamp(1_709_210_096), "20240229T123456");
        assert!(valid_timestamp(&es_timestamp(4_102_444_799)));
        assert!(!valid_timestamp("2024-02-29"));
    }
    #[test]
    fn preserves_existing_gamelist() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gamelist.xml");
        std::fs::write(&path, "original").unwrap();
        assert!(create_gamelist(dir.path(), &[]).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "original");
    }
}
