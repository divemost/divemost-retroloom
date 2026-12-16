use serde_json::Value;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct GameMetadata {
    pub name: Option<String>,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub players: Option<String>,
}

fn string(value: Option<&Value>) -> Option<String> {
    value?
        .as_str()
        .map(str::trim)
        .filter(|s| {
            !s.is_empty() && s.len() <= 16384 && !s.to_ascii_lowercase().contains("password=")
        })
        .map(str::to_owned)
}

fn localized(
    value: Option<&Value>,
    field: &str,
    key: &str,
    preferences: &[&str],
) -> Option<String> {
    let entries = value?.as_array()?;
    for preference in preferences {
        for entry in entries {
            if entry.get(key).and_then(Value::as_str) == Some(*preference)
                && let Some(text) = string(entry.get(field))
            {
                return Some(text);
            }
        }
    }
    None
}

/// First usable entry regardless of its region or language.
fn any(value: Option<&Value>, field: &str) -> Option<String> {
    value?
        .as_array()?
        .iter()
        .find_map(|entry| string(entry.get(field)))
}

pub fn normalize(game: &Value, language: &str, regions: &[&str]) -> GameMetadata {
    GameMetadata {
        // ScreenScraper often stores the canonical title only under region "ss".
        name: localized(game.get("noms"), "text", "region", regions)
            .or_else(|| localized(game.get("noms"), "text", "region", &["ss"]))
            .or_else(|| any(game.get("noms"), "text")),
        description: localized(game.get("synopsis"), "text", "langue", &[language, "en"]),
        developer: string(game.pointer("/developpeur/text")),
        publisher: string(game.pointer("/editeur/text")),
        players: string(game.pointer("/joueurs/text")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefers_requested_region_and_falls_back_to_english() {
        let game = serde_json::json!({
            "noms": [{"region":"us","text":"US title"},{"region":"eu","text":"EU title"}],
            "synopsis": [{"langue":"en","text":"English description"}]
        });
        let result = normalize(&game, "nl", &["eu", "wor", "us"]);
        assert_eq!(result.name.as_deref(), Some("EU title"));
        assert_eq!(result.description.as_deref(), Some("English description"));
    }
    #[test]
    fn title_falls_back_to_screenscraper_then_any_region() {
        let ss = serde_json::json!({"noms": [{"region":"br","text":"BR"},{"region":"ss","text":"SS title"}]});
        assert_eq!(
            normalize(&ss, "en", &["eu"]).name.as_deref(),
            Some("SS title")
        );
        let other = serde_json::json!({"noms": [{"region":"br","text":"BR title"}]});
        assert_eq!(
            normalize(&other, "en", &["eu"]).name.as_deref(),
            Some("BR title")
        );
    }
    #[test]
    fn missing_metadata_is_not_fabricated() {
        assert_eq!(
            normalize(&serde_json::json!({}), "nl", &["eu"]),
            GameMetadata::default()
        );
    }
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Box2d,
    Box3d,
    Screenshot,
    Wheel,
    Fanart,
    Video,
}

impl MediaKind {
    fn types(self) -> &'static [&'static str] {
        match self {
            Self::Box2d => &["box-2D"],
            Self::Box3d => &["box-3D"],
            Self::Screenshot => &["ss"],
            Self::Wheel => &["wheel-hd", "wheel"],
            Self::Fanart => &["fanart"],
            Self::Video => &["video-normalized", "video"],
        }
    }
}

/// URLs are untrusted provider data; validate origin and redirects before downloading.
/// Do not log or persist raw URLs, which may contain credentials.
pub fn select_media(game: &Value, kind: MediaKind, regions: &[&str]) -> Option<String> {
    select_width(game, kind, regions, 0)
}

pub fn select_width(game: &Value, kind: MediaKind, regions: &[&str], width: u32) -> Option<String> {
    let entries = game.get("medias")?.as_array()?;
    for region in regions.iter().copied().chain(["wor", "ss", ""]) {
        for ty in kind.types() {
            if let Some((_, url)) = entries
                .iter()
                .filter(|e| e["type"] == *ty && e["region"].as_str().unwrap_or("") == region)
                .filter_map(|e| {
                    let actual = e["width"]
                        .as_u64()
                        .or_else(|| e["width"].as_str()?.parse().ok());
                    let distance = if width == 0 {
                        0
                    } else {
                        actual.map_or(u64::MAX, |w| w.abs_diff(width.into()))
                    };
                    Some((distance, e.get("url")?.as_str()?.trim().to_owned()))
                })
                .min_by_key(|(distance, _)| *distance)
            {
                return Some(url);
            }
        }
    }
    None
}

#[cfg(test)]
mod media_tests {
    use super::*;
    #[test]
    fn prefers_region_and_hd_logo() {
        let game = serde_json::json!({"medias":[
            {"type":"wheel-hd","region":"us","url":"https://example.invalid/us"},
            {"type":"wheel","region":"eu","url":"https://example.invalid/eu"},
            {"type":"wheel-hd","region":"eu","url":"https://example.invalid/eu-hd"}
        ]});
        assert_eq!(
            select_media(&game, MediaKind::Wheel, &["eu", "us"]).as_deref(),
            Some("https://example.invalid/eu-hd")
        );
    }
}
