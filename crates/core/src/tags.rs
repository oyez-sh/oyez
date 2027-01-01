//! A task's tags (`tags: [auth, backend]`, decisions.md §3): words, read forgivingly and matched in
//! any case, each kept as first written.

/// The tags in `items`, as a file or a field writes them: each a word, split at spaces and commas,
/// a `#` before it not its own; once each in any case, as first written.
pub fn words<'a>(items: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut words: Vec<&str> = Vec::new();
    let split = items.into_iter().flat_map(|item| item.split(|c: char| c.is_whitespace() || c == ','));
    for word in split.map(|word| word.trim_start_matches('#')).filter(|word| !word.is_empty()) {
        if !words.iter().any(|known| same(known, word)) {
            words.push(word);
        }
    }
    words
}

/// Whether two tags are one: in any case.
pub fn same(a: &str, b: &str) -> bool {
    lower(a).eq(lower(b))
}

fn lower(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().flat_map(char::to_lowercase)
}

/// What is typed in go to or search, read for tags: its `#words`, and the rest as typed.
#[derive(Debug, PartialEq, Eq)]
pub struct Typed<'a> {
    pub tags: Vec<&'a str>,
    pub rest: String,
}

/// A word starting with `#` is a tag (`#auth drag`: tagged auth, and `drag`); a lone `#` is
/// nothing. With none, the rest is the query untouched.
pub fn typed(query: &str) -> Typed<'_> {
    if !query.split_whitespace().any(|word| word.starts_with('#')) {
        return Typed { tags: Vec::new(), rest: query.to_string() };
    }
    let (tags, rest): (Vec<&str>, Vec<&str>) = query.split_whitespace().partition(|word| word.starts_with('#'));
    let tags = tags.into_iter().map(|tag| tag.trim_start_matches('#')).filter(|tag| !tag.is_empty()).collect();
    Typed { tags, rest: rest.join(" ") }
}

/// What a task list is asked for (`oyez task list`, `list_tasks`), read once to check every task
/// against, as an agent would mean it (David, 1 January 2027: not strict): its `#tags` a task has
/// (`has`), and every other word in its title or id, in any case and any order. Nothing typed
/// lists all.
pub struct Listing<'a> {
    tags: Vec<&'a str>,
    /// Its other words, in lower case.
    words: Vec<String>,
}

impl<'a> Listing<'a> {
    pub fn new(query: &'a str) -> Listing<'a> {
        let typed = typed(query);
        let words = typed.rest.split_whitespace().map(str::to_lowercase).collect();
        Listing { tags: typed.tags, words }
    }

    pub fn is_empty(&self) -> bool {
        self.tags.is_empty() && self.words.is_empty()
    }

    /// Whether it lists a task titled `title`, with `id` and `tags`: each lowered once, for all its
    /// words.
    pub fn lists(&self, title: Option<&str>, id: &str, tags: &[impl AsRef<str>]) -> bool {
        if !has(tags, &self.tags) {
            return false;
        }
        if self.words.is_empty() {
            return true;
        }
        let (title, id) = (title.map(str::to_lowercase), id.to_lowercase());
        let holds = |word: &String| {
            title.as_deref().is_some_and(|title| title.contains(word.as_str())) || id.contains(word.as_str())
        };
        self.words.iter().all(holds)
    }
}

/// Whether a task tagged `tags` is one `wanted` asks for: each of them starts one of its tags, in
/// any case, so a tag half typed already finds.
pub fn has(tags: &[impl AsRef<str>], wanted: &[&str]) -> bool {
    let starts = |tag: &str, typed: &str| {
        let mut tag = lower(tag);
        lower(typed).all(|letter| tag.next() == Some(letter))
    };
    wanted.iter().all(|typed| tags.iter().any(|tag| starts(tag.as_ref(), typed)))
}

/// Every tag of `tasks` and how many have it, the most used first, then by name; each once, as
/// first written.
pub fn by_use<'a>(tasks: impl IntoIterator<Item = &'a [String]>) -> Vec<(String, usize)> {
    // Keyed in lower case, so `App` and `app` are one; the first spelling kept.
    let mut counted: std::collections::HashMap<String, (usize, &str)> = std::collections::HashMap::new();
    for tag in tasks.into_iter().flatten() {
        counted.entry(tag.to_lowercase()).or_insert((0, tag)).0 += 1;
    }
    let mut tags: Vec<(String, (usize, &str))> = counted.into_iter().collect();
    tags.sort_by(|(a_key, (a, _)), (b_key, (b, _))| b.cmp(a).then_with(|| a_key.cmp(b_key)));
    tags.into_iter().map(|(_, (count, tag))| (tag.to_string(), count)).collect()
}

/// The vault's tags, to offer (`by_use`): its tasks walked once.
pub fn of_vault(vault: &crate::vault::Vault) -> Vec<(String, usize)> {
    by_use(vault.boards().flat_map(|board| board.tasks()).map(|task| task.tags.as_slice()))
}

/// The most a tags field offers at once.
pub const OFFERED: usize = 5;

