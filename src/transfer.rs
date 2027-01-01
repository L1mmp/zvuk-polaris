//! Match the complete file before writing to any destination.
mod playlists;
pub mod report;
use super::api::{Api, Page, Result};
use regex::Regex;
use report::Report;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use unicode_normalization::UnicodeNormalization;

#[derive(Default, Debug, Clone)]
pub struct Progress {
    pub stage: &'static str,
    pub total: usize,
    pub processed: usize,
    pub added: usize,
    pub created: usize,
    pub moved: usize,
    pub existing: usize,
    pub skipped: usize,
    pub duplicates: usize,
    pub cancelled: bool,
    pub current: String,
}

fn norm(s: &str) -> String {
    s.nfc()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn title(s: &str) -> String {
    norm(s).replace(['’', '‘'], "'").replace(['–', '—'], "-")
}

fn alternative(s: &str) -> bool {
    static ALT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)remix|ремикс|(?:^|[^\p{L}\d])(?:re[\s-]?mix(?:es|ed)?|rmx|микс|mix(?:es)?|mash[\s-]?up|bootleg|nightcore|slowed|sped[\s-]?up|speed[\s-]?up|rework|karaoke|tribute|караоке|кавер|cover(?:s)?|backing track|instrumental version|ускоренная|замедленная)(?:$|[^\p{L}\d])"
    ).unwrap()
    });
    ALT.is_match(s)
}

fn credits(s: &str) -> (&str, &str) {
    static FEAT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(.+?)\s*[\[(](?:feat\.?|ft\.?|with|featuring)\s+([^()\[\]]+)[\])]$")
            .unwrap()
    });
    match FEAT.captures(s) {
        Some(c) => {
            let (_, [main, guests]) = c.extract();
            (main.trim(), guests.trim())
        }
        None => (s, ""),
    }
}

struct Row {
    name: String,
    title: String,
    artist: String,
    albums: Vec<String>,
    numbers: Vec<usize>,
}

impl Row {
    fn query(&self) -> String {
        format!("{} {}", self.artist, credits(&self.title).0)
    }
    fn eligible(&self) -> bool {
        !self.artist.is_empty() && !self.title.is_empty() && !alternative(&self.title)
    }
    fn accepts(&self, track: &Track) -> bool {
        if !track.artists.contains(&self.artist) {
            return false;
        }
        if self.title == track.title {
            return true;
        }
        let (main, guests) = credits(&self.title);
        let (other, other_guests) = credits(&track.title);
        if guests.is_empty()
            || main != other
            || (!other_guests.is_empty() && guests != other_guests)
        {
            return false;
        }
        static SEP: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\s*(?:,|&|\band\b)\s*").unwrap());
        let has = |name: &str| track.artists.iter().any(|a| a == name);
        has(guests) || SEP.split(guests).all(has)
    }
}

pub struct Group {
    pub name: String,
    pub count: usize,
    indices: Vec<usize>,
}
pub struct Preview {
    pub groups: Vec<Group>,
    pub count: usize,
    pub columns: String,
    rows: Vec<Row>,
}
#[cfg(test)]
fn parse(data: &[u8]) -> Result<Vec<Row>> {
    Ok(preview(data)?.rows)
}

