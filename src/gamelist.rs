//! Patch only managed XML spans. Keep comments, attributes and foreign fields intact.
use crate::{
    export::{GameEntry, relative, render},
    roms::safe,
    storage::{Keep, folder_label, prune},
};
use roxmltree::{Document, Node};
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
const MAX: usize = 32 * 1024 * 1024;

fn parse(xml: &str) -> io::Result<Document<'_>> {
    if xml.len() > MAX {
        return Err(io::Error::other("Gamelist exceeds 32 MiB"));
    }
    let doc = Document::parse_with_options(
        xml,
        roxmltree::ParsingOptions {
            nodes_limit: 500_000,
            ..Default::default()
        },
    )
    .map_err(|_| io::Error::other("Invalid or oversized gamelist XML"))?;
    if !doc.root_element().has_tag_name("gameList") {
        return Err(io::Error::other("Expected gameList root"));
    }
    Ok(doc)
}

/// Resolve an existing `<path>` to the key used for ROMs in this system folder.
/// Other tools such as Skyscraper write absolute paths like
/// `/userdata/roms/gba/game.zip`. Those resolve through their `/roms/<folder>/` part.
fn key(path: &str, folder: Option<&str>) -> Option<String> {
    if let Ok(key) = relative(path) {
        return Some(key);
    }
    let folder = folder?;
    let normalized = path.replace('\\', "/");
    let marker = format!("/roms/{folder}/");
    let start = normalized.find(&marker)? + marker.len();
    relative(&normalized[start..]).ok()
}

/// Map resolvable game paths to their nodes. Entries that cannot be resolved,
/// or that have several paths, stay in the document untouched. When a path is
/// listed twice, only the first entry is managed.
fn games<'a>(doc: &'a Document<'a>, folder: Option<&str>) -> BTreeMap<String, Node<'a, 'a>> {
    let mut map = BTreeMap::new();
    for node in doc
        .root_element()
        .children()
        .filter(|n| n.tag_name().namespace().is_none() && n.has_tag_name("game"))
    {
        let mut paths = node
            .children()
            .filter(|n| n.tag_name().namespace().is_none() && n.has_tag_name("path"));
        let (Some(path), None) = (paths.next().and_then(|n| n.text()), paths.next()) else {
            continue;
        };
        if let Some(key) = key(path.trim(), folder) {
            map.entry(key).or_insert(node);
        }
    }
    map
}

/// Raw `<path>` values of entries that can't be resolved for this folder.
pub fn unresolved(xml: &str, folder: Option<&str>) -> io::Result<Vec<String>> {
    Ok(unresolved_in(&parse(xml)?, folder))
}

fn unresolved_in(doc: &Document, folder: Option<&str>) -> Vec<String> {
    let mut result = Vec::new();
    for node in doc
        .root_element()
        .children()
        .filter(|n| n.tag_name().namespace().is_none() && n.has_tag_name("game"))
    {
        let paths: Vec<_> = node
            .children()
            .filter(|n| n.tag_name().namespace().is_none() && n.has_tag_name("path"))
            .filter_map(|n| n.text())
            .map(str::trim)
            .collect();
        if paths.len() != 1 || key(paths[0], folder).is_none() {
            result.extend(paths.into_iter().map(str::to_owned));
        }
    }
    result
}

/// [`index_in`] and [`unresolved`] from one parse.
pub fn survey(xml: &str, folder: Option<&str>) -> io::Result<(Index, Vec<String>)> {
    let doc = parse(xml)?;
    Ok((index_doc(&doc, folder), unresolved_in(&doc, folder)))
}

/// Whether an unresolved path probably names the ROM with this key, judged by the
/// key's trailing components. A false match only skips a game; it never edits one.
pub fn shadows(path: &str, key: &str) -> bool {
    let Some(rest) = key.strip_prefix("./") else {
        return false;
    };
    path.trim()
        .replace('\\', "/")
        .ends_with(&format!("/{rest}"))
}

pub type Index = HashMap<String, HashMap<String, String>>;

