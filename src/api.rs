use reqwest::{
    blocking::{Client, RequestBuilder},
    header::{COOKIE, HeaderMap, HeaderValue},
    redirect::Policy,
};
use serde_json::{Value, json};
use std::time::Duration;

pub const ROOT: &str = "https://zvuk.com/";
pub const GQL: &str = "https://zvuk.com/api/v1/graphql";
pub const PICKS: [(&str, &str); 6] = [
    ("Дарк-эмбиент", "8114243"),
    ("Классика метала", "5482713"),
    ("Синтвейв", "8114597"),
    ("Саундтреки", "8318819"),
    ("Неоклассика", "5504430"),
    ("Индастриал-метал", "8208350"),
];
pub type Result<T> = std::result::Result<T, String>;
const NETWORK: &str = "Звук не отвечает. Проверьте подключение и повторите.";
const SCHEMA: &str = "Звук не вернул данные для этого раздела.";
const TRACK: &str = "id title duration artists {id title} release {id title image {src}}";

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Page {
    Home,
    Picks,
    Favorites,
    Playlists,
    Albums,
    Artists,
    Recent,
    Queue,
    Search(String),
    Local(String),
    Playlist(String, String),
    Album(String, String),
    Artist(String, String),
    Mix,
}
impl Page {
    pub fn private(&self) -> bool {
        matches!(
            self,
            Self::Favorites
                | Self::Playlists
                | Self::Artists
                | Self::Albums
                | Self::Recent
                | Self::Mix
        )
    }
    pub fn title(&self) -> &str {
        match self {
            Self::Home => "Дарк-эмбиент",
            Self::Picks => "Подборки",
            Self::Favorites => "Любимое",
            Self::Playlists => "Плейлисты",
            Self::Albums => "Альбомы",
            Self::Artists => "Артисты",
            Self::Recent => "История прослушивания",
            Self::Queue => "Очередь",
            Self::Mix => "Мой поток",
            Self::Local(s)
            | Self::Search(s)
            | Self::Playlist(_, s)
            | Self::Album(_, s)
            | Self::Artist(_, s) => s,
        }
    }
    pub fn pick(i: usize) -> Self {
        Self::Playlist(PICKS[i].1.into(), PICKS[i].0.into())
    }
}
#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
pub struct Item {
    #[serde(skip)]
    pub entry: u64,
    #[serde(skip)]
    pub deferred: bool,
    pub file: Option<std::path::PathBuf>,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_id: String,
    pub artist_id: String,
    pub cover: String,
    pub duration: u64,
    pub target: Option<Page>,
}
pub(crate) fn text(v: &Value) -> String {
    v.as_str()
        .map(str::to_string)
        .or_else(|| v.as_u64().map(|n| n.to_string()))
        .unwrap_or_default()
}
fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn item(v: &Value) -> Item {
    let release = &v["release"];
    let cover = text(if release.is_object() {
        &release["image"]["src"]
    } else {
        &v["image"]["src"]
    })
    .replace("{size}", "120x120");
    Item {
        entry: 0,
        deferred: false,
        file: None,
        id: text(&v["id"]),
        title: text(&v["title"]),
        artist: arr(&v["artists"])
            .iter()
            .map(|a| text(&a["title"]))
            .collect::<Vec<_>>()
            .join(", "),
        artist_id: text(&v["artists"][0]["id"]),
        album: text(&release["title"]),
        album_id: text(&release["id"]),
        cover,
        duration: v["duration"].as_u64().unwrap_or_default(),
        target: None,
    }
}
pub(crate) fn items(v: &Value) -> Vec<Item> {
    arr(v)
        .iter()
        .map(item)
        .filter(|i| !i.id.is_empty() && !i.title.is_empty())
        .collect()
}
fn ordered(ids: &[String], mut list: Vec<Item>) -> Vec<Item> {
    list.sort_by_key(|i| ids.iter().position(|id| *id == i.id).unwrap_or(ids.len()));
    list
}
#[derive(Default, Clone)]
pub struct Batch {
    pub list: Vec<Item>,
    pub more: bool,
    // Keep the original collection order stable across UI and playback page requests.
    pub favorites: Option<std::sync::Arc<[String]>>,
    pub next_offset: usize,
    /// Search cards stay outside the playable track list and queue.
    pub artists: Vec<Item>,
    /// The canonical name and photo for an artist's own page.
    pub artist: Option<Box<Item>>,
}