fn preview(data: &[u8]) -> Result<Preview> {
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    let mut delimiter = b',';
    let header = data.split(|b| *b == b'\n').next().unwrap_or_default();
    for d in *b";\t" {
        if header.contains(&d) && !header.contains(&b',') {
            delimiter = d;
        }
    }
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .trim(csv::Trim::All)
        .from_reader(data);
    let headers = reader
        .headers()
        .map_err(|_| "Не удалось прочитать заголовок CSV в UTF-8.")?;
    // Prefer explicit song/artist columns to a generic title in the same file.
    let fields: Vec<_> = headers
        .iter()
        .map(|name| norm(&name.replace(['_', '-'], " ")))
        .collect();
    let column = |names: &[&str]| {
        names
            .iter()
            .find_map(|name| fields.iter().position(|v| v == name))
    };
    let missing =
        "Нужны Song Name и Artist Name, Track Name и Artist Name или Название и Исполнитель.";
    let track = column(&[
        "song name",
        "track name",
        "song title",
        "track title",
        "songname",
        "trackname",
        "название трека",
        "название песни",
        "название",
        "трек",
        "title",
        "song",
        "track",
    ])
    .ok_or(missing)?;
    let artist = column(&[
        "artist name",
        "artist name(s)",
        "artist names",
        "artistname",
        "исполнитель",
        "артист",
        "artist",
        "artists",
    ])
    .ok_or(missing)?;
    let album = column(&["album name", "album title", "albumname", "альбом", "album"]);
    let playlist = column(&[
        "playlist name",
        "playlistname",
        "playlist title",
        "название плейлиста",
        "имя плейлиста",
        "плейлист",
        "playlist",
    ]);
    let columns = [Some(track), Some(artist), album, playlist]
        .into_iter()
        .flatten()
        .map(|i| headers[i].to_owned())
        .collect::<Vec<_>>()
        .join("  ·  ");
    let mut group_ids = HashMap::new();
    let mut groups: Vec<Group> = vec![];
    let mut positions = HashMap::new();
    let mut rows: Vec<Row> = vec![];
    for (i, record) in reader.records().enumerate() {
        let r = record.map_err(|_| {
            format!(
                "Ошибка в записи CSV № {}. Проверьте столбцы и UTF-8.",
                i + 1
            )
        })?;
        let name = playlist.map(|i| r[i].trim()).unwrap_or_default();
        let group = *group_ids.entry(norm(name)).or_insert_with(|| {
            groups.push(Group {
                name: name.to_owned(),
                count: 0,
                indices: vec![],
            });
            groups.len() - 1
        });
        groups[group].count += 1;
        let key = (group, norm(&r[track]), norm(&r[artist]));
        let index = *positions.entry(key).or_insert_with(|| {
            groups[group].indices.push(rows.len());
            rows.push(Row {
                name: format!("{} — {}", &r[artist], &r[track]),
                artist: norm(&r[artist]),
                title: title(&r[track]),
                albums: vec![],
                numbers: vec![],
            });
            rows.len() - 1
        });
        rows[index].numbers.push(i + 1);
        rows[index]
            .albums
            .push(album.map(|a| title(&r[a])).unwrap_or_default());
    }
    if rows.is_empty() {
        return Err("Нет записей для импорта.".into());
    }
    Ok(Preview {
        groups,
        count: count(&rows),
        columns,
        rows,
    })
}

pub fn inspect(path: &Path) -> Result<Preview> {
    use std::io::Read;
    const LIMIT: usize = 32 * 1024 * 1024;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take((LIMIT + 1) as u64).read_to_end(&mut bytes))
        .map_err(|_| "Не удалось открыть выбранный CSV.")?;
    if bytes.len() > LIMIT {
        return Err("Размер CSV превышает 32 МиБ.".into());
    }
    preview(&bytes)
}

fn count(rows: &[Row]) -> usize {
    rows.iter().map(|r| r.albums.len()).sum()
}

struct Track {
    id: String,
    title: String,
    artists: Vec<String>,
    album: String,
}

impl Track {
    fn candidate(v: &Value) -> Option<Self> {
        let id = match &v["id"] {
            Value::String(s) => s.clone(),
            n => n.as_u64()?.to_string(),
        };
        let name = title(v["title"].as_str()?);
        let album = title(v["release"]["title"].as_str().unwrap_or_default());
        static LIVE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?:^|\s)live (?:at|from|in)(?:\s|$)").unwrap());
        if id.is_empty()
            || !id.bytes().all(|b| b.is_ascii_digit())
            || name.is_empty()
            || v["availability"] != 2
            || alternative(&name)
            || alternative(&album)
            || LIVE.is_match(&album)
        {
            return None;
        }
        let artists = v["artists"]
            .as_array()?
            .iter()
            .filter_map(|a| a["title"].as_str())
            .map(norm)
            .collect();
        Some(Self {
            id,
            title: name,
            artists,
            album,
        })
    }
}

