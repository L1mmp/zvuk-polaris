use super::{Preview, Progress};
use std::fmt::Write;

pub const DUPLICATE: &str = "Повтор в том же списке";
pub const EXISTING: &str = "Уже в этом списке";
pub const ADDED: &str = "Добавлен";
pub const MOVED: &str = "Перемещён";
pub const PENDING: &str = "Не обработан";
pub const UNCONFIRMED: &str = "Запись не подтверждена";

#[derive(Default)]
pub struct Report {
    pub created: Vec<String>,
    pub records: Vec<Record>,
}

pub struct Record {
    pub number: usize,
    pub track: String,
    pub destination: String,
    pub status: &'static str,
}

impl Report {
    pub fn new(file: &Preview) -> Self {
        let mut records: Vec<_> = file
            .rows
            .iter()
            .map(|r| Record {
                number: r.numbers[0],
                track: r.name.clone(),
                destination: String::new(),
                status: PENDING,
            })
            .collect();
        for group in &file.groups {
            let name = if group.name.is_empty() {
                "Любимое"
            } else {
                &group.name
            };
            for &i in &group.indices {
                records[i].destination = name.to_owned();
                for &number in &file.rows[i].numbers[1..] {
                    records.push(Record {
                        number,
                        track: file.rows[i].name.clone(),
                        destination: name.to_owned(),
                        status: DUPLICATE,
                    });
                }
            }
        }
        Self {
            created: vec![],
            records,
        }
    }
    pub fn finish(&mut self) {
        self.records.retain(|r| !matches!(r.status, ADDED | MOVED));
        self.records.sort_unstable_by_key(|r| r.number);
    }
    pub fn summary(&self, p: &Progress, error: Option<&str>) -> String {
        let mut out = format!(
            "Импорт CSV · {}\nДобавлено {} · Перемещено {} · Уже есть {} · Повторы {} · Пропущено {}\n",
            error.unwrap_or(p.stage),
            p.added,
            p.moved,
            p.existing,
            p.duplicates,
            p.skipped
        );
        let _ = writeln!(out, "\nСоздано плейлистов — {}", self.created.len());
        for name in &self.created {
            let _ = writeln!(out, "• {name}");
        }
        let _ = writeln!(out, "\nБез добавления — {}", self.records.len());
        for r in &self.records {
            let _ = writeln!(
                out,
                "№{}  {}  ·  {}  ·  {}",
                r.number, r.track, r.destination, r.status
            );
        }
        out
    }
}
