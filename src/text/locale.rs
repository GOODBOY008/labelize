use crate::LabelizeError;
use oxilangtag::LanguageTag;

pub(super) fn normalize(tag: &str) -> Result<String, LabelizeError> {
    LanguageTag::parse_and_normalize(tag)
        .map(|tag| tag.into_inner().to_ascii_lowercase())
        .map_err(|_| {
            LabelizeError::Parse("locale must be a well-formed BCP 47 language tag".into())
        })
}

// RFC 4647 lookup. When truncating extensions, remove a trailing singleton
// together with its closest subtag. Registration order breaks ties.
pub(super) fn rank(requested: Option<&str>, tags: &[String]) -> Option<usize> {
    let Some(mut range) = requested else {
        return Some(0);
    };
    if tags.is_empty() {
        return Some(usize::MAX);
    }
    let mut depth = 0;
    loop {
        if tags.iter().any(|tag| tag == range) {
            return Some(depth);
        }
        range = range.rsplit_once('-')?.0;
        if range.rsplit('-').next()?.len() == 1 {
            range = range.rsplit_once('-')?.0;
        }
        depth += 1;
    }
}
