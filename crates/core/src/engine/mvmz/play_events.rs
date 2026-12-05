//! Signals from a game played while Translate runs, and the dispatch order
//! they ask for.
//!
//! The TranslatorTextFit plugin appends small JSON rows to
//! [`EVENTS_FILE`] beside the live table, but only while that file exists:
//! RPGT creates it when a live-translation session starts and removes it
//! when the session ends. Translate reads the new rows between batches and
//! moves batches forward. It never changes what a batch contains, and it
//! never moves a batch past another batch whose answers its prompt reads (or
//! that reads its answers), so every request body stays byte-identical.
//!
//! The file is advisory. Missing, unreadable, truncated or malformed input
//! keeps the current order without an error.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub(crate) use crate::game_store::EVENTS_FILE;

/// At most this many bytes are read per check, and a row longer than this is
/// dropped.
const READ_LIMIT: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event {
    /// The player entered this map.
    Map(usize),
    /// This authored line was drawn without a translation.
    Line(String),
    /// An answer arrived for text already on screen that the plugin could
    /// not redraw; `draw` names the window class or draw route.
    NotRedrawn { text: String, draw: String },
}

/// Copies whose events file Auto fix keeps for the whole play session
///. Translate's own session start and end leave a held file alone, so
/// neither reader loses rows the other has not read yet.
static HELD: std::sync::LazyLock<std::sync::Mutex<HashSet<PathBuf>>> =
    std::sync::LazyLock::new(Default::default);

fn held(copy: &Path) -> bool {
    HELD.lock()
        .unwrap_or_else(|error| error.into_inner())
        .contains(copy)
}

fn create(game: &crate::detect::Game, copy: &Path, truncate: bool) -> anyhow::Result<()> {
    crate::workdir::guard_copy(copy, &game.path)?;
    crate::platform::verify_write(copy, Path::new(EVENTS_FILE))?;
    let path = crate::game_store::copy_path(copy, EVENTS_FILE);
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.is_file() => anyhow::bail!(
            "the play events file is not a regular file: {}",
            path.display()
        ),
        Ok(_) if !truncate => return Ok(()),
        _ => {}
    }
    crate::config::atomic_write(&path, b"")?;
    Ok(())
}

/// Start a session: an empty events file tells the plugin to report.
pub(crate) fn begin(game: &crate::detect::Game, copy: &Path) -> anyhow::Result<()> {
    create(game, copy, !held(copy))
}

/// End a session. The plugin stops reporting once the file is gone.
pub(crate) fn end(copy: &Path) {
    if held(copy) {
        return;
    }
    let path = crate::game_store::copy_path(copy, EVENTS_FILE);
    if fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file()) {
        let _ = fs::remove_file(path);
    }
}

/// Keep the events file for a whole play session (Auto fix). A fresh file
/// is created; one a running Translate already made is kept.
pub(crate) fn hold(game: &crate::detect::Game, copy: &Path) -> anyhow::Result<()> {
    create(game, copy, false)?;
    HELD.lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(copy.to_path_buf());
    Ok(())
}

/// The play session ended. `translating` keeps the file for a Translate
/// that is still running; its own end removes it.
pub(crate) fn release(copy: &Path, translating: bool) {
    HELD.lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(copy);
    if !translating {
        end(copy);
    }
}

/// Parse one row. Unknown versions, kinds and shapes are ignored.
pub(crate) fn parse(row: &[u8]) -> Option<Event> {
    let value: serde_json::Value = serde_json::from_slice(row).ok()?;
    let object = value.as_object()?;
    if object.get("v")?.as_u64()? != 1 {
        return None;
    }
    if let Some(map) = object.get("map") {
        let id = usize::try_from(map.as_u64()?).ok().filter(|id| *id > 0)?;
        return (object.len() == 2).then_some(Event::Map(id));
    }
    if let Some(text) = object.get("stale") {
        let text = text.as_str().filter(|text| !text.is_empty())?;
        let draw = object.get("draw")?.as_str()?;
        return (object.len() == 3).then(|| Event::NotRedrawn {
            text: text.to_owned(),
            draw: draw.to_owned(),
        });
    }
    let line = object.get("line")?.as_str()?;
    (object.len() == 2 && !line.is_empty()).then(|| Event::Line(line.to_owned()))
}