fn artist_card(value: &Value) -> Option<Item> {
    let id = text(&value["id"]);
    let title = text(&value["title"]).trim().to_owned();
    if id.is_empty() || title.is_empty() {
        return None;
    }
    Some(Item {
        target: Some(Page::Artist(id.clone(), title.clone())),
        cover: value["image"]["src"]
            .as_str()
            .and_then(avatar_url)
            .map(String::from)
            .unwrap_or_default(),
        id,
        title,
        ..Default::default()
    })
}

impl Batch {
    fn from_search(data: &Value) -> Self {
        let search = &data["search"];
        let mut seen = std::collections::HashSet::new();
        let artists = arr(&search["artists"]["items"])
            .iter()
            .filter_map(artist_card)
            .filter(|card| seen.insert(card.id.clone()))
            .collect();
        Self {
            list: items(&search["tracks"]["items"]),
            artists,
            ..Default::default()
        }
    }

    fn from_artist(data: &Value, limit: usize) -> Result<Self> {
        let artist = &data["getArtists"][0];
        let card = artist_card(artist).ok_or("Артист недоступен в Звуке.")?;
        let tracks = &artist["popularTracks"];
        Ok(Self {
            artist: Some(Box::new(card)),
            list: items(tracks),
            more: arr(tracks).len() == limit,
            ..Default::default()
        })
    }
}
#[derive(Clone)]
pub struct Api {
    client: Client,
    pub guest: bool,
    pub profile: Profile,
}

#[derive(Clone, Default)]
pub struct Profile {
    pub name: String,
    pub avatar: String,
    thumbnail: Option<std::sync::Arc<[u8]>>,
    id: Option<String>,
}

impl Profile {
    fn from_session(session: &Value) -> Self {
        if session["guest"] != false {
            return Self::default();
        }
        let profile = &session["profile"];
        let name = profile["name"].as_str().unwrap_or_default().trim();
        let name = if name.contains('@') || name.chars().filter(char::is_ascii_digit).count() >= 7 {
            String::new()
        } else {
            name.chars()
                .filter(|ch| !ch.is_control())
                .take(120)
                .collect()
        };
        let avatar = profile["avatar"]
            .as_str()
            .and_then(avatar_url)
            .map(String::from)
            .unwrap_or_default();
        let id = profile["id"]
            .as_str()
            .filter(|s| (1..=24).contains(&s.len()) && s.bytes().all(|n| n.is_ascii_digit()))
            .map(str::to_owned);
        let thumbnail = profile["thumbnail"]
            .as_str()
            .filter(|s| {
                s.len() <= 344 * 1024 && avatar.starts_with("https://zvuk.com/static/avatar/")
            })
            .and_then(|s| {
                use base64::Engine;
                base64::engine::general_purpose::STANDARD
                    .decode(s)
                    .ok()
                    .filter(|b| b.len() <= 256 * 1024)
                    .map(Into::into)
            });
        Self {
            name,
            avatar,
            id,
            thumbnail,
        }
    }
}

// These Zvuk image servers use named presets. At 300 px the web client
// requests "small", while the older /static/avatar service expects "300x300".
fn preset_host(host: &str) -> bool {
    matches!(
        host,
        "cdn-image.zvuk.com"
            | "cdn41.zvuk.com"
            | "cdn42.zvuk.com"
            | "cdn51.zvuk.com"
            | "cdn52.zvuk.com"
            | "cdn61.zvuk.com"
            | "cdn62.zvuk.com"
    )
}

fn allowed_avatar(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && match url.host_str() {
            Some("zvuk.com") => url.path().starts_with("/static/"),
            Some("cdn.zvuk.com" | "cdn-new.zvuk.com") => true,
            Some(host) => preset_host(host),
            None => false,
        }
}

