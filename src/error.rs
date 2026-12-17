//! Errors that always tell the agent what to change.

#[derive(Debug, Clone, PartialEq)]
pub struct CalqError {
    pub message: String,
    pub hint: Option<String>,
    pub suggestions: Vec<String>,
    /// The exact decimal range was exceeded; plain-number arithmetic may go approximate.
    pub out_of_range: bool,
}

pub type Result<T> = std::result::Result<T, CalqError>;

impl CalqError {
    pub fn new(message: impl Into<String>) -> Self {
        CalqError {
            message: message.into(),
            hint: None,
            suggestions: Vec::new(),
            out_of_range: false,
        }
    }

    pub fn range(mut self) -> Self {
        self.out_of_range = true;
        self
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn suggest<I, S>(mut self, suggestions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.suggestions
            .extend(suggestions.into_iter().map(Into::into));
        self
    }
}

impl std::fmt::Display for CalqError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CalqError {}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Up to three candidates close to `input` (case-insensitive edit distance),
/// nearest first.
pub fn did_you_mean(input: &str, candidates: &[&str]) -> Vec<String> {
    let needle = input.to_lowercase();
    let limit = if needle.chars().count() <= 3 { 1 } else { 2 };
    let mut scored: Vec<(usize, &str)> = candidates
        .iter()
        .filter_map(|c| {
            let d = levenshtein(&needle, &c.to_lowercase());
            (d <= limit).then_some((d, *c))
        })
        .collect();
    scored.sort_by_key(|(d, c)| (*d, c.len()));
    let mut out: Vec<String> = Vec::new();
    for (_, c) in scored {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(c)) {
            out.push(c.to_string());
        }
        if out.len() == 3 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_close_names() {
        assert_eq!(did_you_mean("kgg", &["kg", "km", "g"]), vec!["kg"]);
        assert_eq!(
            did_you_mean("workday", &["workdays", "weekday"]),
            vec!["workdays", "weekday"]
        );
        assert!(did_you_mean("zzzz", &["kg"]).is_empty());
    }
}
