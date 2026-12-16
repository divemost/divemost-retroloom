//! Sorting, filtering and display of scraped library fields.
use super::Row;
use std::{cmp::Ordering, collections::BTreeMap};

/// A column the library can be sorted or filtered by.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, serde::Serialize, serde::Deserialize)]
pub enum Field {
    #[default]
    Filename,
    Title,
    System,
    Developer,
    Publisher,
    Genre,
    Released,
    Rating,
    Players,
}

impl Field {
    pub const ALL: [Field; 9] = [
        Field::Title,
        Field::Filename,
        Field::System,
        Field::Developer,
        Field::Publisher,
        Field::Genre,
        Field::Released,
        Field::Rating,
        Field::Players,
    ];
    /// Fields worth filtering by: shared values, not unique names.
    pub const FILTERS: [Field; 6] = [
        Field::Genre,
        Field::Publisher,
        Field::Developer,
        Field::Released,
        Field::Rating,
        Field::Players,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Field::Filename => "ROM file",
            Field::Title => "Title",
            Field::System => "System",
            Field::Developer => "Developer",
            Field::Publisher => "Publisher",
            Field::Genre => "Genre",
            Field::Released => "Release date",
            Field::Rating => "Rating",
            Field::Players => "Players",
        }
    }

    /// The `gamelist.xml` tag the field is read from.
    pub fn tag(self) -> Option<&'static str> {
        match self {
            Field::Title => Some("name"),
            Field::Developer => Some("developer"),
            Field::Publisher => Some("publisher"),
            Field::Genre => Some("genre"),
            Field::Released => Some("releasedate"),
            Field::Rating => Some("rating"),
            Field::Players => Some("players"),
            Field::Filename | Field::System => None,
        }
    }

    /// Filter values group dates by year.
    pub fn filter_label(self) -> &'static str {
        match self {
            Field::Released => "Release year",
            other => other.label(),
        }
    }
}

/// Tags copied from `gamelist.xml` into each library row.
pub const TAGS: [&str; 7] = [
    "name",
    "developer",
    "publisher",
    "genre",
    "releasedate",
    "rating",
    "players",
];

fn raw(row: &Row, field: Field) -> Option<&str> {
    match field {
        Field::Filename => Some(row.filename.as_str()),
        Field::System => Some(row.rom.system.as_str()),
        other => row
            .meta
            .get(other.tag()?)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty()),
    }
}

fn rating(value: &str) -> Option<f64> {
    value
        .parse::<f64>()
        .ok()
        .filter(|r| (0.0..=1.0).contains(r))
}

/// `19910623T000000` to `1991-06-23`.
fn date(value: &str) -> Option<String> {
    let digits = value
        .get(..8)
        .filter(|d| d.bytes().all(|b| b.is_ascii_digit()))?;
    Some(format!(
        "{}-{}-{}",
        &digits[..4],
        &digits[4..6],
        &digits[6..8]
    ))
}

/// What the list shows for a field.
pub fn display(row: &Row, field: Field) -> Option<String> {
    let value = raw(row, field)?;
    Some(match field {
        Field::System => value.to_uppercase(),
        Field::Released => date(value).unwrap_or_else(|| value.to_owned()),
        Field::Rating => {
            // EmulationStation stores 0–1; show the five-star scale in halves.
            let stars = (rating(value)? * 10.0).round() / 2.0;
            format!("{stars}/5")
        }
        _ => value.to_owned(),
    })
}

/// The value a filter matches: the displayed value, or the year for dates.
pub fn filter_value(row: &Row, field: Field) -> Option<String> {
    match field {
        Field::Released => display(row, field).map(|d| d.chars().take(4).collect()),
        other => display(row, other),
    }
}

/// Distinct filter values among `indices` with their counts, alphabetically
/// (dates and ratings newest or highest first).
pub fn values(rows: &[Row], indices: &[usize], field: Field) -> Vec<(String, usize)> {
    let mut counts = BTreeMap::new();
    for &i in indices {
        if let Some(value) = filter_value(&rows[i], field) {
            *counts.entry(value).or_insert(0) += 1;
        }
    }
    let mut list: Vec<_> = counts.into_iter().collect();
    if matches!(field, Field::Released | Field::Rating) {
        list.reverse();
    } else {
        list.sort_by_cached_key(|(value, _)| value.to_lowercase());
    }
    list
}

