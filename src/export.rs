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
        ] {
            if let Some(value) = value {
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
    fn preserves_existing_gamelist() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gamelist.xml");
        std::fs::write(&path, "original").unwrap();
        assert!(create_gamelist(dir.path(), &[]).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "original");
    }
}
