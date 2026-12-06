use crate::{
    account::skin::{self, Error},
    api::Https,
    game_directory::GameDirectory,
    message::Message,
    ui::art::skin::{Portrait, portrait},
};
use iced::{Task, task};
use std::collections::HashMap;

/// Skin portraits for the accounts the page currently shows, keyed by name so
/// the Home info bar and the Accounts tiles share one lookup.
#[derive(Default)]
pub(crate) struct Preview {
    https: Https,
    entries: HashMap<String, Entry>,
    generation: u64,
}

struct Entry {
    generation: u64,
    request: Option<task::Handle>,
    result: Option<Result<Portrait, Error>>,
}

impl Preview {
    /// Starts a fetch for every requested name that has no usable portrait yet.
    /// Names that are no longer requested are dropped so leaving the Accounts
    /// page releases their surfaces; `retry_unavailable` re-requests transient
    /// failures once, when the Accounts page is (re)opened.
    pub(crate) fn sync(&mut self, retry_unavailable: bool, names: &[&str]) -> Vec<Task<Message>> {
        self.entries
            .retain(|key, _| names.iter().any(|name| name.eq_ignore_ascii_case(key)));
        let mut tasks = Vec::new();
        for name in names {
            let key = name.to_ascii_lowercase();
            if let Some(entry) = self.entries.get(&key) {
                let retry =
                    retry_unavailable && matches!(entry.result, Some(Err(Error::Unavailable)));
                if !retry {
                    continue;
                }
            }
            self.generation = self.generation.wrapping_add(1);
            let generation = self.generation;
            let https = self.https.clone();
            let name = (*name).to_owned();
            let (task, handle) = Task::perform(
                async move {
                    let cache_dir = GameDirectory::discover().ok().and_then(|directory| {
                        directory.prepare_cache().ok()?;
                        Some(directory.skin_cache())
                    });
                    let skin = tokio::time::timeout(
                        std::time::Duration::from_secs(10),
                        skin::lookup_cached(&https, cache_dir.as_deref(), &name),
                    )
                    .await
                    .map_err(|_| Error::Unavailable)??;
                    Ok(portrait(&skin))
                },
                move |result| Message::ProfileSkinReady(generation, result),
            )
            .abortable();
            self.entries.insert(
                key,
                Entry {
                    generation,
                    request: Some(handle.abort_on_drop()),
                    result: None,
                },
            );
            tasks.push(task);
        }
        tasks
    }

    pub(crate) fn complete(&mut self, generation: u64, result: Result<Portrait, Error>) {
        if let Some(entry) = self
            .entries
            .values_mut()
            .find(|entry| entry.generation == generation)
            && entry.request.take().is_some()
        {
            entry.result = Some(result);
        }
    }

    /// The finished portrait for `name`, or `None` while it loads, after a
    /// failure, or when the name is not part of the requested set.
    pub(crate) fn portrait(&self, name: &str) -> Option<&Portrait> {
        self.entries
            .get(&name.to_ascii_lowercase())?
            .result
            .as_ref()?
            .as_ref()
            .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn portrait() -> Portrait {
        Portrait {
            bust: iced::widget::image::Handle::from_rgba(1, 1, vec![255; 4]),
        }
    }

    fn generation_of(preview: &Preview, name: &str) -> u64 {
        preview.entries[&name.to_ascii_lowercase()].generation
    }

    #[test]
    fn loads_each_requested_name_once_and_drops_names_no_longer_present() {
        let mut preview = Preview::default();
        assert_eq!(preview.sync(false, &["FirstPlayer"]).len(), 1);
        let first = generation_of(&preview, "FirstPlayer");
        // The same name in another casing is the same account picture.
        assert!(preview.sync(false, &["FIRSTPLAYER"]).is_empty());
        preview.complete(first, Ok(portrait()));
        assert!(preview.portrait("FirstPlayer").is_some());

        assert_eq!(
            preview.sync(false, &["FirstPlayer", "SecondPlayer"]).len(),
            1
        );
        let second = generation_of(&preview, "SecondPlayer");
        // Dropping a name releases it and ignores its late result.
        assert_eq!(preview.sync(false, &["SecondPlayer"]).len(), 0);
        assert!(preview.portrait("FirstPlayer").is_none());
        preview.complete(first, Ok(portrait()));
        assert!(preview.portrait("FirstPlayer").is_none());
        preview.complete(second, Ok(portrait()));
        assert!(preview.portrait("SecondPlayer").is_some());

        assert!(preview.sync(false, &[]).is_empty());
        assert!(preview.portrait("SecondPlayer").is_none());
    }

    #[test]
    fn only_transient_failures_are_retried_when_the_accounts_page_reopens() {
        let mut preview = Preview::default();
        assert_eq!(preview.sync(false, &["Player"]).len(), 1);
        let generation = generation_of(&preview, "Player");
        preview.complete(generation, Err(Error::Missing));
        // A name without a public skin is not refetched on every visit.
        assert!(preview.sync(true, &["Player"]).is_empty());
        assert!(preview.portrait("Player").is_none());

        preview.sync(false, &["OtherPlayer"]);
        let other = generation_of(&preview, "OtherPlayer");
        preview.complete(other, Err(Error::Unavailable));
        assert!(preview.sync(false, &["OtherPlayer"]).is_empty());
        assert_eq!(preview.sync(true, &["OtherPlayer"]).len(), 1);
        assert!(preview.portrait("OtherPlayer").is_none());
    }

    #[test]
    fn a_restarted_request_ignores_the_previous_attempt_result() {
        let mut preview = Preview::default();
        preview.sync(false, &["Player"]);
        let first = generation_of(&preview, "Player");
        preview.complete(first, Err(Error::Unavailable));

        assert_eq!(preview.sync(true, &["Player"]).len(), 1);
        let second = generation_of(&preview, "Player");
        assert_ne!(first, second);

        preview.complete(first, Ok(portrait()));
        assert!(preview.portrait("Player").is_none());
        preview.complete(second, Ok(portrait()));
        assert!(preview.portrait("Player").is_some());
    }
}