fn avatar_url(src: &str) -> Option<reqwest::Url> {
    if src.len() > 2048 {
        return None;
    }
    let root = reqwest::Url::parse(ROOT).ok()?;
    let src = src.trim();
    let host = root.join(src).ok()?;
    let size = if preset_host(host.host_str()?) {
        "small"
    } else {
        "300x300"
    };
    let mut url = root
        .join(&src.replace("{size}", size).replace("%7Bsize%7D", size))
        .ok()?;
    if url.host_str() == Some("zvuk.com")
        && url.path().starts_with("/static/avatar/")
        && !url.query_pairs().any(|(key, _)| key == "size")
    {
        url.query_pairs_mut().append_pair("size", size);
    }
    url.set_fragment(None);
    allowed_avatar(&url).then_some(url)
}

fn profile_photo(data: &Value, id: &str) -> Option<reqwest::Url> {
    let profile = arr(&data["profiles"])
        .iter()
        .find(|p| text(&p["id"]) == id)?;
    avatar_url(profile["image"]["src"].as_str()?)
}

fn decode_avatar(bytes: &[u8]) -> Option<eframe::egui::ColorImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?.thumbnail(300, 300).to_rgba8();
    Some(eframe::egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    ))
}

// Only unauthenticated public requests are allowed outside the sign-in view.
fn download_avatar(url: &str) -> Option<eframe::egui::ColorImage> {
    let link = avatar_url(url)?;
    let http = Client::builder()
        .timeout(Duration::from_secs(6))
        .referer(false)
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() <= 3 && allowed_avatar(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .ok()?;
    let res = http.get(link).send().ok()?;
    use std::io::Read;
    const LIMIT: u64 = 2 * 1024 * 1024;

    if !res.status().is_success() || res.content_length().is_some_and(|n| n > LIMIT) {
        return None;
    }
    let mut bytes = Vec::new();
    let size = res.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if size as u64 > LIMIT {
        return None;
    }
    decode_avatar(&bytes)
}

fn sensitive(s: &str) -> Result<HeaderValue> {
    let mut h = HeaderValue::from_str(s).map_err(|_| "Ошибка сессии")?;
    h.set_sensitive(true);
    Ok(h)
}
pub const SESSION: &str = "Сессия истекла (401). Обновите вход.";
pub const REFRESH: &str = "Запрос отклонён (418). Обновите сессию.";
pub fn renew(error: &str) -> bool {
    matches!(error, SESSION | REFRESH)
}
fn stream_link(stream: &Value) -> Result<String> {
    for quality in ["high", "mid"] {
        if let Some(url) = stream[quality].as_str()
            && url.starts_with("https://")
        {
            return Ok(url.to_owned());
        }
    }
    Err("Звук не предоставил поток. Проверьте доступ к треку и подписку.".into())
}
fn response(req: RequestBuilder) -> Result<Value> {
    let res = req.send().map_err(|_| NETWORK)?;
    match res.status().as_u16() {
        401 => return Err(SESSION.into()),
        418 => return Err(REFRESH.into()),
        403 => return Err("Нет доступа (403). Проверьте доступность трека и подписку.".into()),
        429 => return Err("Слишком много запросов. Попробуйте чуть позже.".into()),
        200 => (),
        n => return Err(format!("Звук вернул ошибку {n}.")),
    }
    res.json()
        .map_err(|_| "Не удалось прочитать ответ Звука. Обновите сессию.".into())
}
impl Api {
    pub fn new(session: &Value, cookies: &str) -> Result<Self> {
        let mut headers = HeaderMap::new();
        headers.insert(COOKIE, sensitive(cookies)?);
        headers.insert(
            "x-auth-token",
            sensitive(
                session["token"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("Нет сессии")?,
            )?,
        );
        headers.insert("origin", HeaderValue::from_static("https://zvuk.com"));
        headers.insert("referer", HeaderValue::from_static(ROOT));
        let client = Client::builder()
            .user_agent(text(&session["agent"]))
            .default_headers(headers)
            .timeout(Duration::from_secs(16))
            .redirect(Policy::none())
            .build()
            .map_err(|_| NETWORK)?;
        Ok(Self {
            client,
            guest: session["guest"] != false,
            profile: Profile::from_session(session),
        })
    }
    /// Run on a worker. The tiny profile may omit the image after sign-in.
    pub fn avatar(&self) -> Option<eframe::egui::ColorImage> {
        if self.guest {
            return None;
        }
        if let Some(photo) = self.profile.thumbnail.as_deref().and_then(decode_avatar) {
            return Some(photo);
        }
        if let Some(photo) = download_avatar(&self.profile.avatar) {
            return Some(photo);
        }
        let id = self.profile.id.as_deref()?;
        let data = self
            .query(
                "query getProfiles($ids:[ID!]!){profiles(ids:$ids){id image{src}}}",
                json!({"ids":[id]}),
            )
            .ok()?;

        let url = profile_photo(&data, id)?;
        if url.as_str() == self.profile.avatar {
            return None;
        }
        download_avatar(url.as_str())
    }
    pub(crate) fn query(&self, query: &str, variables: Value) -> Result<Value> {
        let name = query
            .split_whitespace()
            .nth(1)
            .unwrap()
            .split('(')
            .next()
            .unwrap();
        let data=response(self.client.post(GQL).json(&json!({"query":query.replace("$TRACK",TRACK),"operationName":name,"variables":variables})))?;
        if data["data"].is_null() || !arr(&data["errors"]).is_empty() {
            return Err(SCHEMA.into());
        }
        Ok(data["data"].clone())
    }
    pub fn collection(&self, page: &Page) -> Result<Vec<String>> {
        let (key, field) = match page {
            Page::Playlists => ("playlists", "playlists"),
            Page::Artists => ("artists", "artists"),
            Page::Albums => ("releases", "releases"),
            _ => ("tracks", "tracks(orderBy:dateAdded,orderDirection:desc)"),
        };
        let q = format!("query userCollection {{ collection {{ {field} {{ id }} }} }}");
        let v = self.query(&q, json!({}))?;
        let ids = v["collection"][key].as_array().ok_or(SCHEMA)?;
        Ok(ids
            .iter()
            .map(|x| text(&x["id"]))
            .filter(|s| !s.is_empty())
            .collect())
    }
    pub fn resolve(&self, page: &Page, ids: &[String]) -> Result<Vec<Item>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let (key, fields) = match page {
            Page::Playlists => ("getPlaylists", "id title image {src}"),
            Page::Albums => ("getReleases", "id title artists {id title} image {src}"),
            Page::Artists => ("getArtists", "id title image {src}"),
            _ => ("getTracks", TRACK),
        };
        let q = format!("query {key}($ids:[ID!]!) {{ {key}(ids:$ids) {{ {fields} }} }}");
        let data = self.query(&q, json!({"ids":ids}))?;
        if matches!(page, Page::Artists) {
            let cards = arr(&data[key]).iter().filter_map(artist_card).collect();
            return Ok(ordered(ids, cards));
        }
        let mut list = ordered(ids, items(&data[key]));
        for i in &mut list {
            let target = match page {
                Page::Playlists => Page::Playlist,
                Page::Albums => Page::Album,
                _ => break,
            };
            i.target = Some(target(i.id.clone(), i.title.clone()))
        }
        Ok(list)
    }
    pub fn load(
        &self,
        page: &Page,
        offset: usize,
        favorites: Option<std::sync::Arc<[String]>>,
    ) -> Result<Batch> {
        let limit = 50;
        let mut more = false;
        let list = match page {
            Page::Home | Page::Playlist(..) => {
                let id = if let Page::Playlist(id, _) = page {
                    id.as_str()
                } else {
                    "8114243"
                };
                let n = limit;
                let data=self.query("query getPlaylistTracks($id:ID!,$n:Int,$o:Int) { playlistTracks(id:$id,limit:$n,offset:$o){ $TRACK } }",json!({"id":id,"n":n,"o":offset}))?;
                more = arr(&data["playlistTracks"]).len() == limit;
                items(&data["playlistTracks"])
            }
            Page::Search(q) => {
                let data = self.query(
                    "query search($q:String){ search(query:$q){
                        artists(limit:20){items{id title image{src}}}
                        tracks(limit:50){items{ $TRACK }}
                    }}",
                    json!({"q":q}),
                );
                // Keep track search available if the optional artist fields change.
                let data = match data {
                    Err(e) if e == SCHEMA => self.query(
                        "query search($q:String){search(query:$q){tracks(limit:50){items{ $TRACK }}}}",
                        json!({"q":q}),
                    )?,
                    result => result?,
                };
                return Ok(Batch::from_search(&data));
            }
            Page::Recent => {
                let data=self.query("query listeningHistory($o:Int){listeningHistory(limit:50,offset:$o){mediaContent{... on Track { $TRACK }}}}",json!({"o":offset}))?;
                let history = arr(&data["listeningHistory"]);
                more = history.len() == limit;
                history
                    .iter()
                    .map(|v| item(&v["mediaContent"]))
                    .filter(|i| !i.id.is_empty())
                    .collect()
            }
            Page::Album(id, _) => {
                let d = self.query(
                    "query getReleases($ids:[ID!]!){getReleases(ids:$ids){tracks { $TRACK }}}",
                    json!({"ids":[id]}),
                )?;
                items(&d["getReleases"][0]["tracks"])
            }
            Page::Artist(id, _) => {
                let data = self.query(
                    "query getArtists($ids:[ID!]!,$o:Int,$n:Int){getArtists(ids:$ids){
                        id title image{src} popularTracks(offset:$o,limit:$n){ $TRACK }
                    }}",
                    json!({"ids":[id],"o":offset,"n":limit}),
                )?;
                return Batch::from_artist(&data, limit);
            }
            Page::Queue | Page::Picks | Page::Mix => Vec::new(),
            Page::Favorites => {
                let ids = match favorites {
                    Some(ids) => ids,
                    None => self.collection(page)?.into(),
                };
                let mut start = offset.min(ids.len());
                loop {
                    let end = (start + limit).min(ids.len());
                    let tracks = self.resolve(page, &ids[start..end])?;
                    if !tracks.is_empty() || end == ids.len() {
                        return Ok(Batch {
                            list: tracks,
                            more: end < ids.len(),
                            favorites: Some(ids),
                            next_offset: end,
                            ..Default::default()
                        });
                    }
                    start = end;
                }
            }
            _ => {
                let ids = self.collection(page)?;
                let end = (offset + limit).min(ids.len());
                more = end < ids.len();
                self.resolve(page, &ids[offset.min(end)..end])?
            }
        };
        Ok(Batch {
            list,
            more,
            next_offset: offset + limit,
            ..Default::default()
        })
    }
    pub fn like(&self, id: &str, add: bool) -> Result<()> {
        if self.guest {
            return Err("Сначала войдите в Звук.".into());
        }
        let op = if add { "addItem" } else { "removeItem" };
        let q =
            format!("mutation updateCollection($id:ID){{collection{{{op}(id:$id,type:track)}}}}");
        let v = self.query(&q, json!({"id":id}))?;
        match v["collection"][op] {
            Value::Null | Value::Bool(false) => Err("Изменение не подтверждено Звуком.".into()),
            _ => Ok(()),
        }
    }
    pub fn playback(&self, id: &str) -> Result<String> {
        if self.guest || !id.bytes().all(|n| n.is_ascii_digit()) {
            return Err("Для прослушивания войдите в Звук.".into());
        }
        let data = self.query(
            "query getStream($ids:[ID!]!){mediaContents(ids:$ids){... on Track{stream{high mid}}}}",
            json!({"ids":[id]}),
        )?;
        stream_link(&data["mediaContents"][0]["stream"])
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_cards_are_ordered_and_separate_from_playable_tracks() {
        let batch = Batch::from_search(&json!({"search":{
            "artists":{"items":[null,{"id":32,"title":"Кино","image":{"src":"https://cdn.zvuk.com/{size}"}},
                {"id":"32","title":"Дубликат"},{"id":"10","title":"  "},{"title":"Без ID"},
                {"id":"55","title":"Кино"}]},
            "tracks":{"items":[{"id":"32","title":"Перемен","artists":[{"id":32,"title":"Кино"}]}]}
        }}));
        assert_eq!(batch.list.len(), 1);
        assert_eq!(batch.list[0].artist_id, "32");
        assert!(batch.list[0].target.is_none());
        assert_eq!(batch.artists.len(), 2);
        assert_eq!(batch.artists[0].cover, "https://cdn.zvuk.com/300x300");
        assert_eq!(
            batch.artists[0].target,
            Some(Page::Artist("32".into(), "Кино".into()))
        );
        assert_eq!(batch.artists[1].id, "55");
        assert!(batch.artists[1].cover.is_empty());
    }

    #[test]
    fn artist_cards_do_not_require_track_matches() {
        let cards =
            Batch::from_search(&json!({"search":{"artists":{"items":[{"id":32,"title":"Кино"}]}}}));
        assert_eq!(cards.artists.len(), 1);
        assert!(cards.list.is_empty());
        let tracks = Batch::from_search(
            &json!({"search":{"tracks":{"items":[{"id":"7","title":"Перемен"}]}}}),
        );
        assert!(tracks.artists.is_empty());
        assert_eq!(tracks.list.len(), 1);
    }

    #[test]
    fn artist_page_keeps_canonical_artist_and_counts_raw_page_size() {
        let data = json!({"getArtists":[{"id":32,"title":"Кино","popularTracks":[
            {"id":"7","title":"Перемен","artists":[{"id":32,"title":"Кино"},{"id":88,"title":"Гость"}]},
            null
        ]}]});
        let page = Batch::from_artist(&data, 2).unwrap();
        assert_eq!(page.artist.unwrap().title, "Кино");
        assert!(page.more);
        assert_eq!(page.list.len(), 1);
        assert_eq!(page.list[0].artist, "Кино, Гость");
        assert!(!Batch::from_artist(&data, 50).unwrap().more);
        assert!(Batch::from_artist(&json!({"getArtists":[null]}), 50).is_err());
    }

    #[test]
    fn profile_uses_only_display_fields_for_signed_in_users() {
        let mut session = json!({"guest":false,"profile":{
            "name":"  Ёж  ", "avatar":"/static/avatar/demo?size={size}"
        }});
        let profile = Profile::from_session(&session);
        assert_eq!(profile.name, "Ёж");
        assert_eq!(
            profile.avatar,
            "https://zvuk.com/static/avatar/demo?size=300x300"
        );
        session["guest"] = json!(true);
        let guest = Profile::from_session(&session);
        assert!(guest.name.is_empty() && guest.avatar.is_empty());
        for value in ["user@example.test", "+1 (555) 010-1234"] {
            let profile = Profile::from_session(&json!({"guest":false,"profile":{"name":value}}));
            assert!(profile.name.is_empty());
        }
    }
    #[test]
    fn inline_avatar_is_decoded_for_signed_in_profiles_only() {
        use base64::Engine;
        let mut file = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(32, 32, image::Rgb([17, 128, 255]))
            .write_to(&mut file, image::ImageFormat::Png)
            .unwrap();
        let data = base64::engine::general_purpose::STANDARD.encode(file.into_inner());
        let mut session = json!({"guest":false,"profile":{"avatar":"/static/avatar/user/test/{size}.png","thumbnail":data}});
        let profile = Profile::from_session(&session);
        let img = decode_avatar(profile.thumbnail.as_deref().unwrap()).unwrap();
        assert_eq!(img[(0, 0)].to_array(), [17, 128, 255, 255]);
        session["guest"] = json!(true);
        assert!(Profile::from_session(&session).thumbnail.is_none());
        session["guest"] = json!(false);
        session["profile"]["thumbnail"] = json!("!");
        assert!(Profile::from_session(&session).thumbnail.is_none());
        session["profile"]["thumbnail"] = json!("A".repeat(344 * 1024));
        assert!(Profile::from_session(&session).thumbnail.is_none());
    }
    #[test]
    fn profile_uses_zvuk_presets_and_keeps_static_avatar_query() {
        for host in [
            "cdn-image",
            "cdn41",
            "cdn42",
            "cdn51",
            "cdn52",
            "cdn61",
            "cdn62",
        ] {
            let src = format!("//{host}.zvuk.com/photo/{{size}}/demo");
            let profile =
                Profile::from_session(&json!({"guest":false,"profile":{"avatar":src,"id":"12"}}));
            assert_eq!(
                profile.avatar,
                format!("https://{host}.zvuk.com/photo/small/demo")
            );
            assert_eq!(profile.id.as_deref(), Some("12"));
        }
        let url = avatar_url("/static/avatar/user/demo?rev=3#unused").unwrap();
        assert_eq!(
            url.as_str(),
            "https://zvuk.com/static/avatar/user/demo?rev=3&size=300x300"
        );
        assert_eq!(avatar_url(url.as_str()).unwrap(), url);
        assert_eq!(
            avatar_url("https://cdn-image.zvuk.com/photo?size=%7Bsize%7D")
                .unwrap()
                .query(),
            Some("size=small")
        );
    }

    #[test]
    fn profile_fallback_only_accepts_the_requested_account() {
        let data = json!({"profiles":[
            {"id":"20","image":{"src":"https://cdn.zvuk.com/other"}},
            {"id":12,"image":{"src":"https://cdn-image.zvuk.com/{size}/demo"}}
        ]});
        assert_eq!(
            profile_photo(&data, "12").unwrap().as_str(),
            "https://cdn-image.zvuk.com/small/demo"
        );
        assert!(profile_photo(&data, "33").is_none());
        assert!(
            Profile::from_session(&json!({"guest":true,"profile":{"id":"12"}}))
                .id
                .is_none()
        );
        assert!(
            Profile::from_session(&json!({"guest":false,"profile":{"id":"12/3"}}))
                .id
                .is_none()
        );
    }

    #[test]
    fn profile_validates_avatar_hosts() {
        assert!(avatar_url("https://cdn-new.zvuk.com/avatar/demo.jpg").is_some());
        for value in [
            "file:///avatar.png",
            "http://cdn.zvuk.com/a",
            "https://zvuk.com/api/tiny/profile",
            "//cdn.zvuk.com.example.test/a",
            "https://cdn-image.zvuk.com.example.test/a",
            "https://cdn99.zvuk.com/a",
            "https://zvuk.com/static/../api/tiny/profile",
            "https://user@cdn.zvuk.com/a",
            "https://cdn.zvuk.com:8080/a",
        ] {
            assert!(avatar_url(value).is_none());
        }
    }
    #[test]
    fn profile_decodes_only_small_images() {
        let encode = |w| {
            let mut data = std::io::Cursor::new(Vec::new());
            image::RgbaImage::new(w, 16)
                .write_to(&mut data, image::ImageFormat::Png)
                .unwrap();
            data.into_inner()
        };
        assert!(decode_avatar(&encode(16)).is_some());
        assert!(decode_avatar(&encode(2049)).is_none());
        assert!(decode_avatar(b"invalid").is_none());
    }
    #[test]
    fn favorites_keep_order() {
        let values = items(
            &json!([{"id":"12","title":"B"},null,{"id":7,"title":"A","release":{"image":{"src":"https://cdn.zvuk.com/{size}"}}}]),
        );
        let sorted = ordered(&["7".into(), "12".into()], values);
        assert_eq!(sorted[0].title, "A");
        assert_eq!(sorted[0].cover, "https://cdn.zvuk.com/120x120");
    }
    #[test]
    fn authorized_stream_quality() {
        let url = "https://example.test/stream";
        assert_eq!(stream_link(&json!({"high":null,"mid":url})).unwrap(), url);
        assert_eq!(
            stream_link(&json!({"high":url,"mid":"https://example.test/m"})).unwrap(),
            url
        );
        assert!(stream_link(&Value::Null).is_err());
    }
    #[test]
    fn guests_cannot_change_library() {
        let api = Api::new(&json!({"token":"test","agent":"test","guest":true}), "").unwrap();
        assert!(api.like("12", true).is_err());
        assert!(api.playback("12").is_err());
    }
}
