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

/// Whether a task tagged `tags` is one `wanted` asks for: each of them starts one of its tags, in
/// any case, so a tag half typed already finds.
pub fn has(tags: &[impl AsRef<str>], wanted: &[&str]) -> bool {
    let starts = |tag: &str, typed: &str| {
        let mut tag = lower(tag);
        lower(typed).all(|letter| tag.next() == Some(letter))
    };
    wanted.iter().all(|typed| tags.iter().any(|tag| starts(tag.as_ref(), typed)))
}

/// Every tag of `tasks`, the most used first, then by name; each once, as first written.
pub fn by_use<'a>(tasks: impl IntoIterator<Item = &'a [String]>) -> Vec<String> {
    // Keyed in lower case, so `App` and `app` are one; the first spelling kept.
    let mut counted: std::collections::HashMap<String, (usize, &str)> = std::collections::HashMap::new();
    for tag in tasks.into_iter().flatten() {
        counted.entry(tag.to_lowercase()).or_insert((0, tag)).0 += 1;
    }
    let mut tags: Vec<(String, (usize, &str))> = counted.into_iter().collect();
    tags.sort_by(|(a_key, (a, _)), (b_key, (b, _))| b.cmp(a).then_with(|| a_key.cmp(b_key)));
    tags.into_iter().map(|(_, (_, tag))| tag.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vault_s_tags_most_used_first_then_by_name_once_each() {
        let tasks: Vec<Vec<String>> = [&["web", "copy"][..], &["App"], &["app", "auth"], &["web"], &["app"], &[]]
            .iter()
            .map(|tags| tags.iter().map(|tag| tag.to_string()).collect())
            .collect();
        assert_eq!(by_use(tasks.iter().map(Vec::as_slice)), ["App", "web", "auth", "copy"]);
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
    fn a_task_is_one_asked_for_when_each_tag_typed_starts_one_of_its_tags_in_any_case() {
        assert!(has(&["App", "auth"], &["app"]));
        assert!(has(&["app", "auth"], &["AU", "ap"]), "as it is typed");
        assert!(!has(&["app"], &["web"]));
        assert!(!has(&["app"], &["app", "web"]), "every one");
        assert!(has(&["app"], &[]), "none asked");
    }
}
