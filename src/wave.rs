use crate::api::{Api, Item, Result, items};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const QUERY: &str = "query getPersonalWave($first:PositiveInt!, $options:PersonalWaveOptions, $waveSrc:MagicSource) {
    personalWaveContent(first:$first, options:$options, waveSrc:$waveSrc) { $TRACK }
}";

// Indices are stored in native.json. Append new genres at the end.
pub const GENRES: &[&str] = &[
    "Поп",
    "Хип-хоп",
    "Рок",
    "Электроника",
    "Метал",
    "Инди",
    "Джаз",
    "Классика",
    "Эмбиент",
    "Инструментал",
    "Фолк",
    "Саундтреки",
];
const GENRE_IDS: [&str; GENRES.len()] = [
    "pop",
    "hip_hop",
    "rock",
    "electronic",
    "metal",
    "indie",
    "jazz",
    "classical",
    "easy_listening_ambient",
    "instrumental_acoustic",
    "folk_world_country",
    "soundtrack",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub energy: f32,
    pub fun: f32,
    pub popular: u8,
    pub language: usize,
    pub genres: Vec<usize>,
    pub preset: Option<usize>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            energy: 0.5,
            fun: 0.5,
            popular: 1,
            language: 0,
            genres: Vec::new(),
            preset: None,
        }
    }
}

impl Options {
    fn variables(&self) -> Value {
        let energy = self.energy.clamp(0., 1.);
        let fun = self.fun.clamp(0., 1.);
        let mut options = json!({
            "popular": match self.popular { 0 => Some(0), 2 => Some(1), _ => None },
        });
        match self.language {
            1 => options["language"] = json!("russian"),
            2 => options["language"] = json!("foreign"),
            3 => options["vocal"] = json!(0),
            _ => {}
        }
        let mut genres = self.genres.clone();
        match self.preset {
            Some(n @ 0..=3) => {
                let situation = ["new_year", "summer", "meditation", "energetic"][n];
                options["situation"] = json!([situation]);
            }
            Some(4) => genres.push(0),
            Some(5) => genres.push(1),
            Some(6) => options["mood"] = json!("energy:0.5,fun:1"),
            Some(7) => genres.push(2),
            _ => {}
        }
        if options["mood"].is_null() && (energy != 0.5 || fun != 0.5) {
            options["mood"] = json!(format!("energy:{energy:.3},fun:{fun:.3}"));
        }
        genres.sort_unstable();
        genres.dedup();
        let genres: Vec<_> = genres
            .into_iter()
            .filter_map(|index| GENRE_IDS.get(index))
            .map(|name| json!({"name": name, "type": "LVL1"}))
            .collect();
        if !genres.is_empty() {
            options["genre"] = Value::Array(genres);
        }
        json!({"first":10,"waveSrc":"AMAZME","options":options})
    }
}

pub fn load(api: &Api, options: &Options) -> Result<Vec<Item>> {
    let data = api.query(QUERY, options.variables())?;
    if !data["personalWaveContent"].is_array() {
        return Err("Звук не вернул персональный поток.".into());
    }
    Ok(items(&data["personalWaveContent"]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_keeps_recommendations_unfiltered() {
        let saved: Options = serde_json::from_value(json!({})).unwrap();
        assert_eq!(saved.variables()["options"], json!({"popular":null}));
    }

    #[test]
    fn sends_custom_filters_and_ignores_invalid_genres() {
        let settings = Options {
            genres: vec![1, 1, 800],
            fun: 0.86,
            energy: 0.1,
            language: 2,
            popular: 0,
            preset: None,
        };
        assert_eq!(
            settings.variables()["options"],
            json!({
                "genre":[{"name":"hip_hop","type":"LVL1"}],
                "mood":"energy:0.100,fun:0.860",
                "language":"foreign","popular":0
            })
        );
    }

    #[test]
    fn presets_use_situation_genre_or_mood() {
        let preset = |index| {
            Options {
                preset: Some(index),
                ..Options::default()
            }
            .variables()["options"]
                .clone()
        };
        for (i, situation) in ["new_year", "summer", "meditation", "energetic"]
            .iter()
            .enumerate()
        {
            assert_eq!(preset(i)["situation"], json!([situation]));
        }
        for (i, genre) in [(4, "pop"), (5, "hip_hop"), (7, "rock")] {
            assert_eq!(preset(i)["genre"][0]["name"], genre);
        }
        assert_eq!(preset(6)["mood"], "energy:0.5,fun:1");
    }
}
