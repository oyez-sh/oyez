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
    /// Its `@people`, any of whom a task is assigned to (as a view reads them, `Filter`).
    people: Vec<Person>,
    /// Its other words, in lower case.
    words: Vec<String>,
}

impl<'a> Listing<'a> {
    pub fn new(query: &'a str) -> Listing<'a> {
        let typed = typed(query);
        let (people, words): (Vec<&str>, Vec<&str>) =
            typed.rest.split_whitespace().partition(|word| word.starts_with('@'));
        let people = Filter::read(&people.join(" ")).people;
        Listing { tags: typed.tags, people, words: words.into_iter().map(str::to_lowercase).collect() }
    }

    pub fn is_empty(&self) -> bool {
        self.tags.is_empty() && self.people.is_empty() && self.words.is_empty()
    }

    /// Whether it names `@me`, so who you are is to be found.
    pub fn asks_for_you(&self) -> bool {
        self.people.contains(&Person::Me)
    }

    /// Whether it lists a task titled `title`, with `id`, `tags` and `assignee`, `me` being you
    /// when known: each lowered once, for all its words.
    pub fn lists(
        &self,
        title: Option<&str>,
        id: &str,
        tags: &[impl AsRef<str>],
        assignee: Option<&str>,
        me: Option<&str>,
    ) -> bool {
        if !has(tags, &self.tags) {
            return false;
        }
        if !self.people.is_empty() && !self.people.iter().any(|person| person.has(assignee, me)) {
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

/// Who a view asks for (`@me`, `@none`, `@marie`): you, whoever looks; no one; a username.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Person {
    Me,
    NoOne,
    Named(String),
}

/// What a view shows (`oyez/saved-board-views`): the tasks with every tag it names and assigned
/// to any person it names, read from `#tags` and `@people` in any order; any other word left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub tags: Vec<String>,
    pub people: Vec<Person>,
}

impl Person {
    /// The person `@word` names, its `@` gone: `me` and `none` in any case are you and no one.
    pub fn read(word: &str) -> Option<Person> {
        let name = word.trim().trim_start_matches('@');
        match name.to_lowercase().as_str() {
            "" => None,
            "me" => Some(Person::Me),
            "none" => Some(Person::NoOne),
            _ => Some(Person::Named(name.to_string())),
        }
    }

    /// As a view writes it: `@me`, `@none`, `@marie`.
    pub fn text(&self) -> String {
        match self {
            Person::Me => "@me".into(),
            Person::NoOne => "@none".into(),
            Person::Named(name) => format!("@{name}"),
        }
    }

    /// Whether a task assigned to `assignee` is this person's, `me` being you when known.
    pub fn has(&self, assignee: Option<&str>, me: Option<&str>) -> bool {
        let assignee = assignee.map(|name| name.trim().trim_start_matches('@')).filter(|name| !name.is_empty());
        match (self, assignee) {
            (Person::NoOne, assigned) => assigned.is_none(),
            (Person::Me, Some(assignee)) => me.is_some_and(|me| same(me.trim_start_matches('@'), assignee)),
            (Person::Named(name), Some(assignee)) => same(name, assignee),
            (_, None) => false,
        }
    }

    fn is(&self, other: &Person) -> bool {
        match (self, other) {
            (Person::Named(a), Person::Named(b)) => same(a, b),
            _ => self == other,
        }
    }
}

impl Filter {
    pub fn read(show: &str) -> Filter {
        let mut filter = Filter::default();
        for word in show.split_whitespace() {
            match word.strip_prefix('#') {
                Some(tag) if !tag.is_empty() && !filter.has_tag(tag) => filter.tags.push(tag.to_string()),
                Some(_) => {}
                None => match word.starts_with('@').then(|| Person::read(word)).flatten() {
                    Some(person) if !filter.has_person(&person) => filter.people.push(person),
                    _ => {}
                },
            }
        }
        filter
    }

    /// Whether it names nothing, so shows every task.
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty() && self.people.is_empty()
    }

    /// As a view writes it, and the title says it: its tags, then its people.
    pub fn text(&self) -> String {
        let tags = self.tags.iter().map(|tag| format!("#{tag}"));
        tags.chain(self.people.iter().map(Person::text)).collect::<Vec<_>>().join(" ")
    }

    /// Whether it shows a task tagged `tags` and assigned to `assignee`, `me` being you when known.
    pub fn shows(&self, tags: &[impl AsRef<str>], assignee: Option<&str>, me: Option<&str>) -> bool {
        let tagged = self.tags.iter().all(|tag| tags.iter().any(|has| same(has.as_ref(), tag)));
        tagged && (self.people.is_empty() || self.people.iter().any(|person| person.has(assignee, me)))
    }

    /// Filter ▸'s tick on a tag: named, or no longer.
    pub fn tick_tag(&mut self, tag: &str) {
        let had = self.tags.len();
        self.tags.retain(|has| !same(has, tag));
        if self.tags.len() == had {
            self.tags.push(tag.trim_start_matches('#').to_string());
        }
    }

    /// Filter ▸'s tick on a person: named, or no longer.
    pub fn tick_person(&mut self, person: Person) {
        let had = self.people.len();
        self.people.retain(|has| !has.is(&person));
        if self.people.len() == had {
            self.people.push(person);
        }
    }

    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|has| same(has, tag))
    }

    pub fn has_person(&self, person: &Person) -> bool {
        self.people.iter().any(|has| has.is(person))
    }

    /// The one person it names, whose avatar every card it shows would have: left unsaid.
    pub fn one_person(&self) -> Option<&Person> {
        match self.people.as_slice() {
            [person] if *person != Person::NoOne => Some(person),
            _ => None,
        }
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
        let lists = |query| Listing::new(query).lists(title, id, &tags, None, None);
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
        assert!(Listing::new("plan").lists(None, "plan-x", &[] as &[&str], None, None), "no title: its id");
        assert!(Listing::new("  ").is_empty() && !Listing::new("#a").is_empty());
    }

    #[test]
    fn a_task_list_reads_people_as_a_view_does_any_of_them() {
        let (title, id, tags) = (Some("Pricing page"), "pricing", ["web"]);
        let lists = |query, assignee| Listing::new(query).lists(title, id, &tags, assignee, Some("xd4v"));
        assert!(lists("@me", Some("xd4v")) && !lists("@me", Some("marie")));
        assert!(lists("#web @marie @me pricing", Some("marie")), "tags, people and words at once");
        assert!(lists("@none", None) && !lists("@none", Some("marie")));
        assert!(!lists("@marie page", None));
        assert!(!Listing::new("@me").is_empty() && Listing::new("@me").asks_for_you());
        assert!(!Listing::new("#web @marie").asks_for_you());
    }

    #[test]
    fn a_filter_reads_its_tags_and_people_once_each_and_leaves_out_the_rest() {
        let filter = Filter::read("#web  @me #App @Marie web @none #WEB @marie @ #");
        assert_eq!(filter.tags, ["web", "App"]);
        assert_eq!(filter.people, [Person::Me, Person::Named("Marie".into()), Person::NoOne]);
        assert_eq!(filter.text(), "#web #App @me @Marie @none", "tags first, as read");
        assert!(Filter::read("anything at all").is_empty());
        assert_eq!(Filter::read("@ME @None").people, [Person::Me, Person::NoOne], "in any case");
    }

    #[test]
    fn a_filter_shows_the_tasks_with_every_tag_it_names_and_any_person_it_names() {
        let shows =
            |show: &str, tags: &[&str], assignee: Option<&str>| Filter::read(show).shows(tags, assignee, Some("xd4v"));
        assert!(shows("", &[], None), "naming nothing: every task");
        assert!(shows("#web #app", &["App", "web", "copy"], None), "every tag, in any case");
        assert!(!shows("#web #app", &["web"], None));
        assert!(!shows("#web", &["webhooks"], None), "a tag whole, never half");
        assert!(shows("@me", &[], Some("XD4V")), "you, in any case");
        assert!(shows("@me @marie", &[], Some("marie")), "any person");
        assert!(!shows("@me @marie", &[], Some("gizem")));
        assert!(!shows("@me", &[], None));
        assert!(shows("@none", &[], None) && shows("@none", &[], Some("  ")), "no one");
        assert!(!shows("@none", &[], Some("marie")));
        assert!(shows("#web @me", &["web"], Some("xd4v")) && !shows("#web @me", &["app"], Some("xd4v")));
        assert!(shows("@marie", &[], Some("@marie")), "an assignee written with its @");
        assert!(!Filter::read("@me").shows(&[] as &[&str], Some("xd4v"), None), "you unknown: you have none");
    }

    #[test]
    fn a_tick_adds_a_tag_or_a_person_and_a_second_takes_it_away() {
        let mut filter = Filter::read("#web");
        filter.tick_tag("app");
        filter.tick_person(Person::Me);
        assert_eq!(filter.text(), "#web #app @me");
        filter.tick_tag("WEB");
        filter.tick_person(Person::Me);
        assert_eq!(filter.text(), "#app");
        assert!(filter.has_tag("APP") && !filter.has_person(&Person::Me));
        assert_eq!(Filter::read("@me").one_person(), Some(&Person::Me));
        assert_eq!(Filter::read("@me @marie").one_person(), None, "several: each card says whose");
        assert_eq!(Filter::read("@none").one_person(), None, "no one has no avatar to leave out");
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
