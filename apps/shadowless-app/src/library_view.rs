//! Pure view logic of the Library page (RC3): sorting, per-game aggregation and local-date grouping. No Slint types here,
//! so ordering, grouping and the "unknown stays unknown" rule are unit-tested without a window.
use chrono::{DateTime, Datelike, Utc};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    /// Game folder reported by Core; empty = not in a game folder (Desktop / unsorted), never guessed.
    pub game: String,
    pub secs: u64,
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort { Newest, Oldest, Name, Size }

impl Sort {
    pub fn from_index(i: i32) -> Self { match i { 1 => Self::Oldest, 2 => Self::Name, 3 => Self::Size, _ => Self::Newest } }
}

/// Deterministic: ties on the primary key fall back to the full name.
pub fn sort(entries: &mut [Entry], by: Sort) {
    let base = |e: &Entry| e.name.rsplit('/').next().unwrap_or(&e.name).to_lowercase();
    match by {
        Sort::Newest => entries.sort_by(|a, b| b.secs.cmp(&a.secs).then_with(|| a.name.cmp(&b.name))),
        Sort::Oldest => entries.sort_by(|a, b| a.secs.cmp(&b.secs).then_with(|| a.name.cmp(&b.name))),
        Sort::Name => entries.sort_by(|a, b| base(a).cmp(&base(b)).then_with(|| a.name.cmp(&b.name))),
        Sort::Size => entries.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name))),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameGroup { pub game: String, pub count: usize, pub bytes: u64 }

/// One group per game folder (alphabetical, case-insensitive) with the Desktop/unsorted group (empty key) last.
pub fn games(entries: &[Entry]) -> Vec<GameGroup> {
    let mut out: Vec<GameGroup> = Vec::new();
    for e in entries {
        match out.iter_mut().find(|g| g.game == e.game) {
            Some(g) => { g.count += 1; g.bytes += e.bytes; }
            None => out.push(GameGroup { game: e.game.clone(), count: 1, bytes: e.bytes }),
        }
    }
    out.sort_by(|a, b| (a.game.is_empty(), a.game.to_lowercase()).cmp(&(b.game.is_empty(), b.game.to_lowercase())));
    out
}

/// Local calendar date (y, m, d) of a unix time using the OS local timezone (Windows and Unix).
pub fn local_ymd(secs: u64) -> (i32, u32, u32) {
    DateTime::<Utc>::from_timestamp(secs as i64, 0)
        .map(|dt| dt.with_timezone(&chrono::Local))
        .map_or((1970, 1, 1), |d| (d.year(), d.month(), d.day()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DateLabel { Today, Yesterday, Date(i32, u32, u32) }

pub fn date_label(secs: u64, now_secs: u64) -> DateLabel {
    let day = local_ymd(secs);
    if day == local_ymd(now_secs) { return DateLabel::Today; }
    if day == local_ymd(now_secs.saturating_sub(86_400)) { return DateLabel::Yesterday; }
    DateLabel::Date(day.0, day.1, day.2)
}

/// Heading for the first clip of every local day, `None` for the rest (the list is already sorted by time).
pub fn bands(entries: &[Entry], now_secs: u64, label: impl Fn(&DateLabel) -> String) -> Vec<Option<String>> {
    let mut previous = None;
    entries.iter().map(|e| {
        let day = local_ymd(e.secs);
        let first = previous != Some(day);
        previous = Some(day);
        first.then(|| label(&date_label(e.secs, now_secs)))
    }).collect()
}

pub fn human_count(n: usize) -> String { if n == 1 { "1 clip".into() } else { format!("{n} clips") } }

#[cfg(test)]
mod tests {
    use super::*;
    fn e(name: &str, game: &str, secs: u64, bytes: u64) -> Entry { Entry { name: name.into(), game: game.into(), secs, bytes } }

    #[test]
    fn newest_first_across_game_folders_with_deterministic_ties() {
        let mut v = vec![e("Zelda/b.mp4", "Zelda", 100, 1), e("a.mp4", "", 100, 1), e("Hades/c.mp4", "Hades", 300, 1)];
        sort(&mut v, Sort::Newest);
        assert_eq!(v.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Hades/c.mp4", "Zelda/b.mp4", "a.mp4"]);
        sort(&mut v, Sort::Oldest);
        assert_eq!(v.last().unwrap().name, "Hades/c.mp4");
    }

    #[test]
    fn name_sort_ignores_case_and_the_folder_and_size_sort_is_largest_first() {
        let mut v = vec![e("X/b.mp4", "X", 1, 5), e("A.mp4", "", 2, 50), e("Y/ñandú 1.mp4", "Y", 3, 7)];
        sort(&mut v, Sort::Name);
        assert_eq!(v[0].name, "A.mp4");
        sort(&mut v, Sort::Size);
        assert_eq!(v[0].bytes, 50);
    }

    #[test]
    fn games_aggregate_count_and_size_and_unknown_stays_unknown_and_last() {
        let v = vec![e("zeta/1.mp4", "zeta", 1, 10), e("2.mp4", "", 2, 20), e("Alpha/3.mp4", "Alpha", 3, 30), e("zeta/4.mp4", "zeta", 4, 5)];
        let g = games(&v);
        assert_eq!(g.iter().map(|x| x.game.as_str()).collect::<Vec<_>>(), ["Alpha", "zeta", ""]);
        assert_eq!((g[1].count, g[1].bytes), (2, 15));
        assert_eq!(g[2].count, 1, "an unsorted clip is never assigned to a known game");
    }

    #[test]
    fn date_bands_mark_only_the_first_clip_of_each_local_day() {
        let day = 86_400 * 20_000; // far from any DST edge of the test machine is not guaranteed; use noon-ish offsets
        let v = vec![e("a", "", day + 40_000, 1), e("b", "", day + 41_000, 1), e("c", "", day - 40_000, 1)];
        let b = bands(&v, day + 50_000, |l| format!("{l:?}"));
        assert!(b[0].is_some() && b[2].is_some());
        assert!(b[1].is_none());
    }

    #[test]
    fn today_and_yesterday_labels() {
        let now = 86_400 * 20_000 + 43_200;
        assert_eq!(date_label(now - 60, now), DateLabel::Today);
        assert_eq!(date_label(now - 86_400, now), DateLabel::Yesterday);
        assert!(matches!(date_label(now - 5 * 86_400, now), DateLabel::Date(..)));
    }
}
