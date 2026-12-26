//! Whether a closing message asks the user something. Only this yes or no leaves the module; the
//! text itself is never kept, forwarded or logged.

/// Looks for a question mark at the end of a word in the last paragraph. Options are often listed
/// below the question, so lists at the end are looked through as well.
pub(crate) fn asks(message: &str) -> bool {
    let lines: Vec<&str> = message.lines().map(str::trim).collect();
    for paragraph in lines
        .rsplit(|line| line.is_empty())
        .filter(|lines| !lines.is_empty())
    {
        if paragraph
            .iter()
            .flat_map(|line| line.split_whitespace())
            .any(ends_a_question)
        {
            return true;
        }
        if !is_list_item(paragraph[0]) {
            return false;
        }
    }
    false
}

/// A mark inside a word belongs to an address or to code, and so does one before a backtick.
fn ends_a_question(word: &str) -> bool {
    word.trim_end_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '?' | '？' | '؟' | '`'))
        .ends_with(['?', '？', '؟'])
}

fn is_list_item(line: &str) -> bool {
    let unnumbered = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let marks: &[&str] = if unnumbered.len() < line.len() {
        &[". ", ") "]
    } else {
        &["- ", "* ", "+ ", "• "]
    };
    marks.iter().any(|mark| unnumbered.starts_with(mark))
}

#[cfg(test)]
mod tests {
    use super::asks;

    #[test]
    fn a_question_mark_in_the_last_paragraph_is_a_question() {
        for message in [
            "Devam edeyim mi?",
            "Testler sürüyor.\r\n\r\nŞunu mu istersin, **bunu mu?**\r\n",
            "Bitti mi (yoksa bekleyeyim mi?). Haber ver.",
            "Voulez-vous continuer ?",
            "続けますか？",
            "Which one?\n\n- the first\n- the second",
            "Hangisi?\n1) ilki\n2) ikincisi",
            "Hangisi?\n\n1. ilki\n\n2. ikincisi\n",
        ] {
            assert!(asks(message), "{message:?}");
        }
    }

    #[test]
    fn a_message_without_one_at_its_end_is_not() {
        for message in [
            "",
            "\n \n",
            "Testler sürüyor, bitince haber veririm.",
            "Neden mi bozuldu? Eski ayar yüzünden.\n\nŞimdi testler çalışıyor.",
            "Bkz. https://example.com/?q=1 ve `read()?` ile `a?.b`.",
            "Done.\n\n- one\n- two",
        ] {
            assert!(!asks(message), "{message:?}");
        }
    }
}