/// Whether the search text matches a row's filename, title, developer,
/// publisher or genre. `query` must already be lowercase.
pub fn search(row: &Row, query: &str) -> bool {
    query.is_empty()
        || [
            Field::Filename,
            Field::Title,
            Field::Developer,
            Field::Publisher,
            Field::Genre,
        ]
        .iter()
        .filter_map(|f| raw(row, *f))
        .any(|v| v.to_lowercase().contains(query))
}

/// What a row sorts by: numbers for ratings and player counts, else lowercase text.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Number(u64),
    Text(String),
}

fn key(row: &Row, field: Field) -> Option<Key> {
    let value = raw(row, field)?;
    Some(match field {
        Field::Rating => Key::Number((rating(value)? * 1_000_000.0).round() as u64),
        // Players sort by their first number ("1-2" as 1); dates sort as text.
        Field::Players => Key::Number(
            value
                .split(|c: char| !c.is_ascii_digit())
                .find(|s| !s.is_empty())
                .and_then(|s| s.parse::<u64>().ok())
                .map_or(0, |n| n + 1),
        ),
        _ => Key::Text(value.to_lowercase()),
    })
}

/// Sort `indices` by `field`. Rows without a value come last in either direction;
/// ties keep filename order. Each row's key is worked out once.
pub fn sort(indices: &mut [usize], rows: &[Row], field: Field, descending: bool) {
    let mut keyed: Vec<_> = indices
        .iter()
        .map(|&i| (key(&rows[i], field), rows[i].filename.to_lowercase(), i))
        .collect();
    keyed.sort_by(|(a, file_a, _), (b, file_b, _)| {
        match (a, b) {
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
            (Some(a), Some(b)) if descending => b.cmp(a),
            (Some(a), Some(b)) => a.cmp(b),
        }
        .then_with(|| file_a.cmp(file_b))
    });
    for (slot, (_, _, i)) in indices.iter_mut().zip(keyed) {
        *slot = i;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use retroloom::roms::Rom;

    fn row(file: &str, meta: &[(&'static str, &str)]) -> Row {
        Row {
            rom: Rom {
                system: "gba".into(),
                path: file.into(),
            },
            filename: file.into(),
            title: String::new(),
            art: Vec::new(),
            ticked: false,
            meta: meta.iter().map(|(k, v)| (*k, v.to_string())).collect(),
        }
    }

    #[test]
    fn sorts_with_missing_values_last() {
        let rows = vec![
            row("c.gba", &[("publisher", "Nintendo"), ("rating", "0.9")]),
            row("a.gba", &[("publisher", "capcom"), ("rating", "0.75")]),
            row("b.gba", &[]),
        ];
        let mut order = vec![0, 1, 2];
        sort(&mut order, &rows, Field::Publisher, false);
        assert_eq!(order, [1, 0, 2]);
        sort(&mut order, &rows, Field::Publisher, true);
        assert_eq!(order, [0, 1, 2]);
        sort(&mut order, &rows, Field::Rating, true);
        assert_eq!(order, [0, 1, 2]);
        sort(&mut order, &rows, Field::Filename, false);
        assert_eq!(order, [1, 2, 0]);
    }

    #[test]
    fn displays_dates_ratings_and_filter_years() {
        let r = row(
            "a.gba",
            &[
                ("releasedate", "19910623T000000"),
                ("rating", "0.75"),
                ("players", "1-2"),
            ],
        );
        assert_eq!(display(&r, Field::Released).as_deref(), Some("1991-06-23"));
        assert_eq!(filter_value(&r, Field::Released).as_deref(), Some("1991"));
        assert_eq!(display(&r, Field::Rating).as_deref(), Some("4/5"));
        assert_eq!(display(&r, Field::System).as_deref(), Some("GBA"));
        assert_eq!(display(&r, Field::Genre), None);
        assert_eq!(display(&row("x", &[("rating", "7")]), Field::Rating), None);
    }

    #[test]
    fn values_count_and_search_covers_scraped_fields() {
        let rows = vec![
            row("a.gba", &[("genre", "Platform")]),
            row("b.gba", &[("genre", "platform")]),
            row(
                "c.gba",
                &[("genre", "Platform"), ("developer", "Intelligent Systems")],
            ),
        ];
        assert_eq!(
            values(&rows, &[0, 1, 2], Field::Genre),
            [("Platform".to_string(), 2), ("platform".to_string(), 1)]
        );
        assert!(search(&rows[2], "intelligent"));
        assert!(!search(&rows[0], "intelligent"));
    }
}
