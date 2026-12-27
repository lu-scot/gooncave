use gooncave_core::{db::Database, suggest_tags};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Deserialize)]
pub struct Suggestion {
    pub tag: String,
    pub files: u64,
}

#[derive(Deserialize)]
struct Suggestions {
    suggestions: Vec<Suggestion>,
}

pub async fn suggest(
    db: &Database,
    term: String,
    vocabulary: bool,
) -> Result<Vec<Suggestion>, String> {
    let mut query = HashMap::from([("q".to_owned(), term)]);
    if vocabulary {
        query.insert("scope".into(), "vocabulary".into());
    }
    let value = suggest_tags(db, query).await.map_err(|e| e.to_string())?;
    let result: Suggestions = serde_json::from_value(value).map_err(|e| e.to_string())?;
    Ok(result.suggestions)
}

pub(crate) fn separator(c: char) -> bool {
    c == ',' || c.is_whitespace()
}

pub fn active(text: &str, caret: usize) -> Option<std::ops::Range<usize>> {
    let caret = text.floor_char_boundary(caret.min(text.len()));
    let mut start = text[..caret]
        .rmatch_indices(separator)
        .next()
        .map_or(0, |(i, s)| i + s.len());
    let end = text[caret..]
        .find(separator)
        .map_or(text.len(), |i| caret + i);
    if text[start..end].starts_with(['-', '~']) {
        start += 1;
    }
    let token = &text[start..end];
    if token.is_empty()
        || token
            .get(..6)
            .is_some_and(|p| p.eq_ignore_ascii_case("score:"))
    {
        return None;
    }
    Some(start..end)
}

pub fn replace(text: &str, caret: usize, tag: &str) -> Option<(String, usize)> {
    let range = active(text, caret)?;
    let mut result = text.to_owned();
    let mut next = range.start + tag.len();
    result.replace_range(range, tag);
    if let Some(c) = result[next..].chars().next() {
        next += c.len_utf8();
    } else {
        result.push(' ');
        next += 1;
    }
    Some((result, next))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn vocabulary_completes_aliases_without_library_files() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path(), &dir.path().join("library")).unwrap();
        db.call(|conn|{
            conn.execute("INSERT INTO tag_aliases (antecedent,consequent,source) VALUES ('vulpes','fox','custom')",[])?;
            Ok(())
        }).await.unwrap();
        assert!(suggest(&db, "vulp".into(), false).await.unwrap().is_empty());
        let items = suggest(&db, "vulp".into(), true).await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].tag, "vulpes");
        assert_eq!(items[0].files, 0);
    }

    #[test]
    fn preserves_operators_and_caret_with_unicode_separators() {
        let text = "猫 ~do\u{2003}-red";
        let caret = text.find('o').unwrap();
        assert_eq!(&text[active(text, caret).unwrap()], "do");
        assert_eq!(
            replace(text, caret, "dog"),
            Some(("猫 ~dog\u{2003}-red".into(), "猫 ~dog\u{2003}".len()))
        );
        assert_eq!(replace("a,-ca", 5, "cat"), Some(("a,-cat ".into(), 7)));
    }
    #[test]
    fn skips_empty_and_numeric_score_terms() {
        for value in ["", "-", "~", "cat  ", "-SCORE:5"] {
            assert_eq!(active(value, value.len()), None);
        }
    }
}
