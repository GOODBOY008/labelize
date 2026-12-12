//! Script runs are formed only at grapheme boundaries. Common and inherited
//! characters (for instance punctuation) can stay with their surrounding run.
use std::ops::Range;
use unicode_script::{Script, UnicodeScript};

pub(crate) struct TextRun {
    pub face: usize,
    pub script: Script,
    pub span: Range<usize>,
}

pub(crate) fn append(runs: &mut Vec<TextRun>, face: usize, start: usize, cluster: &str) {
    let script = cluster
        .chars()
        .map(|c| c.script())
        .find(|s| !matches!(s, Script::Common | Script::Inherited))
        .unwrap_or(Script::Common);
    let end = start + cluster.len();
    if let Some(last) = runs.last_mut().filter(|last| {
        last.face == face
            && (script == Script::Common || last.script == Script::Common || last.script == script)
    }) {
        if last.script == Script::Common {
            last.script = script;
        }
        last.span.end = end;
    } else {
        runs.push(TextRun {
            face,
            script,
            span: start..end,
        });
    }
}
