use serde_json::Value;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct GameMetadata {
    pub name: Option<String>,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub players: Option<String>,
    pub genre: Option<String>,
    /// EmulationStation date, `YYYYMMDDT000000`.
    pub release_date: Option<String>,
    /// 0 to 1, as EmulationStation stores it (ScreenScraper's 16/20 becomes `0.8`).
    pub rating: Option<String>,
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

/// Primary genre in the preferred language, refined by a matching sub-genre
/// (`Action` + `Action / Platform` gives `Action / Platform`).
fn genre(game: &Value, language: &str) -> Option<String> {
    let genres = game.get("genres")?.as_array()?;
    let name = |g: &Value| localized(g.get("noms"), "text", "langue", &[language, "en"]);
    let primary_flag = |g: &&Value| {
        g.get("principale")
            .is_some_and(|p| p.as_str() == Some("1") || p.as_u64() == Some(1))
    };
    let primary = genres
        .iter()
        .find(primary_flag)
        .or_else(|| genres.first())
        .and_then(name)?;
    let refined = genres
        .iter()
        .filter(|g| !primary_flag(g))
        .filter_map(name)
        .find(|sub| sub.starts_with(&format!("{primary} / ")));
    Some(refined.unwrap_or(primary))
}

/// `1991-06-23`, `1991-06` or `1991` to EmulationStation's `19910623T000000`.
/// A missing month or day becomes 01, as EmulationStation's own parser does.
fn es_date(text: &str) -> Option<String> {
    let mut parts = text.trim().splitn(3, '-');
    let year = parts.next().filter(|y| y.len() == 4)?;
    let two = |p: Option<&str>, max: u32| -> Option<String> {
        match p {
            None => Some("01".into()),
            Some(v) => {
                let n: u32 = v.parse().ok().filter(|n| (1..=max).contains(n))?;
                Some(format!("{n:02}"))
            }
        }
    };
    if !year.bytes().all(|b| b.is_ascii_digit()) || year < "1950" {
        return None;
    }
    let month = two(parts.next(), 12)?;
    let day = two(parts.next(), 31)?;
    Some(format!("{year}{month}{day}T000000"))
}

/// ScreenScraper's 0–20 `note` to EmulationStation's 0–1 rating.
fn rating(game: &Value) -> Option<String> {
    let note = game.pointer("/note/text")?;
    let value = note
        .as_u64()
        .or_else(|| note.as_str()?.trim().parse().ok())
        .filter(|n| *n <= 20)?;
    Some(format!("{}", value as f64 / 20.0))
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
        genre: genre(game, language),
        release_date: localized(game.get("dates"), "text", "region", regions)
            .or_else(|| any(game.get("dates"), "text"))
            .and_then(|d| es_date(&d)),
        rating: rating(game),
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
    fn genre_date_and_rating_use_emulationstation_formats() {
        let game = serde_json::json!({
            "genres": [
                {"principale":"1","noms":[{"langue":"en","text":"Action"},{"langue":"nl","text":"Actie"}]},
                {"principale":"0","noms":[{"langue":"en","text":"Action / Platform"}]},
                {"principale":"0","noms":[{"langue":"en","text":"Puzzle"}]}
            ],
            "dates": [{"region":"us","text":"1991-06-23"},{"region":"jp","text":"1991"}],
            "note": {"text":"16"}
        });
        let result = normalize(&game, "en", &["jp", "us"]);
        assert_eq!(result.genre.as_deref(), Some("Action / Platform"));
        assert_eq!(result.release_date.as_deref(), Some("19910101T000000"));
        assert_eq!(result.rating.as_deref(), Some("0.8"));
        assert_eq!(
            normalize(&game, "nl", &["us"]).genre.as_deref(),
            Some("Actie")
        );
        assert_eq!(
            normalize(&game, "en", &["us"]).release_date.as_deref(),
            Some("19910623T000000")
        );
        assert_eq!(es_date("1994-03").as_deref(), Some("19940301T000000"));
        for bad in ["", "91", "1994-13", "1994-02-40", "abcd", "0000"] {
            assert_eq!(es_date(bad), None, "{bad}");
        }
        assert_eq!(
            rating(&serde_json::json!({"note":{"text":"20"}})).as_deref(),
            Some("1")
        );
        assert_eq!(rating(&serde_json::json!({"note":{"text":"25"}})), None);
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