/// Reads only the bytes appended since the last check.
pub(crate) struct Feed {
    path: PathBuf,
    offset: u64,
    tail: Vec<u8>,
    discarding: bool,
}

impl Feed {
    pub(crate) fn new(copy: &Path) -> Self {
        Self {
            path: crate::game_store::copy_path(copy, EVENTS_FILE),
            offset: 0,
            tail: Vec::new(),
            discarding: false,
        }
    }

    /// The complete rows appended since the last call. Never fails: anything
    /// unexpected reads as no events.
    pub(crate) fn read(&mut self) -> Vec<Event> {
        let Ok(Some(bytes)) = self.fresh_bytes() else {
            return Vec::new();
        };
        let mut events = Vec::new();
        for row in bytes.split_inclusive(|byte| *byte == b'\n') {
            let Some(whole) = row.strip_suffix(b"\n") else {
                // Hold an incomplete row until the plugin finishes it.
                if self.discarding || row.len() as u64 > READ_LIMIT {
                    // A later chunk may start with a valid-looking suffix.
                    self.discarding = true;
                } else {
                    self.tail = row.to_vec();
                }
                break;
            };
            if !std::mem::take(&mut self.discarding) && whole.len() as u64 <= READ_LIMIT {
                events.extend(parse(whole));
            }
        }
        events
    }

    /// The held partial row plus the new bytes, or `None` when nothing new.
    fn fresh_bytes(&mut self) -> io::Result<Option<Vec<u8>>> {
        let meta = fs::symlink_metadata(&self.path)?;
        if !meta.is_file() {
            return Ok(None);
        }
        if meta.len() < self.offset {
            // A new session replaced the file: start over.
            self.offset = 0;
            self.tail.clear();
            self.discarding = false;
        }
        if meta.len() == self.offset {
            return Ok(None);
        }
        let mut file = fs::File::open(&self.path)?;
        file.seek(SeekFrom::Start(self.offset))?;
        let mut fresh = Vec::new();
        file.take(READ_LIMIT).read_to_end(&mut fresh)?;
        self.offset += fresh.len() as u64;
        if fresh.is_empty() {
            return Ok(None);
        }
        let mut bytes = std::mem::take(&mut self.tail);
        bytes.extend_from_slice(&fresh);
        Ok(Some(bytes))
    }
}

/// The map number of a data file name (`Map003.json`), if it is a map.
pub(crate) fn map_of(file: &str) -> Option<usize> {
    Path::new(file)
        .file_stem()?
        .to_str()?
        .strip_prefix("Map")?
        .parse()
        .ok()
}

/// What Translate knows about one batch, indexed by its position in the
/// play order computed before dispatch.
pub(crate) struct Batch<'a> {
    /// Labels, queued and name batches keep their place at the front.
    pub fixed: bool,
    /// The maps of the batch's lines. A batch that joins small scenes can
    /// hold lines from neighbouring maps in play order.
    pub maps: Vec<usize>,
    /// The scene of each line, in the order of `texts`; `None` for runtime
    /// text.
    pub scenes: Vec<Option<usize>>,
    pub texts: &'a [String],
    pub reads: Vec<&'a str>,
    pub writes: Vec<&'a str>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Target {
    Scene(usize),
    Batch(usize),
}

/// The promotion state and the constraints any reorder must keep.
pub(crate) struct Priority<'a> {
    batches: Vec<Batch<'a>>,
    by_text: HashMap<&'a str, Vec<usize>>,
    writers: HashMap<&'a str, Vec<usize>>,
    readers: HashMap<&'a str, Vec<usize>>,
    baseline: Vec<usize>,
    /// The most recent map and its direct-transfer neighbours.
    recent: Option<(usize, Vec<usize>)>,
    /// Scenes with an untranslated line on screen, most recent first.
    on_screen: Vec<Target>,
}

