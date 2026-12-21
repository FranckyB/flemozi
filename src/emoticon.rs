pub struct EmoticonEntry {
    pub text: &'static str,
    pub name: &'static str,
    pub tags: &'static [&'static str],
    pub category: &'static str,
}

fn normalize_search(text: &str) -> String {
    text.to_lowercase().replace(['_', '-'], " ")
}

fn emoticon_matches(entry: &EmoticonEntry, query: &str) -> bool {
    if entry.text.contains(query) {
        return true;
    }

    let q = normalize_search(query);
    if q.is_empty() {
        return true;
    }

    let mut haystack = normalize_search(entry.name);
    haystack.push(' ');
    haystack.push_str(&normalize_search(entry.category));
    for tag in entry.tags {
        haystack.push(' ');
        haystack.push_str(&normalize_search(tag));
    }

    if haystack.contains(&q) {
        return true;
    }

    q.split_whitespace().all(|word| haystack.contains(word))
}

pub fn filter_emoticons(entries: &[EmoticonEntry], query: &str) -> Vec<usize> {
    let q = query.trim();

    if q.is_empty() {
        return (0..entries.len()).collect();
    }

    entries
        .iter()
        .enumerate()
        .filter(|(_, e)| emoticon_matches(e, q))
        .map(|(i, _)| i)
        .collect()
}