fn candidates(items: &Value) -> Result<Vec<Track>> {
    let mut seen = HashSet::new();
    Ok(items
        .as_array()
        .ok_or("Звук не вернул список треков.")?
        .iter()
        .filter_map(Track::candidate)
        .filter(|t| seen.insert(t.id.clone()))
        .collect())
}

#[derive(Clone)]
enum Match {
    Missing,
    Ambiguous,
    Found(String),
}

fn choose(row: &Row, tracks: &[Track]) -> Match {
    let all: Vec<_> = tracks.iter().filter(|t| row.accepts(t)).collect();
    let same: Vec<_> = all
        .iter()
        .filter(|t| !t.album.is_empty() && row.albums.contains(&t.album))
        .copied()
        .collect();
    match if same.is_empty() {
        all.as_slice()
    } else {
        same.as_slice()
    } {
        [] => Match::Missing,
        [t] => Match::Found(t.id.clone()),
        _ => Match::Ambiguous,
    }
}

const FIELDS: &str = "id title availability artists{title} release{title}";

fn search(api: &Api, rows: &[Row], batch: &[usize]) -> Result<Vec<Match>> {
    match_batch(rows, batch, |queries, limit| {
        find_tracks(api, queries, limit)
    })
}

// Zvuk sometimes ranks the artist's popular tracks above the named release.
// Retry only misses, keeping exactly the same title, credit and album checks.
fn match_batch(
    rows: &[Row],
    batch: &[usize],
    mut fetch: impl FnMut(&[String], usize) -> Result<Vec<Vec<Track>>>,
) -> Result<Vec<Match>> {
    let queries: Vec<_> = batch.iter().map(|&index| rows[index].query()).collect();
    let results = fetch(&queries, 20)?;
    let mut matched = Vec::with_capacity(batch.len());
    let mut retry = vec![];
    let mut slots = vec![];
    for (pos, &index) in batch.iter().enumerate() {
        let row = &rows[index];
        let choice = choose(row, &results[pos]);
        if matches!(choice, Match::Missing) {
            let name = credits(&row.title).0;
            let slot = retry.iter().position(|q| q == name).unwrap_or_else(|| {
                retry.push(name.to_owned());
                retry.len() - 1
            });
            slots.push((pos, slot));
        }
        matched.push(choice);
    }
    if !retry.is_empty() {
        let results = fetch(&retry, 50)?;
        for (pos, slot) in slots {
            matched[pos] = choose(&rows[batch[pos]], &results[slot]);
        }
    }
    Ok(matched)
}

fn find_tracks(api: &Api, queries: &[String], limit: usize) -> Result<Vec<Vec<Track>>> {
    let mut vars = json!({});
    let mut args = vec![];
    let mut fields = vec![];
    for (i, q) in queries.iter().enumerate() {
        vars[format!("q{i}")] = Value::String(q.clone());
        args.push(format!("$q{i}:String"));
        fields.push(format!(
            "s{i}:search(query:$q{i}){{tracks(limit:{limit}){{items{{{FIELDS}}}}}}}"
        ));
    }
    let query = format!(
        "query FindTracks({}){{{}}}",
        args.join(","),
        fields.join(" ")
    );
    let data = api.query(&query, vars)?;
    (0..queries.len())
        .map(|i| candidates(&data[format!("s{i}")]["tracks"]["items"]))
        .collect()
}