/// A summary of what one set of events changed, for the log.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Promotion {
    pub map: Option<usize>,
    pub lines: usize,
    pub moved: usize,
}

impl<'a> Priority<'a> {
    pub(crate) fn new(batches: Vec<Batch<'a>>) -> Self {
        let mut by_text = HashMap::<_, Vec<_>>::new();
        let mut writers = HashMap::<_, Vec<_>>::new();
        let mut readers = HashMap::<_, Vec<_>>::new();
        for (index, batch) in batches.iter().enumerate() {
            for text in batch.texts {
                by_text.entry(text.as_str()).or_default().push(index);
            }
            for write in &batch.writes {
                writers.entry(*write).or_default().push(index);
            }
            for read in &batch.reads {
                readers.entry(*read).or_default().push(index);
            }
        }
        Self {
            baseline: (0..batches.len()).collect(),
            batches,
            by_text,
            writers,
            readers,
            recent: None,
            on_screen: Vec::new(),
        }
    }

    pub(crate) fn set_baseline(&mut self, order: &[usize]) {
        for (rank, &index) in order.iter().enumerate() {
            self.baseline[index] = rank;
        }
    }

    /// Apply new events to the remaining dispatch order. `neighbours` names a
    /// map's direct-transfer targets. Returns what changed, or `None` when
    /// the order stays as it was.
    pub(crate) fn absorb(
        &mut self,
        events: Vec<Event>,
        remaining: &mut [usize],
        neighbours: &mut dyn FnMut(usize) -> Vec<usize>,
    ) -> Option<Promotion> {
        let pending: HashSet<_> = remaining.iter().copied().collect();
        let mut summary = Promotion::default();
        for event in events {
            match event {
                Event::Map(id) => {
                    let known = |id: usize| {
                        self.batches.iter().enumerate().any(|(index, batch)| {
                            batch.maps.contains(&id) && pending.contains(&index)
                        })
                    };
                    if self.recent.as_ref().is_some_and(|(map, _)| *map == id) {
                        continue;
                    }
                    let near: Vec<_> = neighbours(id)
                        .into_iter()
                        .filter(|near| *near != id)
                        .collect();
                    if !known(id) && !near.iter().any(|near| known(*near)) {
                        continue;
                    }
                    self.recent = Some((id, near));
                    summary.map = Some(id);
                }
                Event::Line(text) => {
                    let Some(indices) = self.by_text.get(text.as_str()) else {
                        continue;
                    };
                    // The scene of the line itself, so a batch that joins
                    // several scenes promotes only the one on screen.
                    let targets: Vec<_> = indices
                        .iter()
                        .filter(|index| pending.contains(index))
                        .flat_map(|&index| self.targets(index, Some(text.as_str())))
                        .collect();
                    if targets.is_empty() {
                        continue;
                    }
                    for target in targets.into_iter().rev() {
                        self.on_screen.retain(|seen| *seen != target);
                        self.on_screen.insert(0, target);
                    }
                    summary.lines += 1;
                }
                Event::NotRedrawn { .. } => {}
            }
        }
        if summary == Promotion::default() {
            return None;
        }
        let before = remaining.to_vec();
        self.reorder(remaining);
        summary.moved = before
            .iter()
            .zip(remaining.iter())
            .filter(|(a, b)| a != b)
            .count();
        Some(summary)
    }

    fn key(&self, index: usize) -> (bool, u8, usize, usize) {
        let batch = &self.batches[index];
        let index_rank = self.baseline[index];
        if batch.fixed {
            return (false, 0, 0, index_rank);
        }
        if let Some((map, near)) = &self.recent {
            if batch.maps.contains(map) {
                return (true, 0, 0, index_rank);
            }
            if let Some(rank) = batch
                .maps
                .iter()
                .filter_map(|id| near.iter().position(|near| near == id))
                .min()
            {
                return (true, 1, rank, index_rank);
            }
        }
        let targets = self.targets(index, None);
        match self
            .on_screen
            .iter()
            .position(|seen| targets.contains(seen))
        {
            Some(rank) => (true, 2, rank, index_rank),
            None => (true, 3, 0, index_rank),
        }
    }

