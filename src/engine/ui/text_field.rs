//! A line of text while it is typed: what it says, where the caret stands in it, and
//! whether all of it is selected (as it is when it opens: typing then writes it anew).
//!
//! Only the text's own state: who owns the field draws it, sends it what is typed and
//! decides when it is done.

/// A key that changes the line without typing anything into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKey {
    /// Takes away the character before the caret.
    Erase,
    /// ... and the one after it.
    Delete,
    Left,
    Right,
    Home,
    End,
    SelectAll,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextField {
    text: String,
    /// Where the caret stands: bytes into `text`, between two characters.
    caret: usize,
    all: bool,
    /// The most characters it takes.
    most: usize,
}

impl TextField {
    /// The line opened with `text` (cut to `most` characters), all of it selected.
    pub fn new(text: &str, most: usize) -> Self {
        let text: String = text.chars().take(most).collect();
        Self {
            caret: text.len(),
            all: !text.is_empty(),
            text,
            most,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// What stands before the caret.
    pub fn before_caret(&self) -> &str {
        &self.text[..self.caret]
    }

    /// Whether all of it is selected.
    pub fn is_selected(&self) -> bool {
        self.all
    }

    /// Puts what was `typed` before the caret, or in place of what is selected, as far as
    /// there is room; control characters are left out.
    pub fn type_in(&mut self, typed: &str) {
        for character in typed.chars().filter(|character| !character.is_control()) {
            if std::mem::take(&mut self.all) {
                self.clear();
            }
            if self.text.chars().count() >= self.most {
                return;
            }
            self.text.insert(self.caret, character);
            self.caret += character.len_utf8();
        }
    }

    pub fn press(&mut self, key: TextKey) {
        let selected = std::mem::take(&mut self.all);
        match key {
            TextKey::Erase | TextKey::Delete if selected => self.clear(),
            TextKey::Erase => {
                if let Some(before) = self.before() {
                    self.text.remove(before);
                    self.caret = before;
                }
            }
            TextKey::Delete => {
                if self.caret < self.text.len() {
                    self.text.remove(self.caret);
                }
            }
            TextKey::Left if !selected => self.caret = self.before().unwrap_or(0),
            TextKey::Right if !selected => {
                let next = self.text[self.caret..].chars().next();
                self.caret += next.map_or(0, char::len_utf8);
            }
            TextKey::Left | TextKey::Home => self.caret = 0,
            TextKey::Right | TextKey::End => self.caret = self.text.len(),
            TextKey::SelectAll => {
                self.caret = self.text.len();
                self.all = !self.text.is_empty();
            }
        }
    }

    /// Where the character before the caret begins.
    fn before(&self) -> Option<usize> {
        (self.before_caret().char_indices().next_back()).map(|(at, _)| at)
    }

    fn clear(&mut self) {
        self.text.clear();
        self.caret = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line with the caret shown in it.
    fn shown(field: &TextField) -> String {
        let before = field.before_caret();
        format!("{before}|{}", &field.text()[before.len()..])
    }

    #[test]
    fn typing_over_a_selected_line_writes_it_anew() {
        let mut field = TextField::new("Архіліч", 20);
        assert!(field.is_selected());
        field.type_in("Мор");
        field.type_in("ґул");
        assert_eq!(shown(&field), "Морґул|");
        assert!(!field.is_selected());
    }

    #[test]
    fn keys_move_by_whole_characters() {
        let mut field = TextField::new("Їжак", 20);
        // Off the selection: to its end; then back over a letter of two bytes.
        field.press(TextKey::Right);
        field.press(TextKey::Left);
        assert_eq!(shown(&field), "Їжа|к");
        field.press(TextKey::Erase);
        assert_eq!(shown(&field), "Їж|к");
        field.press(TextKey::Delete);
        field.press(TextKey::Delete);
        assert_eq!(shown(&field), "Їж|");
        field.press(TextKey::Home);
        field.press(TextKey::Erase);
        field.press(TextKey::Left);
        field.type_in("Е");
        field.press(TextKey::Right);
        assert_eq!(shown(&field), "ЕЇ|ж");
        field.press(TextKey::End);
        field.press(TextKey::Right);
        assert_eq!(shown(&field), "ЕЇж|");
    }

    #[test]
    fn a_selected_line_is_erased_whole() {
        for key in [TextKey::Erase, TextKey::Delete] {
            let mut field = TextField::new("Lich", 20);
            field.press(TextKey::End);
            field.press(TextKey::SelectAll);
            field.press(key);
            assert_eq!(shown(&field), "|");
            // Nothing is left to select or to take away.
            field.press(TextKey::SelectAll);
            field.press(key);
            assert!(!field.is_selected());
        }
        let mut field = TextField::new("Lich", 20);
        field.press(TextKey::Left);
        assert_eq!(shown(&field), "|Lich");
    }

    #[test]
    fn it_takes_no_more_than_it_has_room_for() {
        let mut field = TextField::new("abcdef", 4);
        assert_eq!(field.text(), "abcd");
        field.press(TextKey::End);
        field.type_in("e");
        assert_eq!(field.text(), "abcd");
        field.press(TextKey::Erase);
        field.type_in("\u{8}\r\nxyz");
        assert_eq!(field.text(), "abcx");
    }
}