pub fn index(xml: &str) -> io::Result<Index> {
    index_in(xml, None)
}

/// Like [`index`], also resolving absolute paths that pass through `/roms/<folder>/`.
pub fn index_in(xml: &str, folder: Option<&str>) -> io::Result<Index> {
    Ok(index_doc(&parse(xml)?, folder))
}

fn index_doc(doc: &Document, folder: Option<&str>) -> Index {
    games(doc, folder)
        .into_iter()
        .map(|(key, n)| {
            let fields = n
                .children()
                .filter(|f| f.is_element() && f.tag_name().namespace().is_none())
                .filter_map(|f| {
                    // `<scrap name="ScreenScraper" date="…"/>` is indexed as `scrap:ScreenScraper`.
                    if f.has_tag_name("scrap") {
                        return Some((
                            format!("scrap:{}", f.attribute("name")?),
                            f.attribute("date")?.to_owned(),
                        ));
                    }
                    Some((f.tag_name().name().to_owned(), f.text()?.trim().to_owned()))
                })
                .collect();
            (key, fields)
        })
        .collect()
}

pub fn merge(original: &str, entries: &[GameEntry], replace: bool) -> io::Result<String> {
    merge_with(original, None, entries, |_, _| replace)
}
pub(crate) fn merge_with(
    original: &str,
    folder: Option<&str>,
    entries: &[GameEntry],
    replace: impl Fn(&str, &str) -> bool,
) -> io::Result<String> {
    let doc = parse(original)?;
    let existing = games(&doc, folder);
    let additions = render(entries)?;
    let updates = parse(&additions)?;
    let mut edits = Vec::new();
    let mut append = String::new();
    for (path, new) in games(&updates, None) {
        let Some(old) = existing.get(&path) else {
            append.push_str(&additions[new.range()]);
            append.push('\n');
            continue;
        };
        let mut extra = String::new();
        for field in new
            .children()
            .filter(|n| n.is_element() && !n.has_tag_name("path"))
        {
            let tag = field.tag_name().name();
            let fragment = &additions[field.range()];
            // Scrape markers are matched by scraper name and always refreshed.
            let marker = tag == "scrap";
            if let Some(prev) = old.children().find(|n| {
                n.tag_name().namespace().is_none()
                    && n.has_tag_name(tag)
                    && (!marker || n.attribute("name") == field.attribute("name"))
            }) {
                let editable = if marker {
                    prev.children().all(|n| n.is_text())
                } else {
                    prev.text()
                        .is_none_or(|v| v.trim().is_empty() || replace(tag, v.trim()))
                        && prev.attributes().len() == 0
                        && prev.children().all(|n| n.is_text())
                };
                if editable {
                    edits.push((prev.range(), fragment.to_owned()));
                }
            } else {
                extra.push_str(fragment);
            }
        }
        if !extra.is_empty() {
            let end = old.range().start
                + original[old.range()]
                    .rfind("</")
                    .ok_or_else(|| io::Error::other("Missing game closing tag"))?;
            edits.push((end..end, extra));
        }
    }
    if !append.is_empty() {
        let root = doc.root_element().range();
        let xml = &original[root.clone()];
        if xml.ends_with("/>") {
            edits.push((root.end - 2..root.end, format!(">{append}</gameList>")))
        } else {
            let pos = root.start
                + xml
                    .rfind("</")
                    .ok_or_else(|| io::Error::other("Missing closing tag"))?;
            edits.push((pos..pos, append))
        }
    }
    edits.sort_by_key(|(r, _)| r.start);
    let mut output = String::new();
    let mut cursor = 0;
    for (range, text) in edits {
        output.push_str(&original[cursor..range.start]);
        output.push_str(&text);
        cursor = range.end;
    }
    output.push_str(&original[cursor..]);
    parse(&output)?;
    Ok(output)
}

