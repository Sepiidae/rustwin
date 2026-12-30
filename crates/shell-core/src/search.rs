//! Fast fuzzy matching tuned for app names: typing "vsc" should find
//! "Visual Studio Code", "term" should rank "Terminal" above "Determinate".

use crate::App;

/// Score `query` against `name`. `None` means no match; higher is better.
pub fn score(query: &str, name: &str) -> Option<u32> {
    let q: Vec<char> = query
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if q.is_empty() {
        return Some(0);
    }
    let n: Vec<char> = name.to_lowercase().chars().collect();
    let orig: Vec<char> = name.chars().collect();

    let lname = name.to_lowercase();
    let lquery = query.trim().to_lowercase();
    if lname == lquery {
        return Some(10_000);
    }
    if lname.starts_with(&lquery) {
        return Some(5_000 - n.len().min(1000) as u32);
    }
    // A word in the name starts with the query ("code" in "Visual Studio Code").
    if lname
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.starts_with(&lquery))
    {
        return Some(3_000 - n.len().min(1000) as u32);
    }

    // Subsequence match, rewarding hits at word starts and consecutive runs.
    let mut score: u32 = 1_000;
    let mut qi = 0;
    let mut prev_hit: Option<usize> = None;
    for (i, &c) in n.iter().enumerate() {
        if qi < q.len() && c == q[qi] {
            let word_start = i == 0
                || !n[i - 1].is_alphanumeric()
                || (orig[i].is_uppercase() && orig[i - 1].is_lowercase());
            if word_start {
                score += 40;
            }
            if prev_hit == Some(i.wrapping_sub(1)) {
                score += 20;
            }
            prev_hit = Some(i);
            qi += 1;
        } else if qi > 0 && qi < q.len() {
            score = score.saturating_sub(1); // gap penalty
        }
    }
    (qi == q.len()).then(|| score.saturating_sub(n.len().min(500) as u32))
}

/// Return apps matching `query`, best first. Empty query returns nothing.
pub fn search<'a>(apps: &'a [App], query: &str) -> Vec<&'a App> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(u32, &App)> = apps
        .iter()
        .filter_map(|a| score(query, &a.name).map(|s| (s, a)))
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    hits.into_iter().map(|(_, a)| a).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps(names: &[&str]) -> Vec<App> {
        names
            .iter()
            .map(|n| App {
                name: n.to_string(),
                path: n.into(),
                folder: Vec::new(),
            })
            .collect()
    }

    fn names<'a>(v: &[&'a App]) -> Vec<&'a str> {
        v.iter().map(|a| a.name.as_str()).collect()
    }

    #[test]
    fn prefix_beats_substring() {
        let a = apps(&["Determinate", "Terminal"]);
        assert_eq!(names(&search(&a, "term")), ["Terminal", "Determinate"]);
    }

    #[test]
    fn initials_match() {
        let a = apps(&["Visual Studio Code", "Voice Memos", "Safari"]);
        assert_eq!(search(&a, "vsc")[0].name, "Visual Studio Code");
    }

    #[test]
    fn word_start_match() {
        let a = apps(&["Visual Studio Code", "Xcode"]);
        assert_eq!(search(&a, "code")[0].name, "Visual Studio Code");
    }

    #[test]
    fn no_match_and_empty() {
        let a = apps(&["Safari"]);
        assert!(search(&a, "zzz").is_empty());
        assert!(search(&a, "  ").is_empty());
    }

    #[test]
    fn case_insensitive_exact_is_top() {
        let a = apps(&["Notes", "Notepad"]);
        assert_eq!(search(&a, "NOTES")[0].name, "Notes");
    }
}