fn skip_reason(row: &Row, m: &Match) -> &'static str {
    match m {
        Match::Found(_) => report::DUPLICATE,
        Match::Ambiguous => "Несколько совпадений",
        Match::Missing if row.title.is_empty() => "Нет названия трека",
        Match::Missing if row.artist.is_empty() => "Нет исполнителя",
        Match::Missing if alternative(&row.title) => "Ремикс, кавер или другая версия",
        Match::Missing => "Нет точного доступного совпадения",
    }
}
// Keep the first CSV occurrence of duplicate IDs, then apply oldest first.
fn plan(
    indices: &[usize],
    matches: &[Match],
    progress: &mut Progress,
    mut skip: impl FnMut(usize, &Match),
) -> Vec<(usize, String)> {
    let mut seen = HashSet::new();
    let mut order = vec![];
    for &i in indices {
        match &matches[i] {
            Match::Found(id) if seen.insert(id.clone()) => order.push((i, id.clone())),
            other => {
                if matches!(other, Match::Found(_)) {
                    progress.duplicates += 1;
                } else {
                    progress.skipped += 1;
                }
                skip(i, other);
            }
        }
    }
    order.reverse();
    order
}

trait Favorites {
    fn ids(&self) -> Result<Vec<String>>;
    fn write(&self, id: &str, reorder: bool) -> Result<()>;
}

impl Favorites for Api {
    fn ids(&self) -> Result<Vec<String>> {
        self.collection(&Page::Favorites)
    }
    fn write(&self, id: &str, reorder: bool) -> Result<()> {
        if !reorder {
            let result = self.query(
                "mutation addItemToCollection($id: ID, $type: CollectionItemType) {
                    collection { addItemV1(id:$id,type:$type){collectionSubtype} }
                }",
                json!({"id":id,"type":"track"}),
            )?;
            if result["collection"]["addItemV1"]["collectionSubtype"] != "main" {
                return Err("Не подтверждено добавление в Любимое.".into());
            }
            return Ok(());
        }
        // Both operations are in one request. A partial response still needs
        // reconciliation because a server can execute just the first field.
        let response = self.query(
            "mutation ReorderTrack($id: ID, $type: CollectionItemType) {
                drop: collection { removeItem(id:$id,type:$type) }
                restore: collection { addItemV1(id:$id,type:$type) { collectionSubtype } }
            }",
            json!({"id":id,"type":"track"}),
        )?;
        if response["drop"].is_null()
            || response["restore"]["addItemV1"]["collectionSubtype"] != "main"
        {
            return Err("Не подтверждён перенос трека вверх.".into());
        }
        Ok(())
    }
}

fn commit(
    store: &impl Favorites,
    id: &str,
    reorder: bool,
    delay: impl Fn(),
) -> Result<Vec<String>> {
    let response = store.write(id, reorder);
    delay();
    let mut ids = match store.ids() {
        Ok(ids) => ids,
        Err(e) if reorder => {
            // A disconnected client cannot know whether removal succeeded.
            if response.is_err() && store.write(id, false).is_err() {
                return Err(format!(
                    "Не удалось проверить возврат лайка {id}. Проверьте Любимое. {e}"
                ));
            }
            return Err(e);
        }
        Err(e) => return Err(e),
    };
    if reorder && !ids.iter().any(|v| v == id) {
        // Never honor cancellation between removal and restoration.
        let restore = store.write(id, false);
        delay();
        ids = store
            .ids()
            .map_err(|e| format!("Проверьте возврат лайка {id}. {e}"))?;
        if !ids.iter().any(|v| v == id) {
            return Err(format!(
                "Не удалось вернуть лайк {id}. {}",
                restore.err().unwrap_or_default()
            ));
        }
    }
    if ids.first().is_none_or(|v| v != id) {
        response?;
        return Err("Звук не подтвердил первую позицию. Импорт остановлен.".into());
    }
    Ok(ids)
}

fn audit(baseline: &[String], confirmed: &[&str], actual: &[String]) -> Result<()> {
    let present: HashSet<_> = actual.iter().collect();
    if baseline.iter().any(|id| !present.contains(id)) {
        return Err("Состав Любимого изменился. Проверьте исходные лайки.".into());
    }
    let selected: HashSet<_> = confirmed.iter().copied().collect();
    if !actual
        .iter()
        .map(String::as_str)
        .filter(|id| selected.contains(id))
        .eq(confirmed.iter().rev().copied())
    {
        return Err("Звук не подтвердил порядок добавленных треков.".into());
    }
    Ok(())
}