/// What a tags field offers as `typed` is typed: the `known` tags (`by_use`'s order) that start
/// with its last word, the one being typed, in any case; none it already has, none once a space or
/// comma ends it, at most `OFFERED`.
pub fn offered<'a>(typed: &str, known: &'a [(String, usize)]) -> Vec<&'a (String, usize)> {
    let (before, last) = typed.split_at(last_word(typed));
    let last = last.trim_start_matches('#');
    if last.is_empty() {
        return Vec::new();
    }
    let typed_before = words([before]);
    let wanted = [last];
    known
        .iter()
        .filter(|(tag, _)| has(&[tag], &wanted) && !same(tag, last) && !typed_before.iter().any(|had| same(had, tag)))
        .take(OFFERED)
        .collect()
}

/// `typed` with its last word, the one being typed, become `tag`, and a space after it for the
/// next.
pub fn completed(typed: &str, tag: &str) -> String {
    format!("{}{tag} ", &typed[..last_word(typed)])
}

/// Where the last word of `typed` starts: after its last space or comma.
fn last_word(typed: &str) -> usize {
    typed
        .rfind(|c: char| c.is_whitespace() || c == ',')
        .map_or(0, |at| at + typed[at..].chars().next().map_or(1, char::len_utf8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tags_field_offers_the_known_tags_its_last_word_starts_none_it_has() {
        let known: Vec<(String, usize)> =
            ["copy", "core", "app", "Config", "a", "b", "c", "d", "e"].map(|tag| (tag.to_string(), 1)).to_vec();
        let offered = |typed| offered(typed, &known).into_iter().map(|(tag, _)| tag.as_str()).collect::<Vec<_>>();
        assert_eq!(offered("app co"), ["copy", "core", "Config"]);
        assert_eq!(offered("CO"), ["copy", "core", "Config"], "in any case");
        assert_eq!(offered("copy, co"), ["core", "Config"], "none it has");
        assert_eq!(offered("app "), Vec::<&str>::new(), "a word ended: none");
        assert_eq!(offered(""), Vec::<&str>::new());
        assert_eq!(offered("#c"), ["copy", "core", "Config"], "its # not its own, `c` typed whole");
        let many: Vec<(String, usize)> = (0..9).map(|n| (format!("t{n}"), 1)).collect();
        assert_eq!(super::offered("t", &many).len(), OFFERED);
        assert_eq!(offered("copy"), Vec::<&str>::new(), "typed whole: nothing to offer");
    }

    #[test]
    fn taking_a_tag_finishes_the_word_being_typed() {
        assert_eq!(completed("app co", "copy"), "app copy ");
        assert_eq!(completed("app,co", "copy"), "app,copy ");
        assert_eq!(completed("#co", "copy"), "copy ");
        assert_eq!(completed("app ", "copy"), "app copy ");
    }

    #[test]
    fn the_vault_s_tags_most_used_first_then_by_name_once_each() {
        let tasks: Vec<Vec<String>> = [&["web", "copy"][..], &["App"], &["app", "auth"], &["web"], &["app"], &[]]
            .iter()
            .map(|tags| tags.iter().map(|tag| tag.to_string()).collect())
            .collect();
        let counted = [("App", 3), ("web", 2), ("auth", 1), ("copy", 1)].map(|(tag, count)| (tag.to_string(), count));
        assert_eq!(by_use(tasks.iter().map(Vec::as_slice)), counted);
    }

    #[test]
    fn a_word_typed_with_a_hash_is_a_tag_the_rest_as_typed() {
        assert_eq!(typed("#auth drag cards"), Typed { tags: vec!["auth"], rest: "drag cards".into() });
        assert_eq!(typed("drag #auth  #ui"), Typed { tags: vec!["auth", "ui"], rest: "drag".into() });
        assert_eq!(typed("fix the #1 bug"), Typed { tags: vec!["1"], rest: "fix the bug".into() });
        assert_eq!(typed("# heading"), Typed { tags: vec![], rest: "heading".into() }, "a lone # is no tag");
        assert_eq!(typed("drag cards"), Typed { tags: vec![], rest: "drag cards".into() });
    }

    #[test]
    fn a_task_is_listed_by_its_hash_tags_and_each_other_word_in_its_title_or_id_in_any_order() {
        let (title, id, tags) = (Some("Pricing page for the annual Plan"), "pricing-annual", ["web", "copy"]);
        let lists = |query| Listing::new(query).lists(title, id, &tags);
        assert!(lists(""), "nothing typed: all");
        assert!(lists("#web"));
        assert!(lists("#web #copy plan annual"), "any order, any case");
        assert!(!lists("web pricing"), "a word with no # is in its title or id, never its tags");
        assert!(lists("pricing-ann"), "or in its id");
        assert!(!lists("#pricing"), "with a #, only a tag");
        assert!(!lists("#web monthly"), "every word");
        assert!(!lists("#app"));
        assert!(lists("  #WEB   PLAN  "));
        assert!(!lists("anything"));
        assert!(Listing::new("plan").lists(None, "plan-x", &[] as &[&str]), "no title: its id");
        assert!(Listing::new("  ").is_empty() && !Listing::new("#a").is_empty());
    }

    #[test]
    fn a_task_is_one_asked_for_when_each_tag_typed_starts_one_of_its_tags_in_any_case() {
        assert!(has(&["App", "auth"], &["app"]));
        assert!(has(&["app", "auth"], &["AU", "ap"]), "as it is typed");
        assert!(!has(&["app"], &["web"]));
        assert!(!has(&["app"], &["app", "web"]), "every one");
        assert!(has(&["app"], &[]), "none asked");
    }
}
