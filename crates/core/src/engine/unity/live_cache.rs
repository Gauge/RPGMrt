use crate::cache::{file_revision, game_cache_files, FileRevision, TranslationCache};
use anyhow::Result;
use std::path::{Path, PathBuf};

/// A play worker reuses the latest read-only answers until a cache file or
/// the language pair changes. Recording revisions before acquiring the
/// cache lock makes a concurrent replacement cause another refresh.
#[derive(Default)]
pub(super) struct LiveCache {
    pair: Option<Pair>,
}

struct Pair {
    paths: Vec<PathBuf>,
    source: String,
    target: String,
    read: Option<(Vec<Option<FileRevision>>, TranslationCache)>,
}

impl LiveCache {
    pub(super) fn read(
        &mut self,
        game: &Path,
        source: &str,
        target: &str,
    ) -> Result<&TranslationCache> {
        if self
            .pair
            .as_ref()
            .is_none_or(|p| p.source != source || p.target != target)
        {
            self.pair = Some(Pair {
                paths: game_cache_files(game, source, target)?,
                source: source.to_owned(),
                target: target.to_owned(),
                read: None,
            });
        }
        let pair = self.pair.as_mut().expect("pair chosen");
        let current: Vec<_> = pair
            .paths
            .iter()
            .map(|path| file_revision(path))
            .collect::<Result<_>>()?;
        if pair.read.as_ref().is_none_or(|(prev, _)| *prev != current) {
            pair.read = Some((current, TranslationCache::for_game(game, source, target)?));
        }
        Ok(&pair.read.as_ref().expect("cache opened").1)
    }
}