pub fn read(dir: &Path) -> io::Result<Option<String>> {
    if !safe(dir) {
        return Err(io::Error::other("Unsafe system directory"));
    }
    let path = dir.join("gamelist.xml");
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.is_file() && safe(&path) => {}
        _ => return Err(io::Error::other("Unsafe gamelist path")),
    }
    let mut xml = String::new();
    File::open(path)?
        .take(MAX as u64 + 1)
        .read_to_string(&mut xml)?;
    parse(&xml)?;
    Ok(Some(xml))
}

/// Where the previous `gamelist.xml` is copied before it is replaced.
#[derive(Clone, Debug, Default)]
pub struct Backups {
    /// `<dir>/<folder label>/gamelist-<local time>.xml`, keeping the newest
    /// `keep`. Empty keeps an unpruned `gamelist-*.bak` next to the gamelist;
    /// the desktop app always sets a folder.
    pub dir: PathBuf,
    pub keep: Keep,
}

/// A staged new document is `.gamelist-staging-*.tmp`, so a leftover from an
/// interrupted write is never mistaken for a backup.
fn stage(dir: &Path, xml: &str, prefix: &str, suffix: &str) -> io::Result<tempfile::NamedTempFile> {
    let mut temp = tempfile::Builder::new()
        .prefix(prefix)
        .suffix(suffix)
        .tempfile_in(dir)?;
    temp.write_all(xml.as_bytes())?;
    temp.as_file().sync_all()?;
    Ok(temp)
}

/// Writes and syncs the backup of `xml` (the gamelist of system folder `dir`)
/// before anything is replaced. A failure here stops the write.
fn back_up(backups: &Backups, dir: &Path, xml: &str) -> io::Result<PathBuf> {
    if backups.dir.as_os_str().is_empty() {
        let (_, path) = stage(dir, xml, "gamelist-", ".bak")?
            .keep()
            .map_err(|e| e.error)?;
        return Ok(path);
    }
    let folder = backups.dir.join(folder_label(dir));
    std::fs::create_dir_all(&folder)?;
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    let mut n = 1;
    let (path, mut file) = loop {
        let name = if n == 1 {
            format!("gamelist-{stamp}.xml")
        } else {
            format!("gamelist-{stamp}_{n}.xml")
        };
        let path = folder.join(name);
        match File::create_new(&path) {
            Ok(file) => break (path, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 100 => n += 1,
            Err(e) => return Err(e),
        }
    };
    file.write_all(xml.as_bytes())?;
    file.sync_all()?;
    // Pruning only tidies up; a failure must not stop the scrape.
    let _ = prune(&folder, "gamelist-", ".xml", backups.keep);
    Ok(path)
}

pub fn commit(
    dir: &Path,
    before: Option<&str>,
    after: &str,
    backups: &Backups,
) -> io::Result<Option<PathBuf>> {
    parse(after)?;
    if !safe(dir) {
        return Err(io::Error::other("Unsafe directory"));
    }
    let target = dir.join("gamelist.xml");
    // Keep an independent stable lock inode across replacement. Windows can
    // refuse to replace a file with an outstanding open handle, even our own.
    // Leave the empty lock file in place. The OS releases its lock on exit.
    let lock_path = dir.join(".retroloom.lock");
    let lock = match File::create_new(&lock_path) {
        Ok(file) => file,
        Err(e)
            if e.kind() == io::ErrorKind::AlreadyExists
                && safe(&lock_path)
                && lock_path.is_file() =>
        {
            File::open(&lock_path)?
        }
        Err(e) => return Err(e),
    };
    lock.try_lock()
        .map_err(|_| io::Error::other("Another export is in progress"))?;
    let temp = stage(dir, after, ".gamelist-staging-", ".tmp")?;
    if let Some(old) = before {
        let contents =
            read(dir)?.ok_or_else(|| io::Error::other("Gamelist disappeared. Scan again."))?;
        if contents != old {
            return Err(io::Error::other("Gamelist changed. Scan again."));
        }
        if old == after {
            return Ok(None);
        }
        let backup = back_up(backups, dir, old)?;
        temp.persist(&target).map_err(|e| e.error)?;
        Ok(Some(backup))
    } else {
        temp.persist_noclobber(target).map_err(|e| e.error)?;
        Ok(None)
    }
}
