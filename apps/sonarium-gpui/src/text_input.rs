
use gpui::{ClipboardItem, Context, KeyDownEvent, Modifiers};

#[derive(Clone, Debug, Default)]
pub struct TextState {
    pub value: String,
    // char idx not byte idx!!
    pub cursor: usize,
    pub selected_all: bool,
}

impl TextState {
    #[allow(dead_code)]
    pub fn new(initial: impl Into<String>) -> Self {
        let value = initial.into();
        let cursor = value.chars().count();
        Self {
            value,
            cursor,
            selected_all: false,
        }
    }

    pub fn set(&mut self, value: impl Into<String>) {
        self.value = value.into();
        self.cursor = self.value.chars().count();
        self.selected_all = false;
    }

    pub fn clear(&mut self) {
        self.value.clear();
        self.cursor = 0;
        self.selected_all = false;
    }

    pub fn is_empty(&self) -> bool {
        self.value.is_empty()
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }

    fn byte_index(&self, char_idx: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.value.len())
    }

    fn char_len(&self) -> usize {
        self.value.chars().count()
    }

    pub fn insert_str(&mut self, s: &str) {
        let clean: String = s.chars().filter(|c| !c.is_control()).collect();
        if clean.is_empty() {
            return;
        }
        if self.selected_all {
            self.value.clear();
            self.cursor = 0;
            self.selected_all = false;
        }
        let idx = self.byte_index(self.cursor);
        self.value.insert_str(idx, &clean);
        self.cursor += clean.chars().count();
    }

    pub fn backspace(&mut self) {
        if self.selected_all {
            self.clear();
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let end = self.byte_index(self.cursor);
        let start = self.byte_index(self.cursor - 1);
        self.value.replace_range(start..end, "");
        self.cursor -= 1;
    }

    pub fn backspace_word(&mut self) {
        if self.selected_all {
            self.clear();
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let chars: Vec<char> = self.value.chars().collect();
        let mut target = self.cursor;
        while target > 0 && chars[target - 1].is_whitespace() {
            target -= 1;
        }
        while target > 0 && !chars[target - 1].is_whitespace() {
            target -= 1;
        }
        let start = self.byte_index(target);
        let end = self.byte_index(self.cursor);
        self.value.replace_range(start..end, "");
        self.cursor = target;
    }

    pub fn delete_forward(&mut self) {
        if self.selected_all {
            self.clear();
            return;
        }
        let len = self.char_len();
        if self.cursor >= len {
            return;
        }
        let start = self.byte_index(self.cursor);
        let end = self.byte_index(self.cursor + 1);
        self.value.replace_range(start..end, "");
    }

    pub fn is_consumed_key(key: &str, mods: Modifiers) -> bool {
        if mods.control || mods.platform {
            return matches!(key, "a" | "c" | "v" | "backspace");
        }
        if mods.alt {
            return false;
        }
        matches!(
            key,
            "backspace" | "delete" | "left" | "right" | "home" | "end" | "up" | "down"
        )
    }

    // true on enter
    pub fn handle_key<V: 'static>(&mut self, event: &KeyDownEvent, cx: &mut Context<V>) -> bool {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;

        if mods.control || mods.platform {
            match key {
                "a" => {
                    self.selected_all = !self.value.is_empty();
                    self.cursor = self.char_len();
                    return false;
                }
                "c" => {
                    if !self.value.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(self.value.clone()));
                    }
                    return false;
                }
                "v" => {
                    if let Some(item) = cx.read_from_clipboard() {
                        if let Some(text) = item.text() {
                            self.insert_str(&text);
                        }
                    }
                    return false;
                }
                "backspace" => {
                    self.backspace_word();
                    return false;
                }
                _ => return false,
            }
        }

        match key {
            "enter" => return true,
            "backspace" => self.backspace(),
            "delete" => self.delete_forward(),
            "left" => {
                self.selected_all = false;
                self.cursor = self.cursor.saturating_sub(1);
            }
            "right" => {
                self.selected_all = false;
                self.cursor = (self.cursor + 1).min(self.char_len());
            }
            "home" => {
                self.selected_all = false;
                self.cursor = 0;
            }
            "end" => {
                self.selected_all = false;
                self.cursor = self.char_len();
            }
            "escape" => {
                self.selected_all = false;
            }
            "space" => self.insert_str(" "),
            _ => {
                if mods.alt {
                    return false;
                }
                if let Some(text) = &event.keystroke.key_char {
                    self.insert_str(text);
                }
            }
        }
        false
    }

    pub fn display_text(&self, placeholder: &str, focused: bool, masked: bool) -> String {
        if self.value.is_empty() {
            return if focused {
                "|".to_string()
            } else {
                placeholder.to_string()
            };
        }
        let rendered: String = if masked {
            "•".repeat(self.char_len())
        } else {
            self.value.clone()
        };
        if !focused {
            return rendered;
        }
        let mut chars: Vec<char> = rendered.chars().collect();
        let pos = self.cursor.min(chars.len());
        chars.insert(pos, '|');
        chars.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_insert_and_backspace_work_with_unicode() {
        let mut st = TextState::new("виктор");
        assert_eq!(st.cursor, 6);
        st.cursor = 3;
        st.insert_str("X");
        assert_eq!(st.value, "викXтор");
        assert_eq!(st.cursor, 4);
        st.backspace();
        assert_eq!(st.value, "виктор");
        st.backspace_word();
        assert_eq!(st.value, "тор");
    }

    #[test]
    fn consumed_edit_keys_do_not_leak_to_global_shortcuts() {
        let plain = Modifiers::default();
        for key in [
            "backspace", "delete", "left", "right", "home", "end", "up", "down",
        ] {
            assert!(TextState::is_consumed_key(key, plain), "{key}");
        }
        for key in ["a", "c", "v", "backspace"] {
            assert!(
                TextState::is_consumed_key(
                    key,
                    Modifiers {
                        control: true,
                        ..Default::default()
                    }
                ),
                "ctrl-{key}"
            );
        }
        assert!(!TextState::is_consumed_key(
            "f",
            Modifiers {
                control: true,
                ..Default::default()
            }
        ));
        assert!(!TextState::is_consumed_key(
            "left",
            Modifiers {
                alt: true,
                ..Default::default()
            }
        ));
        assert!(!TextState::is_consumed_key("escape", plain));
    }

    #[test]
    fn display_text_inserts_caret_at_cursor() {
        let mut st = TextState::new("abc");
        st.cursor = 1;
        assert_eq!(st.display_text("ph", true, false), "a|bc");
        assert_eq!(st.display_text("ph", true, true), "•|••");
        assert_eq!(st.display_text("ph", false, false), "abc");
    }
}