    /// The promotion targets of a batch: the scene of each line, or the batch
    /// itself for a runtime line. With `text`, only that line's target.
    fn targets(&self, index: usize, text: Option<&str>) -> Vec<Target> {
        let batch = &self.batches[index];
        let target = |scene: &Option<usize>| match scene {
            Some(scene) => Target::Scene(*scene),
            None => Target::Batch(index),
        };
        if let Some(row) = text.and_then(|text| batch.texts.iter().position(|t| t == text)) {
            return vec![target(&batch.scenes[row])];
        }
        let mut targets = Vec::new();
        for scene in &batch.scenes {
            let scene = target(scene);
            if !targets.contains(&scene) {
                targets.push(scene);
            }
        }
        targets
    }

    /// Earlier batches (in the original order) that this batch must still
    /// follow: they write what it reads, or read what it writes.
    fn before(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        let batch = &self.batches[index];
        let (writers, readers) = (&self.writers, &self.readers);
        batch
            .reads
            .iter()
            .flat_map(move |read| writers.get(read).into_iter().flatten().copied())
            .chain(
                batch
                    .writes
                    .iter()
                    .flat_map(move |write| readers.get(write).into_iter().flatten().copied()),
            )
            .filter(move |other| *other < index)
    }

    /// Sort by priority, pulling each batch's prerequisites in ahead of it in
    /// their original order, so the result keeps every read/write order.
    fn reorder(&self, remaining: &mut [usize]) {
        self.reorder_by(remaining, |index| self.key(index));
    }

