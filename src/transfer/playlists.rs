use super::*;
use crate::api::text;

pub(super) type Owned = HashMap<String, Vec<String>>;

// Subscribed playlists in the collection are not writable destinations.
pub(super) fn owned(api: &Api) -> Result<Owned> {
    let mut result = Owned::new();
    let mut cursor = String::new();
    let mut seen = HashSet::new();
    loop {
        let data = api.query(
            "query getProfilesShortPlaylistsInfo($offset:String){
            getUserPlaylists { paginated(pagination:{first:50, after:$offset}){
                playlists {id title} page {endCursor hasNextPage}
            }}
        }",
            json!({"offset":(!cursor.is_empty()).then_some(&cursor)}),
        )?;
        let page = &data["getUserPlaylists"]["paginated"];
        for v in page["playlists"]
            .as_array()
            .ok_or("Нет списка личных плейлистов.")?
        {
            let id = text(&v["id"]);
            if id.is_empty() {
                return Err("Нет идентификатора плейлиста.".into());
            }
            let name = v["title"].as_str().ok_or("Плейлист без названия.")?;
            result.entry(norm(name)).or_default().push(id);
        }
        if !page["page"]["hasNextPage"]
            .as_bool()
            .ok_or("Не удалось проверить все плейлисты.")?
        {
            return Ok(result);
        }
        cursor = text(&page["page"]["endCursor"]);
        if cursor.is_empty() || !seen.insert(cursor.clone()) {
            return Err("Не удалось прочитать следующую страницу плейлистов.".into());
        }
    }
}

pub(super) fn tracks(api: &Api, id: &str) -> Result<Vec<String>> {
    let mut ids = Vec::new();
    loop {
        let data=api.query("query getPlaylistTracks($id:ID!,$o:Int){playlistTracks(id:$id,limit:50,offset:$o){id}}",json!({"id":id,"o":ids.len()}))?;
        let batch = data["playlistTracks"]
            .as_array()
            .ok_or("Не удалось проверить состав плейлиста.")?;
        for v in batch {
            let track = text(&v["id"]);
            if track.is_empty() {
                return Err("Нет идентификатора трека.".into());
            }
            ids.push(track);
        }
        if batch.len() < 50 {
            return Ok(ids);
        }
    }
}

pub(super) fn save(
    api: &Api,
    owned: &Owned,
    name: &str,
    requested: &[(usize, String)],
    cancelled: &impl Fn() -> bool,
    mut progress: impl FnMut(bool, &[&(usize, String)], bool),
) -> Result<()> {
    let previous = match owned.get(&norm(name)).map(Vec::as_slice) {
        None => None,
        Some([id]) => Some(id),
        _ => {
            return Err(
                "Есть несколько своих плейлистов с таким названием. Уточните название в CSV."
                    .into(),
            );
        }
    };
    let before = if let Some(id) = previous {
        tracks(api, id)?
    } else {
        vec![]
    };
    let present: HashSet<_> = before.iter().collect();
    let (existing, new): (Vec<_>, Vec<_>) =
        requested.iter().partition(|(_, id)| present.contains(id));
    progress(false, &existing, true);
    if new.is_empty() {
        return Ok(());
    }
    let mut list = previous.cloned();
    // Zvuk prepends batches. Start at the end, preserving the order inside each batch.
    for batch in new.rchunks(50) {
        if cancelled() {
            return Ok(());
        }
        let items: Vec<_> = batch
            .iter()
            .map(|(_, id)| json!({"item_id":id,"type":"track"}))
            .collect();
        let id = if let Some(id) = &list {
            let v = api.query(
                "mutation addItemsToPlaylist($id:ID!,$items:[PlaylistItem!]){
            playlist{addItemsV1(id:$id,items:$items){id}}
        }",
                json!({"id":id,"items":items}),
            )?;
            if text(&v["playlist"]["addItemsV1"]["id"]) != *id {
                return Err("Звук не подтвердил добавление.".into());
            }
            id.clone()
        } else {
            let v = api.query(
                "mutation createPlaylist($name:String!,$items:[PlaylistItem!]){
            playlist{createV1(name:$name,items:$items){id}}
        }",
                json!({"name":name,"items":items}),
            )?;
            let id = text(&v["playlist"]["createV1"]["id"]);
            if id.is_empty() {
                return Err("Звук не подтвердил создание плейлиста.".into());
            }
            id
        };
        progress(list.is_none(), batch, false);
        list = Some(id);
    }
    let id = list.ok_or("Звук не вернул плейлист.")?;
    for attempt in 0..3 {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(500));
        }
        let after = tracks(api, &id)?;
        if after
            .iter()
            .eq(new.iter().map(|(_, id)| id).chain(before.iter()))
        {
            return Ok(());
        }
    }
    Err("Звук не подтвердил состав и порядок треков. Проверьте плейлист перед повтором.".into())
}
