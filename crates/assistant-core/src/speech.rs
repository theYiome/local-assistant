//! Text preparation for speech. No platform APIs or speech-engine dependencies.
use regex::Regex;
use std::sync::OnceLock;

pub fn plain_text(text: &str) -> String {
    static PATTERNS: OnceLock<[Regex; 4]> = OnceLock::new();
    let patterns = PATTERNS.get_or_init(|| {
        [
            Regex::new(r"(?s)```.*?(?:```|$)").unwrap(),
            Regex::new(r"\[([^\]]+)\]\([^)]*\)").unwrap(),
            Regex::new(r"https?://\S+").unwrap(),
            Regex::new(r"(?m)^\s*(?:[-*+]|\d+[.)])\s+").unwrap(),
        ]
    });
    let text = patterns[0].replace_all(text, " ");
    let text = patterns[1].replace_all(&text, "$1");
    let text = patterns[2].replace_all(&text, " ");
    let text = patterns[3].replace_all(&text, "");
    text.replace(['`', '*', '_', '#'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speech_uses_link_labels_and_omits_urls_and_code_blocks() {
        assert_eq!(
            plain_text(
                "**Open** [Music](https://example.com/music).\n```sh\nrm -rf example\n```\nReady."
            ),
            "Open Music. Ready."
        );
        assert_eq!(
            plain_text("- Volume: 30%.\n- Brightness: 60%."),
            "Volume: 30%. Brightness: 60%."
        );
        assert_eq!(
            plain_text("See https://example.com/long/path for more."),
            "See for more."
        );
        assert_eq!(plain_text("```unfinished code"), "");
    }
}