    pub(crate) fn reorder_by<K: Ord>(&self, remaining: &mut [usize], key: impl Fn(usize) -> K) {
        let pending: HashSet<_> = remaining.iter().copied().collect();
        let mut wanted = remaining.to_vec();
        wanted.sort_by_key(|index| key(*index));
        let mut placed = HashSet::new();
        let mut order = Vec::with_capacity(remaining.len());
        for start in wanted {
            // Depth-first over prerequisites, emitting each after its own.
            let mut stack = vec![(start, false)];
            while let Some((index, expanded)) = stack.pop() {
                if placed.contains(&index) {
                    continue;
                }
                if expanded {
                    placed.insert(index);
                    order.push(index);
                    continue;
                }
                stack.push((index, true));
                let mut first: Vec<_> = self
                    .before(index)
                    .filter(|other| pending.contains(other) && !placed.contains(other))
                    .collect();
                first.sort_unstable();
                first.dedup();
                // Reverse so the earliest prerequisite is placed first.
                stack.extend(first.into_iter().rev().map(|other| (other, false)));
            }
        }
        remaining.copy_from_slice(&order);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn rows_parse_strictly_and_unknown_shapes_are_ignored() {
        assert_eq!(parse(br#"{"v":1,"map":4}"#), Some(Event::Map(4)));
        assert_eq!(
            parse(r#"{"v":1,"line":"扉"}"#.as_bytes()),
            Some(Event::Line("扉".into()))
        );
        assert_eq!(
            parse(r#"{"v":1,"stale":"扉","draw":"bitmap"}"#.as_bytes()),
            Some(Event::NotRedrawn {
                text: "扉".into(),
                draw: "bitmap".into()
            })
        );
        for row in [
            &br#"{"v":1,"stale":"","draw":"bitmap"}"#[..],
            br#"{"v":1,"stale":"x"}"#,
            br#"{"v":1,"stale":"x","draw":"bitmap","more":1}"#,
        ] {
            assert_eq!(parse(row), None);
        }
        for row in [
            &br#"{"v":2,"map":4}"#[..],
            br#"{"v":1,"map":0}"#,
            br#"{"v":1,"map":-3}"#,
            br#"{"v":1,"map":"4"}"#,
            br#"{"v":1,"map":4,"x":1}"#,
            br#"{"v":1,"line":""}"#,
            br#"{"v":1,"line":7}"#,
            br#"{"v":1}"#,
            br#"[1]"#,
            br#"{"v":1,"map":4"#,
            b"\xff\xfe",
            b"",
        ] {
            assert_eq!(parse(row), None, "{}", String::from_utf8_lossy(row));
        }
    }

    #[test]
    fn the_feed_reads_appended_rows_once_and_holds_a_partial_row() {
        let dir = crate::platform::tests::TestDir::new();
        let mut feed = Feed::new(&dir.0);
        assert!(feed.read().is_empty(), "missing file reads as no events");
        let path = dir.0.join(EVENTS_FILE);
        fs::write(&path, "{\"v\":1,\"map\":2}\nnot json\n{\"v\":1,\"li").unwrap();
        assert_eq!(feed.read(), [Event::Map(2)]);
        assert!(feed.read().is_empty(), "nothing new");
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        io::Write::write_all(&mut file, "ne\":\"村\"}\n{\"v\":1,\"map\":3}\n".as_bytes()).unwrap();
        drop(file);
        assert_eq!(feed.read(), [Event::Line("村".into()), Event::Map(3)]);
        // A new session truncates the file: the feed starts over.
        fs::write(&path, "{\"v\":1,\"map\":9}\n").unwrap();
        assert_eq!(feed.read(), [Event::Map(9)]);
        // A directory in its place, or no file at all, is no events.
        fs::remove_file(&path).unwrap();
        assert!(feed.read().is_empty());
        fs::create_dir(&path).unwrap();
        assert!(feed.read().is_empty());
    }

    #[test]
    fn the_feed_skips_oversized_rows_through_their_newline() {
        let dir = crate::platform::tests::TestDir::new();
        for mut bytes in [
            vec![b' '; READ_LIMIT as usize],
            vec![b'x'; 2 * READ_LIMIT as usize],
        ] {
            let mut feed = Feed::new(&dir.0);
            bytes.extend(b"{\"v\":1,\"map\":2}\n{\"v\":1,\"map\":4}\n");
            fs::write(dir.0.join(EVENTS_FILE), bytes).unwrap();
            let events: Vec<_> = (0..4).flat_map(|_| feed.read()).collect();
            assert_eq!(events, [Event::Map(4)]);
        }
    }

    fn batch<'a>(map: Option<usize>, scene: Option<usize>, texts: &'a [String]) -> Batch<'a> {
        Batch {
            fixed: false,
            maps: map.into_iter().collect(),
            scenes: vec![scene; texts.len()],
            texts,
            reads: Vec::new(),
            writes: texts.iter().map(String::as_str).collect(),
        }
    }

    #[test]
    fn recent_map_then_neighbours_then_on_screen_scenes_then_play_order() {
        let t: Vec<_> = (0..8).map(|i| texts(&[&format!("line {i}")])).collect();
        let mut names = batch(None, Some(0), &t[0]);
        names.fixed = true;
        let batches = vec![
            names,                          // 0: names stay first
            batch(Some(1), Some(1), &t[1]), // 1: map 1
            batch(Some(2), Some(2), &t[2]), // 2: map 2
            batch(Some(3), Some(3), &t[3]), // 3: map 3, scene 3
            batch(Some(3), Some(3), &t[4]), // 4: map 3, scene 3
            batch(Some(4), Some(4), &t[5]), // 5: map 4
            batch(Some(5), Some(5), &t[6]), // 6: map 5, on screen
            batch(None, None, &t[7]),       // 7: runtime text
        ];
        let mut priority = Priority::new(batches);
        let mut order: Vec<_> = (0..8).collect();
        let mut graph = |id| match id {
            4 => vec![2, 4, 9],
            _ => Vec::new(),
        };
        let events = vec![
            Event::Line("line 6".into()),
            Event::Line("line 7".into()),
            Event::Line("unknown".into()),
            Event::Map(99),
            Event::Map(4),
        ];
        let summary = priority.absorb(events, &mut order, &mut graph).unwrap();
        assert_eq!(summary.map, Some(4));
        assert_eq!(summary.lines, 2);
        // Map 4, its neighbour map 2, the on-screen runtime line and scene
        // (most recent first), then the rest in play order.
        assert_eq!(order, [0, 5, 2, 7, 6, 1, 3, 4]);

        // Dispatch two, then a line in scene 3 promotes the whole scene.
        let summary = priority
            .absorb(
                vec![Event::Line("line 4".into())],
                &mut order[2..],
                &mut graph,
            )
            .unwrap();
        assert_eq!(summary.lines, 1);
        assert_eq!(order, [0, 5, 2, 3, 4, 7, 6, 1]);

        // Repeats, unknown lines and already sent batches change nothing.
        let repeat = vec![
            Event::Map(4),
            Event::Line("line 5".into()),
            Event::Line("nope".into()),
        ];
        assert_eq!(priority.absorb(repeat, &mut order[3..], &mut graph), None);
        assert_eq!(order, [0, 5, 2, 3, 4, 7, 6, 1]);
    }

    #[test]
    fn a_joined_batch_moves_for_any_of_its_maps_and_scenes() {
        let t: Vec<_> = (0..4).map(|i| texts(&[&format!("line {i}")])).collect();
        let joined = texts(&["map 2 line", "map 3 line"]);
        let mut both = batch(Some(2), None, &joined);
        both.maps = vec![2, 3];
        both.scenes = vec![Some(20), Some(30)];
        let batches = vec![
            batch(Some(1), Some(1), &t[0]),
            batch(Some(1), Some(1), &t[1]),
            both,
            batch(Some(3), Some(30), &t[2]),
            batch(Some(4), Some(4), &t[3]),
        ];
        let mut priority = Priority::new(batches);
        let mut order: Vec<_> = (0..5).collect();
        priority
            .absorb(vec![Event::Map(3)], &mut order, &mut |_| Vec::new())
            .unwrap();
        assert_eq!(order, [2, 3, 0, 1, 4]);
        // A line on screen promotes its own scene: scene 30 also covers the
        // later map 3 batch, but not scene 20.
        let mut order: Vec<_> = (0..5).collect();
        let mut priority = Priority::new(
            [
                batch(Some(1), Some(1), &t[0]),
                batch(Some(1), Some(1), &t[1]),
                batch(Some(9), Some(20), &t[2]),
                batch(Some(3), Some(30), &t[3]),
            ]
            .into_iter()
            .chain(std::iter::once({
                let mut both = batch(None, None, &joined);
                both.scenes = vec![Some(20), Some(30)];
                both
            }))
            .collect(),
        );
        priority
            .absorb(
                vec![Event::Line("map 3 line".into())],
                &mut order,
                &mut |_| Vec::new(),
            )
            .unwrap();
        assert_eq!(order, [3, 4, 0, 1, 2]);
    }

    #[test]
    fn a_promoted_batch_brings_the_batches_it_depends_on() {
        let t: Vec<_> = (0..4).map(|i| texts(&[&format!("line {i}")])).collect();
        let mut batches = vec![
            batch(Some(1), Some(0), &t[0]),
            batch(Some(2), Some(1), &t[1]),
            batch(Some(3), Some(2), &t[2]),
            batch(Some(4), Some(3), &t[3]),
        ];
        // Map 4's prompt reads the name batch 1 writes, and batch 2 read map
        // 4's source before map 4 was answered: both stay ahead of map 4.
        batches[3].reads = vec!["line 1"];
        batches[2].reads = vec!["line 3"];
        let mut priority = Priority::new(batches);
        let mut order: Vec<_> = (0..4).collect();
        priority
            .absorb(vec![Event::Map(4)], &mut order, &mut |_| Vec::new())
            .unwrap();
        assert_eq!(order, [1, 2, 3, 0]);
        // Map 3 needs nothing earlier; map 4 still waits for 1 and 2.
        priority
            .absorb(vec![Event::Map(3)], &mut order, &mut |_| Vec::new())
            .unwrap();
        assert_eq!(order, [2, 0, 1, 3]);
    }
}
