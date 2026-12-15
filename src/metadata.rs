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
        .filter(|s| !s.is_empty())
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

pub fn normalize(game: &Value, language: &str, regions: &[&str]) -> GameMetadata {
    GameMetadata {
        name: localized(game.get("noms"), "text", "region", regions),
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
    fn missing_metadata_is_not_fabricated() {
        assert_eq!(
            normalize(&serde_json::json!({}), "nl", &["eu"]),
            GameMetadata::default()
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    let entries = game.get("medias")?.as_array()?;
    for region in regions.iter().copied().chain(["wor", "ss", ""]) {
        for media_type in kind.types() {
            for entry in entries {
                if entry.get("type").and_then(Value::as_str) == Some(*media_type)
                    && entry.get("region").and_then(Value::as_str).unwrap_or("") == region
                    && let Some(url) = string(entry.get("url"))
                {
                    return Some(url);
                }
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
