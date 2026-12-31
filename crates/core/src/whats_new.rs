//! What's new, after an update (`oyez-whats-new`): the first launch of a new version says
//! `new in 0.4 ↗` in the status bar, and under the pointer every release since the one last
//! launched. Pure: the app reads `CHANGELOG.md` as it was built, and keeps the version last
//! launched in `updates.json`.

use std::path::{Path, PathBuf};

use crate::json::Json;
use crate::updates::{Brings, Brought, EARLIER, Earlier, NOTES, Version};

/// What the first launch of a version says: its version, the one launched before it, and each
/// release between them, newest first, the version itself at the top, as many as the update
/// card lists, then `earlier releases`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhatsNew {
    pub version: Version,
    pub since: Version,
    pub brings: Brings,
}

impl WhatsNew {
    /// The status bar's words, before the arrow: `new in 0.4`.
    pub fn said(&self) -> String {
        format!("new in {}", self.version.said())
    }

    /// What the card says above its rows: `new since 0.3.0`.
    pub fn since_said(&self) -> String {
        format!("new since {}", self.since)
    }

    /// The newest release's notes, which the banner opens.
    pub fn notes(&self) -> &str {
        // Never empty: `whats_new` puts the version itself first.
        self.brings.rows.first().map_or(NOTES, |newest| newest.notes.as_str())
    }
}

/// The version launched before this one, as this Mac knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Last {
    /// oyez never ran here: the welcome's launch, not the banner's.
    Never,
    /// oyez ran here before it kept what it launched: a version older than this one.
    NotKept,
    Launched(Version),
}

/// What the `running` version's launch says, `last` the one before, `releases` the changelog's:
/// nothing on the first launch, on the same version or an older one, or for a build whose version
/// has no headline.
pub fn whats_new(running: Version, last: Last, releases: &[Earlier]) -> Option<WhatsNew> {
    // The build's own headline, or no banner.
    releases.iter().find(|release| release.version == running)?;
    let since = match last {
        Last::Never => return None,
        Last::Launched(since) => since,
        // The release just before this one: the least it can be new since.
        Last::NotKept => releases.iter().map(|release| release.version).filter(|listed| *listed < running).max()?,
    };
    if since >= running {
        return None;
    }
    let mut new: Vec<&Earlier> =
        releases.iter().filter(|release| release.version > since && release.version <= running).collect();
    new.sort_by_key(|release| std::cmp::Reverse(release.version));
    new.dedup_by_key(|release| release.version);
    let more = new.len() > EARLIER;
    let rows = new.into_iter().take(EARLIER).map(|release| Brought {
        version: release.version,
        headline: release.headline.clone(),
        notes: format!("{NOTES}{}", release.version),
    });
    Some(WhatsNew { version: running, since, brings: Brings { rows: rows.collect(), more } })
}

/// The releases in a changelog, as written (newest first): each entry with a version and a
/// headline, the others left out.
pub fn releases(changelog: &str) -> Vec<Earlier> {
    let mut lines = changelog.lines().peekable();
    let mut releases = Vec::new();
    while let Some(line) = lines.next() {
        let Some(heading) = line.strip_prefix("## ") else { continue };
        let version = heading.split_whitespace().next().and_then(Version::parse);
        let said = lines.peek().copied().and_then(headline);
        releases.extend(version.zip(said).map(|(version, said)| Earlier { version, headline: said.to_string() }));
    }
    releases
}

/// The headline an entry's first line under its heading gives: a line of words, not a list item
/// or a heading.
pub fn headline(line: &str) -> Option<&str> {
    let line = line.trim();
    (!line.is_empty() && !line.starts_with(['-', '*', '#'])).then_some(line)
}

/// The file keeping the version last launched, in oyez's folder.
pub fn file(home: &Path) -> PathBuf {
    crate::settings::support_dir(home).join("updates.json")
}

/// What `updates.json` says was last launched, `ran_before` whether oyez's folder held its
/// settings: a file it cannot read is a version before it, never the first launch.
pub fn last(kept: Option<&str>, ran_before: bool) -> Last {
    let Some(kept) = kept else {
        return if ran_before { Last::NotKept } else { Last::Never };
    };
    let launched = Json::parse(kept).ok().and_then(|kept| kept.get("launched")?.as_str().and_then(Version::parse));
    launched.map_or(Last::NotKept, Last::Launched)
}

