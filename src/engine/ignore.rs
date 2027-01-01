use std::ffi::OsStr;

/// Patterns for the name of each file or folder, not for its full path. `*` matches any text and
/// `?` matches one character.
#[derive(Debug, Default, Clone)]
pub struct IgnorePatterns {
    lowercase_patterns: Vec<Vec<char>>,
}

impl IgnorePatterns {
    pub fn new<S: AsRef<str>>(patterns: &[S]) -> Self {
        let lowercase_patterns = patterns
            .iter()
            .map(|pattern| pattern.as_ref().trim())
            .filter(|pattern| !pattern.is_empty())
            .map(lowercase_chars)
            .collect();
        Self { lowercase_patterns }
    }

    pub fn matches(&self, name: &OsStr) -> bool {
        if self.lowercase_patterns.is_empty() {
            return false;
        }
        let name = lowercase_chars(&name.to_string_lossy());
        self.lowercase_patterns
            .iter()
            .any(|pattern| wildcard_match(pattern, &name))
    }
}

fn lowercase_chars(text: &str) -> Vec<char> {
    text.to_lowercase().chars().collect()
}

/// Each `*` first matches no text. When the rest of the pattern does not match, the last `*`
/// takes one more character and the comparison starts again after it.
fn wildcard_match(pattern: &[char], name: &[char]) -> bool {
    struct Star {
        pattern_index: usize,
        matched_until: usize,
    }

    let mut pattern_index = 0;
    let mut name_index = 0;
    let mut last_star: Option<Star> = None;
    while name_index < name.len() {
        match pattern.get(pattern_index) {
            Some(&c) if c == '?' || c == name[name_index] => {
                pattern_index += 1;
                name_index += 1;
            }
            Some('*') => {
                last_star = Some(Star {
                    pattern_index,
                    matched_until: name_index,
                });
                pattern_index += 1;
            }
            _ => {
                let Some(star) = &mut last_star else {
                    return false;
                };
                star.matched_until += 1;
                pattern_index = star.pattern_index + 1;
                name_index = star.matched_until;
            }
        }
    }
    pattern[pattern_index..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(patterns: &[&str], name: &str) -> bool {
        IgnorePatterns::new(patterns).matches(OsStr::new(name))
    }

    #[test]
    fn exact_names() {
        assert!(matches(&["node_modules", "vendor"], "node_modules"));
        assert!(matches(&["node_modules", " vendor "], "vendor"));
        assert!(matches(&["Vendor"], "VENDOR"));
        assert!(!matches(&["vendor"], "vendors"));
        assert!(!matches(&[], "vendor"));
        assert!(!matches(&["", " "], "vendor"));
    }

    #[test]
    fn wildcards() {
        assert!(matches(&["*.tmp"], "a.tmp"));
        assert!(matches(&["*.tmp"], ".tmp"));
        assert!(!matches(&["*.tmp"], "a.tmp.txt"));
        assert!(matches(&["~$*"], "~$informe.docx"));
        assert!(matches(&["cache?"], "cache1"));
        assert!(!matches(&["cache?"], "cache"));
        assert!(matches(&["*a*b*"], "xxaYYbzz"));
        assert!(matches(&["*"], "lo-que-sea"));
    }
}
