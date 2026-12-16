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

fn compare(a: &Row, b: &Row, field: Field) -> Option<Ordering> {
    let (x, y) = (raw(a, field)?, raw(b, field)?);
    Some(match field {
        Field::Rating => rating(x)?.partial_cmp(&rating(y)?)?,
        // Dates sort as text; players numerically by their first number ("1-2").
        Field::Players => {
            let first = |v: &str| {
                v.split(|c: char| !c.is_ascii_digit())
                    .find(|s| !s.is_empty())
                    .and_then(|s| s.parse::<u32>().ok())
            };
            first(x).cmp(&first(y))
        }
        _ => x.to_lowercase().cmp(&y.to_lowercase()),
    })
}

/// Sort `indices` by `field`. Rows without a value come last in either direction;
/// ties keep filename order.
pub fn sort(indices: &mut [usize], rows: &[Row], field: Field, descending: bool) {
    indices.sort_by(|&a, &b| {
        let (ra, rb) = (&rows[a], &rows[b]);
        let has = |r: &Row| raw(r, field).is_some();
        let order = match (has(ra), has(rb)) {
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            (false, false) => Ordering::Equal,
            (true, true) => {
                let order = compare(ra, rb, field).unwrap_or(Ordering::Equal);
                if descending { order.reverse() } else { order }
            }
        };
        order.then_with(|| ra.filename.to_lowercase().cmp(&rb.filename.to_lowercase()))
    });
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
            image: None,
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
