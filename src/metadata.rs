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
    value?.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn localized(value: Option<&Value>, field: &str, key: &str, preferences: &[&str]) -> Option<String> {
    let entries = value?.as_array()?;
    for preference in preferences {
        for entry in entries {
            if entry.get(key).and_then(Value::as_str) == Some(*preference) {
                if let Some(text) = string(entry.get(field)) { return Some(text); }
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
        let result = normalize(&game, "nl", &["eu","wor","us"]);
        assert_eq!(result.name.as_deref(), Some("EU title"));
        assert_eq!(result.description.as_deref(), Some("English description"));
    }
    #[test]
    fn missing_metadata_is_not_fabricated() {
        assert_eq!(normalize(&serde_json::json!({}), "nl", &["eu"]), GameMetadata::default());
    }
}