/// The version to keep as launched once `running` starts after `last`: the newest launched, so
/// a version gone back to and left again never says its news twice.
pub fn to_keep(running: Version, last: Last) -> Option<Version> {
    match last {
        Last::Launched(kept) if kept >= running => None,
        _ => Some(running),
    }
}

/// Keeps `version` as launched in `file`, its folder made.
pub fn keep(file: &Path, version: Version) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    crate::fs::write_atomic(file, launched(version).as_bytes())
}

/// What `updates.json` holds once `version` launched.
fn launched(version: Version) -> String {
    format!("{}\n", Json::object([("launched", Json::str(version.to_string()))]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    const CHANGELOG: &str = "# Changelog\n\nEach version's entry opens with its headline.\n\n\
        ## 0.4.0 · 2026-12-29\noyez is open source, under MIT.\n\n- a change\n\n\
        ## 0.3.0 · 2026-12-16\nEvery pane has a name you can say.\n\n- a change\n\n\
        ## 0.2.0 · 2026-12-14\nUpdate oyez in one click.\n\n\
        ## 0.1.1 · 2026-12-14\n- a fix, no headline\n\n\
        ## 0.1.0 · 2026-12-13\nNever leave an agent waiting.\n";

    fn listed() -> Vec<Earlier> {
        releases(CHANGELOG)
    }

    fn versions(new: &WhatsNew) -> Vec<String> {
        new.brings.rows.iter().map(|row| row.version.to_string()).collect()
    }

    #[test]
    fn the_changelog_gives_each_release_with_a_headline_newest_first() {
        let releases = listed();
        let said: Vec<(String, &str)> =
            releases.iter().map(|release| (release.version.to_string(), release.headline.as_str())).collect();
        assert_eq!(
            said,
            [
                ("0.4.0".into(), "oyez is open source, under MIT."),
                ("0.3.0".into(), "Every pane has a name you can say."),
                ("0.2.0".into(), "Update oyez in one click."),
                ("0.1.0".into(), "Never leave an agent waiting."),
            ]
        );
    }

    #[test]
    fn a_heading_that_is_not_a_version_is_left_out() {
        let releases = releases("## unreleased\nSoon\n\n## 0.2.0\nReorder your boards\n");
        assert_eq!(releases, [Earlier { version: version("0.2.0"), headline: "Reorder your boards".into() }]);
    }

    #[test]
    fn the_first_launch_of_a_new_version_says_it_and_its_headline() {
        let new = whats_new(version("0.4.0"), Last::Launched(version("0.3.0")), &listed()).unwrap();
        assert_eq!(new.said(), "new in 0.4");
        assert_eq!(new.since_said(), "new since 0.3.0");
        assert_eq!(
            new.brings.rows,
            [Brought {
                version: version("0.4.0"),
                headline: "oyez is open source, under MIT.".into(),
                notes: "https://oyez.sh/docs/releases/0.4.0".into(),
            }]
        );
        assert_eq!(new.notes(), "https://oyez.sh/docs/releases/0.4.0");
    }

    #[test]
    fn releases_skipped_are_each_a_row_newest_first() {
        let new = whats_new(version("0.4.0"), Last::Launched(version("0.1.0")), &listed()).unwrap();
        assert_eq!(versions(&new), ["0.4.0", "0.3.0", "0.2.0"]);
        assert_eq!(new.since_said(), "new since 0.1.0");
        assert_eq!(new.brings.rows[2].notes, "https://oyez.sh/docs/releases/0.2.0");
        // Still the newest's notes, and its version, the banner says.
        assert_eq!((new.said().as_str(), new.notes()), ("new in 0.4", "https://oyez.sh/docs/releases/0.4.0"));
    }

    #[test]
    fn as_many_releases_as_the_update_card_lists_then_earlier_releases() {
        let many: String = (1..=25).rev().map(|minor| format!("## 0.{minor}.0\nWhat 0.{minor} brings\n\n")).collect();
        let new = whats_new(version("0.25.0"), Last::Launched(version("0.1.0")), &releases(&many)).unwrap();
        assert_eq!(new.brings.rows.len(), crate::updates::EARLIER);
        assert_eq!(new.brings.rows[0].version, version("0.25.0"), "the newest kept");
        assert!(new.brings.more, "the card ends with earlier releases");
        let few = whats_new(version("0.4.0"), Last::Launched(version("0.1.0")), &listed()).unwrap();
        assert!(!few.brings.more, "every release since is listed");
    }

    #[test]
    fn a_patch_says_its_whole_version() {
        let releases = releases("## 0.4.1\nA hook's pane keeps its scroll.\n\n## 0.4.0\nOpen source.\n");
        let new = whats_new(version("0.4.1"), Last::Launched(version("0.4.0")), &releases).unwrap();
        assert_eq!(new.said(), "new in 0.4.1");
    }

    #[test]
    fn nothing_on_the_first_launch_the_same_version_or_a_downgrade() {
        let running = version("0.3.0");
        assert_eq!(whats_new(running, Last::Never, &listed()), None);
        assert_eq!(whats_new(running, Last::Launched(version("0.3.0")), &listed()), None);
        assert_eq!(whats_new(running, Last::Launched(version("0.4.0")), &listed()), None);
    }

    #[test]
    fn nothing_for_a_build_without_a_headline() {
        // 0.1.1's entry has none, and 0.5.0 has no entry at all.
        assert_eq!(whats_new(version("0.1.1"), Last::Launched(version("0.1.0")), &listed()), None);
        assert_eq!(whats_new(version("0.5.0"), Last::Launched(version("0.4.0")), &listed()), None);
    }

    #[test]
    fn a_version_launched_before_oyez_kept_it_says_this_one_since_the_one_before() {
        let new = whats_new(version("0.4.0"), Last::NotKept, &listed()).unwrap();
        assert_eq!(versions(&new), ["0.4.0"]);
        assert_eq!(new.since_said(), "new since 0.3.0");
        // The first release has none before it to be new since.
        assert_eq!(whats_new(version("0.1.0"), Last::NotKept, &listed()), None);
    }

    #[test]
    fn the_version_launched_is_kept_in_oyezs_folder_and_read_back() {
        let dir = std::env::temp_dir().join(format!("oyez-whats-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = file(&dir.join("home"));
        keep(&file, version("0.4.0")).unwrap();
        let kept = std::fs::read_to_string(&file).unwrap();
        assert_eq!(kept, "{\"launched\":\"0.4.0\"}\n", "the folder made, the version only");
        assert_eq!(last(Some(&kept), true), Last::Launched(version("0.4.0")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_newest_version_launched_is_kept() {
        let running = version("0.4.0");
        assert_eq!(to_keep(running, Last::Never), Some(running));
        assert_eq!(to_keep(running, Last::NotKept), Some(running));
        assert_eq!(to_keep(running, Last::Launched(version("0.3.0"))), Some(running));
        assert_eq!(to_keep(running, Last::Launched(version("0.4.0"))), None, "kept already");
        assert_eq!(to_keep(running, Last::Launched(version("0.5.0"))), None, "a downgrade keeps the newer");
    }

    #[test]
    fn no_file_is_the_first_launch_only_when_oyez_never_ran_here() {
        assert_eq!(last(None, false), Last::Never);
        assert_eq!(last(None, true), Last::NotKept);
    }

    #[test]
    fn a_file_it_cannot_read_is_a_version_before_this_one() {
        for kept in ["", "{", "{}", r#"{"launched":"v0.4"}"#, r#"{"launched":4}"#] {
            assert_eq!(last(Some(kept), true), Last::NotKept, "{kept:?}");
            assert_eq!(last(Some(kept), false), Last::NotKept, "{kept:?}");
        }
    }

    #[test]
    fn the_file_is_in_oyezs_folder() {
        assert_eq!(file(Path::new("/Users/me")), Path::new("/Users/me/Library/Application Support/oyez/updates.json"));
    }
}
