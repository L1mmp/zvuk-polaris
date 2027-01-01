//! A snapshot for the profile tab, in memory only, scoped to one signed-in session.
use super::Api;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Stats {
    pub library: [Option<usize>; 3],
    pub recent: Option<Recent>,
}

#[derive(Default)]
pub struct Recent {
    pub tracks: usize,
    pub top: Vec<Artist>,
}

pub struct Artist {
    pub id: String,
    pub name: String,
    pub count: usize,
}

impl Stats {
    pub fn load(api: &Api) -> Self {
        if api.guest {
            return Self::default();
        }
        let collection = api
            .query(
                "query userCollection { collection { artists {id} releases {id} playlists {id} } }",
                json!({}),
            )
            .ok();
        let library = ["artists", "releases", "playlists"].map(|field| {
            collection.as_ref()?["collection"][field]
                .as_array()
                .map(Vec::len)
        });
        let recent = api
            .query(
                "query listeningHistory { listeningHistory(limit:50,offset:0) {
            mediaContent { ... on Track { id artists { id title } } }
        }}",
                json!({}),
            )
            .ok()
            .and_then(|v| Some(summarize(v["listeningHistory"].as_array()?)));
        Self { library, recent }
    }
}

fn summarize(history: &[Value]) -> Recent {
    let mut result = Recent::default();
    let mut indices = HashMap::new();
    for row in history {
        let track = &row["mediaContent"];
        if track["id"].is_null() {
            continue;
        }
        result.tracks += 1;
        let mut credited = HashSet::new();
        for artist in track["artists"].as_array().into_iter().flatten() {
            let Some(name) = artist["title"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let id = match &artist["id"] {
                Value::String(s) if !s.is_empty() => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => continue,
            };
            if !credited.insert(id.clone()) {
                continue;
            }
            let i = *indices.entry(id.clone()).or_insert_with(|| {
                result.top.push(Artist {
                    id,
                    name: name.to_owned(),
                    count: 0,
                });
                result.top.len() - 1
            });
            result.top[i].count += 1;
        }
    }
    // Preserve recency for ties.
    result.top.sort_by_key(|a| std::cmp::Reverse(a.count));
    result.top.truncate(3);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_credits_duets_once_per_appearance_and_skips_non_tracks() {
        let a = json!({"id":"2","title":"A"});
        let b = json!({"id":3,"title":"B"});
        let song = |artists: Value| json!({"mediaContent":{"id":"7","artists":artists}});
        let recent = summarize(&[
            song(json!([a, b, a])),
            json!({"mediaContent":{}}),
            song(json!([b])),
        ]);
        assert_eq!(recent.tracks, 2);
        assert_eq!(recent.top.len(), 2);
        assert_eq!(recent.top[0].id, "3");
        assert_eq!(recent.top[0].count, 2);
        assert_eq!(recent.top[1].count, 1);
    }
}
