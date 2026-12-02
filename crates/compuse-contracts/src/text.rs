pub const CODE_MAX_LENGTH: usize = 64;
pub const MESSAGE_MAX_LENGTH: usize = 1024;
pub const ARTIFACT_REFERENCE_MAX_LENGTH: usize = 2048;

pub fn utf16_len(value: &str) -> usize {
    value.chars().map(char::len_utf16).sum()
}

pub fn is_whitespace_only(value: &str) -> bool {
    value.chars().all(char::is_whitespace)
}

pub fn is_control(character: char) -> bool {
    character < ' ' || character == '\u{7f}'
}

pub fn is_valid_code(code: &str) -> bool {
    let mut characters = code.chars();
    code.len() <= CODE_MAX_LENGTH
        && matches!(characters.next(), Some('a'..='z'))
        && characters.all(|character| matches!(character, 'a'..='z' | '0'..='9' | '_'))
}

pub fn is_valid_text(value: &str, max_length: usize) -> bool {
    let length = utf16_len(value);
    (1..=max_length).contains(&length) && !is_whitespace_only(value)
}

pub fn ordinal_ignore_case_key(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            let mut upper = character.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(single), None) => single,
                _ => character,
            }
        })
        .collect()
}