fn stopped(mut p: Progress) -> Result<Progress> {
    p.cancelled = true;
    p.stage = "Остановлено";
    p.current.clear();
    Ok(p)
}

pub fn run(
    api: &Api,
    file: Preview,
    reorder: bool,
    cancel: &AtomicBool,
    details: &mut Report,
    mut report: impl FnMut(Progress),
) -> Result<Progress> {
    if api.guest {
        return Err("Сначала войдите в Звук.".into());
    }
    let cancelled = || cancel.load(Ordering::Acquire);
    *details = Report::new(&file);
    let rows = file.rows;
    let total = count(&rows);
    let mut p = Progress {
        stage: "Проверка Любимого",
        total,
        duplicates: total - rows.len(),
        ..Default::default()
    };
    report(p.clone());
    if cancelled() {
        return stopped(p);
    }
    let baseline = api.ids()?;
    let mut library = vec![];
    let query = format!("query getTracks($ids:[ID!]!){{getTracks(ids:$ids){{{FIELDS}}}}}");
    p.total = baseline.len();
    for batch in baseline.chunks(50) {
        if cancelled() {
            return stopped(p);
        }
        let data = api.query(&query, json!({"ids":batch}))?;
        library.extend(candidates(&data["getTracks"])?);
        p.processed += batch.len();
        report(p.clone());
    }
    p.total = total;
    p.processed = 0;
    p.stage = "Поиск";
    let mut matches: Vec<_> = rows.iter().map(|_| Match::Missing).collect();
    let mut todo = vec![];
    let mut searches = HashMap::new();
    let mut related = vec![vec![]; rows.len()];
    for (index, row) in rows.iter().enumerate().rev() {
        if cancelled() {
            return stopped(p);
        }
        if row.eligible() {
            matches[index] = choose(row, &library);
            if matches!(matches[index], Match::Missing) {
                let first = *searches
                    .entry((&row.title, &row.artist, &row.albums))
                    .or_insert_with(|| {
                        todo.push(index);
                        index
                    });
                related[first].push(index);
                continue;
            }
        }
        p.processed += row.albums.len();
    }
    for (n, batch) in todo.chunks(5).enumerate() {
        if n > 0 {
            for _ in 0..14 {
                if cancelled() {
                    return stopped(p);
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
        p.current.clone_from(&rows[batch[0]].name);
        report(p.clone());
        if cancelled() {
            return stopped(p);
        }
        for (&index, choice) in batch.iter().zip(search(api, &rows, batch)?) {
            for &i in &related[index] {
                matches[i] = choice.clone();
                p.processed += rows[i].albums.len();
            }
        }
        report(p.clone());
    }
    let mut order = vec![];
    let mut lists = vec![];
    for group in file.groups {
        let entries = plan(&group.indices, &matches, &mut p, |i, m| {
            details.records[i].status = skip_reason(&rows[i], m);
        });
        if group.name.is_empty() {
            order = entries;
        } else if !entries.is_empty() {
            lists.push((group.name, entries.into_iter().rev().collect::<Vec<_>>()));
        }
    }
    p.stage = "Плейлисты";
    p.total = order.len() + lists.iter().map(|(_, v)| v.len()).sum::<usize>();
    p.processed = 0;
    p.current.clear();
    report(p.clone());
    if cancelled() {
        return stopped(p);
    }
    if !lists.is_empty() {
        let owned = playlists::owned(api)?;
        for (name, tracks) in lists {
            if cancelled() {
                return stopped(p);
            }
            p.current.clone_from(&name);
            report(p.clone());
            playlists::save(
                api,
                &owned,
                &name,
                &tracks,
                &cancelled,
                |created, batch, existing| {
                    if created {
                        p.created += 1;
                        details.created.push(name.clone());
                    }
                    for &&(i, _) in batch {
                        if existing {
                            p.existing += 1;
                            details.records[i].status = report::EXISTING;
                        } else {
                            p.added += 1;
                            details.records[i].status = report::ADDED;
                        }
                    }
                    p.processed += batch.len();
                    report(p.clone());
                },
            )
            .map_err(|e| format!("«{name}» — {e}"))?;
        }
    }
    if cancelled() {
        return stopped(p);
    }
    p.stage = "Любимое";
    let mut ids = if order.is_empty() {
        baseline.clone()
    } else {
        api.ids()?
    };
    audit(&baseline, &[], &ids)?;
    let mut confirmed = vec![];
    for (index, id) in &order {
        p.current.clone_from(&rows[*index].name);
        report(p.clone());
        if cancelled() {
            return stopped(p);
        }
        let present = ids.contains(id);
        if present && (!reorder || ids.first() == Some(id)) {
            p.existing += 1;
            details.records[*index].status = report::EXISTING;
            if reorder {
                confirmed.push(id.as_str());
            }
        } else {
            details.records[*index].status = report::UNCONFIRMED;
            ids = commit(api, id, present, || {
                thread::sleep(Duration::from_millis(600))
            })?;
            if present {
                p.moved += 1;
                details.records[*index].status = report::MOVED;
            } else {
                p.added += 1;
                details.records[*index].status = report::ADDED;
            }
            confirmed.push(id.as_str());
        }
        p.processed += 1;
        if p.processed.is_multiple_of(20) {
            audit(&baseline, &confirmed, &ids)?;
        }
        report(p.clone());
    }
    audit(&baseline, &confirmed, &ids)?;
    p.stage = "Готово";
    p.current.clear();
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn track(id: u32, name: &str, album: &str) -> Value {
        json!({"id":id,"title":name,"availability":2,
            "release":{"title":album},"artists":[{"title":"Guest"},{"title":"Singer"}]})
    }

    #[test]
    fn title_retry_checks_credits_and_keeps_original_batch_positions() {
        let rows=parse(b"Track name,Artist name,Album,Playlist name\nWindows,Big baby Tape,Windows,Favorite Songs\nWindows,Another Artist,Windows,Other\nTop,Singer,Album,\n").unwrap();
        let mut calls = 0;
        let found=match_batch(&rows,&[2,0,1],|queries,limit|{
            calls+=1;
            if calls==1{
                assert_eq!(queries,["singer top","big baby tape windows","another artist windows"]);
                assert_eq!(limit,20);
                return Ok(vec![candidates(&json!([track(7,"Top","Album")]))?,vec![],vec![]]);
            }
            assert_eq!(queries,["windows"]);
            assert_eq!(limit,50);
            Ok(vec![candidates(&json!([
                track(5,"Windows","Windows"),
                {"id":42,"title":"Windows","availability":2,"artists":[{"title":"Big Baby Tape"},{"title":"Kizaru"}],"release":{"title":"Windows"}}
            ]))?])
        }).unwrap();
        assert_eq!(calls, 2);
        assert!(matches!(&found[0],Match::Found(id) if id=="7"));
        assert!(matches!(&found[1],Match::Found(id) if id=="42"));
        assert!(matches!(found[2], Match::Missing));
    }

    #[test]
    fn accepts_song_and_localized_headers_and_prefers_specific_columns() {
        for (fields, values) in [
            ("Song Name,Artist Name,Album Name", "Rain,Singer,First"),
            ("Название,Исполнитель,Альбом", "Rain,Singer,First"),
            (
                "TITLE,Song_Name,ArtistName,Album",
                "Other,Rain,Singer,First",
            ),
            ("Track name,Artist name,Album", "Rain,Singer,First"),
        ] {
            let input = format!("{fields}\n{values}\n");
            let plan = preview(input.as_bytes()).unwrap();
            assert_eq!(plan.count, 1);
            assert_eq!(plan.rows[0].query(), "singer rain");
            assert_eq!(plan.rows[0].albums, ["first"]);
            assert!(!plan.columns.contains("TITLE"));
        }
        let bare = preview("Название,Исполнитель\nRain,Singer\n".as_bytes()).unwrap();
        assert_eq!(bare.columns, "Название  ·  Исполнитель");
    }

    #[test]
    fn all_export_types_quoted_fields_and_album_priority() {
        let rows = parse(
            concat!(
                "\u{feff}Type,Playlist name,Track name,Artist name,Album,Spotify - id\r\n",
                "Playlist,Other,Other song,Singer,Foo,123\r\n",
                "Favorite,Favorite Songs,\"Rain, again\",Singer,First,456\r\n",
                "Favorite,Favorite Songs,\"Rain,  AGAIN\",SINGER,Second,789\r\n",
            )
            .as_bytes(),
        )
        .unwrap();
        assert_eq!(count(&rows), 3);
        assert_eq!(rows.len(), 2);
        let tracks = candidates(&json!([
            track(4, "Rain, again", "Other"),
            track(5, "Rain, again", "Second")
        ]))
        .unwrap();
        assert!(matches!(choose(&rows[1],&tracks),Match::Found(id) if id=="5"));
    }

    #[test]
    fn groups_across_types_and_deduplicates_only_within_a_destination() {
        let file = preview(
            concat!(
                "Playlist name,Type,Song Name,Artist Name\n",
                " Road ,Playlist,Top,A\n",
                "   ,Playlist,Top,A\n",
                "Road,Favorite,Bottom,B\n",
                "ROAD,Playlist,Top,A\n",
                "Favorite Songs,Favorite,Top,A\n",
                "\"Other, list\",Playlist,Bottom,B\n",
                ",Favorite,Bottom,B\n"
            )
            .as_bytes(),
        )
        .unwrap();
        let groups: Vec<_> = file
            .groups
            .iter()
            .map(|g| (g.name.as_str(), g.count))
            .collect();
        assert_eq!(
            groups,
            [
                ("Road", 3),
                ("", 2),
                ("Favorite Songs", 1),
                ("Other, list", 1)
            ]
        );
        assert_eq!((file.count, file.rows.len()), (7, 6));
        let matches: Vec<_> = file
            .rows
            .iter()
            .map(|r| Match::Found(r.title.clone()))
            .collect();
        let mut p = Progress::default();
        let order: Vec<_> = file
            .groups
            .iter()
            .map(|g| {
                plan(&g.indices, &matches, &mut p, |_, _| {})
                    .into_iter()
                    .map(|(_, id)| id)
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(order[0], ["bottom", "top"]);
        assert_eq!(order[1], ["bottom", "top"]);
        assert_eq!(order[2], ["top"]);
        assert_eq!(order[3], ["bottom"]);
    }

    #[test]
    fn localized_playlist_columns_and_missing_column() {
        for header in [
            "Название плейлиста",
            "Плейлист",
            "playlist_name",
            "PlaylistName",
            "Playlist",
        ] {
            let file =
                preview(format!("Название;Исполнитель;{header}\nА;Б;Утро\nВ;Г; \n").as_bytes())
                    .unwrap();
            assert_eq!(file.groups[0].name, "Утро");
            assert_eq!(file.groups[1].name, "");
        }
        let file = preview(b"title,artist\nA,B\nC,D").unwrap();
        assert_eq!(file.groups.len(), 1);
        assert_eq!(file.groups[0].name, "");
        assert_eq!(file.groups[0].count, 2);
    }

    #[test]
    fn report_keeps_source_order_and_reasons_after_partial_import() {
        let file=preview(b"title,artist,playlist\nTop,A,Drive\nTop,A,\nTop,A,Drive\nMix (Remix),A,X\nOther,B,X\nLost,C,X\nLast,C,Y\n").unwrap();
        let mut report = Report::new(&file);
        let mut p = Progress {
            duplicates: 1,
            ..Default::default()
        };
        let matches = [
            Match::Found("1".into()),
            Match::Found("1".into()),
            Match::Missing,
            Match::Ambiguous,
            Match::Missing,
            Match::Found("2".into()),
        ];
        for g in &file.groups {
            plan(&g.indices, &matches, &mut p, |i, m| {
                report.records[i].status = skip_reason(&file.rows[i], m)
            });
        }
        report.created.push("Drive".into());
        report.records[0].status = report::ADDED;
        report.records[1].status = report::EXISTING;
        report.finish();
        let rows: Vec<_> = report
            .records
            .iter()
            .map(|r| (r.number, r.destination.as_str(), r.status))
            .collect();
        assert_eq!(
            rows,
            [
                (2, "Любимое", report::EXISTING),
                (3, "Drive", report::DUPLICATE),
                (4, "X", "Ремикс, кавер или другая версия"),
                (5, "X", "Несколько совпадений"),
                (6, "X", "Нет точного доступного совпадения"),
                (7, "Y", report::PENDING),
            ]
        );
        let text = report.summary(&p, Some("Прервано"));
        assert!(text.contains("• Drive"));
        assert!(text.contains("№7  C — Last  ·  Y  ·  Не обработан"));
        assert_eq!(p.skipped, 3);
    }

    #[test]
    fn strict_names_credits_availability_and_alternate_versions() {
        let rows=parse("title;artist;album\nEcho (feat. Guest);Singer;A\nEcho;Singer 2;B\nEcho (Remix);Singer;C\nЭхо (ремикс);Artist;D\n".as_bytes()).unwrap();
        assert_eq!(rows[0].query(), "singer echo");
        let mut locked = track(6, "Echo", "A");
        locked["availability"] = json!(0);
        let tracks = candidates(&json!([
            track(1, "Echo", "B"),
            track(2, "Echo", "C"),
            track(3, "Echo", "Live At Night"),
            track(4, "Echo", "Covers"),
            track(5, "Echo (Slowed)", "A"),
            locked
        ]))
        .unwrap();
        assert_eq!(tracks.len(), 2);
        assert!(matches!(choose(&rows[0], &tracks), Match::Ambiguous));
        assert!(matches!(choose(&rows[0], &tracks[..1]), Match::Found(_)));
        assert!(matches!(choose(&rows[1], &tracks), Match::Missing));
        assert!(!rows[2].eligible() && !rows[3].eligible());
        assert!(parse(b"title,other\nx,y\n").is_err());
    }

    #[test]
    fn imports_from_bottom_to_top_using_uppermost_duplicate() {
        let rows =
            parse(b"title,artist\nTop,Singer\nMiddle,Singer\nMiddle,Singer\nBottom,Singer\n")
                .unwrap();
        let tracks = candidates(&json!([
            track(1, "Top", ""),
            track(2, "Middle", ""),
            track(3, "Bottom", "")
        ]))
        .unwrap();
        let mut matches: Vec<_> = rows.iter().map(|r| choose(r, &tracks)).collect();
        matches.push(Match::Found("1".into()));
        matches.push(Match::Missing);
        let mut p = Progress::default();
        assert_eq!(
            plan(&[0, 1, 2, 3, 4], &matches, &mut p, |_, _| {}),
            [(2, "3".into()), (1, "2".into()), (0, "1".into())]
        );
        assert_eq!((p.skipped, p.duplicates), (1, 1));
    }

    struct PartialMove(RefCell<Vec<String>>);
    impl Favorites for PartialMove {
        fn ids(&self) -> Result<Vec<String>> {
            Ok(self.0.borrow().clone())
        }
        fn write(&self, id: &str, reorder: bool) -> Result<()> {
            if reorder {
                self.0.borrow_mut().retain(|v| v != id);
                Err("Потерян ответ".into())
            } else {
                self.0.borrow_mut().insert(0, id.into());
                Ok(())
            }
        }
    }

    #[test]
    fn interrupted_reordering_restores_like_and_checks_order() {
        let original = vec!["8".to_string(), "9".to_string()];
        let store = PartialMove(RefCell::new(original.clone()));
        let restored = commit(&store, "9", true, || {}).unwrap();
        assert_eq!(restored, ["9", "8"]);
        let actual = commit(&store, "7", false, || {}).unwrap();
        audit(&original, &["9", "7"], &actual).unwrap();
        assert!(audit(&original, &["7", "9"], &actual).is_err());
        assert!(audit(&original, &["9", "7"], &actual[..2]).is_err());
    }
}
