//! Semantic text colorers. Each names *what the text is*, not what
//! color it gets — Display impls say `ident(path)` and the palette
//! stays swappable in one place. All of them no-op under `--plain`
//! and when the stream isn't a color-capable tty.

use owo_colors::{OwoColorize, Stream};

use super::is_plain;

fn styled<S: AsRef<str>>(s: S, f: impl Fn(&str) -> String) -> String {
    if is_plain() {
        s.as_ref().to_string()
    } else {
        f(s.as_ref())
    }
}

/// Cyan — identifiers: paths, applicant and school ids, names.
pub fn ident<S: AsRef<str>>(s: S) -> String {
    styled(s, |x| {
        x.if_supports_color(Stream::Stdout, |x| x.cyan().to_string())
            .to_string()
    })
}

/// Dimmed — secondary info: hashes, hints, parentheticals, labels.
pub fn dim<S: AsRef<str>>(s: S) -> String {
    styled(s, |x| {
        x.if_supports_color(Stream::Stdout, |x| x.dimmed().to_string())
            .to_string()
    })
}

/// Yellow — relation names and attribute keys.
pub fn rel<S: AsRef<str>>(s: S) -> String {
    styled(s, |x| {
        x.if_supports_color(Stream::Stdout, |x| x.yellow().to_string())
            .to_string()
    })
}

/// Green — status verbs for completed mutations.
pub fn ok<S: AsRef<str>>(s: S) -> String {
    styled(s, |x| {
        x.if_supports_color(Stream::Stdout, |x| x.green().to_string())
            .to_string()
    })
}

/// Red — failures worth noticing in normal output (an unstable matching).
pub fn bad<S: AsRef<str>>(s: S) -> String {
    styled(s, |x| {
        x.if_supports_color(Stream::Stdout, |x| x.red().to_string())
            .to_string()
    })
}

/// Yellow — warnings that do not fail the command, such as coverage gaps.
pub fn warn<S: AsRef<str>>(s: S) -> String {
    styled(s, |x| {
        x.if_supports_color(Stream::Stdout, |x| x.yellow().to_string())
            .to_string()
    })
}
