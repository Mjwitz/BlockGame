use std::borrow::Cow;

/// Abstraction over the OS clipboard so text-input editing can be tested
/// deterministically in headless unit tests without touching the system clipboard.
pub trait ClipboardProvider {
    fn get_text(&mut self) -> Option<String>;
    fn set_text(&mut self, text: &str) -> bool;
}

/// Fallback clipboard implementation that performs no operations.
#[derive(Debug, Default)]
pub struct NoopClipboard;

impl ClipboardProvider for NoopClipboard {
    fn get_text(&mut self) -> Option<String> {
        None
    }

    fn set_text(&mut self, _text: &str) -> bool {
        false
    }
}

/// Character-filtering policy applied to typed and pasted text in a [`TextInputState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextInputFilter {
    /// Any non-control character (strips newlines, tabs, and other control chars).
    AnyPrintable,
    /// ASCII alphanumeric characters or underscore (`_`), used for multiplayer usernames.
    Username,
}

impl TextInputFilter {
    pub fn allows(self, ch: char) -> bool {
        match self {
            Self::AnyPrintable => !ch.is_control(),
            Self::Username => !ch.is_control() && (ch.is_ascii_alphanumeric() || ch == '_'),
        }
    }
}

/// Modifier key state passed into [`TextInputState::handle_key`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextInputModifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub super_key: bool,
}

impl TextInputModifiers {
    /// Returns true when the primary shortcut modifier is held (`Ctrl` on all platforms,
    /// plus `Cmd`/`Super` on macOS).
    pub fn primary(&self) -> bool {
        self.primary_with_super(cfg!(target_os = "macos"))
    }

    /// Returns true when `Ctrl` is held, or when `Super`/`Cmd` is held and `allow_super` is true.
    pub fn primary_with_super(&self, allow_super: bool) -> bool {
        self.ctrl || (allow_super && self.super_key)
    }
}

/// Platform-agnostic editing keys recognized by [`TextInputState::handle_key`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextInputKey {
    Left,
    Right,
    Home,
    End,
    Backspace,
    Delete,
    KeyA,
    KeyC,
    KeyX,
    KeyV,
    Other,
}

/// Outcome returned by [`TextInputState::handle_key`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextInputEvent {
    /// True when the key event was handled by the text input.
    pub handled: bool,
    /// True when the text buffer contents changed.
    pub changed: bool,
}

/// Reusable, headless single-line text-box state supporting inline caret navigation,
/// word jumping/deletion, Shift selection, clipboard shortcuts (`Ctrl+A`/`C`/`X`/`V`
/// and macOS `Cmd`), password masking/copy protection, character filtering, and
/// horizontal viewport scrolling.
#[derive(Debug, Clone, PartialEq)]
pub struct TextInputState {
    text: String,
    /// Caret position as a valid UTF-8 byte offset in `text`.
    cursor: usize,
    /// Optional selection anchor as a valid UTF-8 byte offset in `text`.
    selection_anchor: Option<usize>,
    /// Horizontal scroll offset in logical pixels, updated by the renderer.
    pub scroll_x: f32,
    pub max_len: usize,
    pub filter: TextInputFilter,
    pub masked: bool,
    pub allow_copy_cut: bool,
}

impl TextInputState {
    pub fn new(max_len: usize) -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            selection_anchor: None,
            scroll_x: 0.0,
            max_len,
            filter: TextInputFilter::AnyPrintable,
            masked: false,
            allow_copy_cut: true,
        }
    }

    pub fn with_text(mut self, initial: impl Into<String>) -> Self {
        self.set_text(initial);
        self
    }

    pub fn with_filter(mut self, filter: TextInputFilter) -> Self {
        self.filter = filter;
        self
    }

    /// Configures this input as a masked password field (renders `*`, blocks `Ctrl+C`/`Ctrl+X`).
    pub fn password(mut self) -> Self {
        self.masked = true;
        self.allow_copy_cut = false;
        self
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Returns the caret position as a Unicode scalar (character) index.
    pub fn cursor_char_index(&self) -> usize {
        self.text[..self.cursor].chars().count()
    }

    /// Returns the ordered `(start_byte, end_byte)` selection range if a non-empty selection exists.
    pub fn selection_range(&self) -> Option<(usize, usize)> {
        let anchor = self.selection_anchor?;
        if anchor == self.cursor {
            None
        } else if anchor < self.cursor {
            Some((anchor, self.cursor))
        } else {
            Some((self.cursor, anchor))
        }
    }

    /// Returns the ordered `(start_char, end_char)` selection range if a non-empty selection exists.
    pub fn selection_char_range(&self) -> Option<(usize, usize)> {
        let (start, end) = self.selection_range()?;
        let start_ch = self.text[..start].chars().count();
        let end_ch = self.text[..end].chars().count();
        Some((start_ch, end_ch))
    }

    /// Returns the currently selected substring, if any.
    pub fn selected_text(&self) -> Option<&str> {
        let (start, end) = self.selection_range()?;
        Some(&self.text[start..end])
    }

    /// Returns the text to render (masked with `*` if `self.masked` is true).
    pub fn display_text(&self) -> Cow<'_, str> {
        if self.masked {
            Cow::Owned("*".repeat(self.text.chars().count()))
        } else {
            Cow::Borrowed(&self.text)
        }
    }

    /// Replaces the entire buffer, placing the caret at the end and clearing any selection.
    pub fn set_text(&mut self, value: impl Into<String>) {
        let raw = value.into();
        let filtered: String = raw
            .chars()
            .filter(|&ch| self.filter.allows(ch))
            .take(self.max_len)
            .collect();
        self.text = filtered;
        self.cursor = self.text.len();
        self.selection_anchor = None;
        self.scroll_x = 0.0;
    }

    /// Clears the buffer, caret, selection, and horizontal scroll.
    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.selection_anchor = None;
        self.scroll_x = 0.0;
    }

    /// Selects the entire contents of the input.
    pub fn select_all(&mut self) {
        if !self.text.is_empty() {
            self.selection_anchor = Some(0);
            self.cursor = self.text.len();
        }
    }

    /// Clears any active selection without moving the caret.
    pub fn clear_selection(&mut self) {
        self.selection_anchor = None;
    }

    /// Handles a key press and optional committed text using platform-default modifier rules.
    pub fn handle_key(
        &mut self,
        key: TextInputKey,
        text: Option<&str>,
        mods: TextInputModifiers,
        clipboard: &mut dyn ClipboardProvider,
    ) -> TextInputEvent {
        self.handle_key_with_super(key, text, mods, cfg!(target_os = "macos"), clipboard)
    }

    /// Handles a key press with explicit control over whether `Super`/`Cmd` acts as the
    /// primary shortcut modifier (useful for cross-platform unit tests).
    pub fn handle_key_with_super(
        &mut self,
        key: TextInputKey,
        text: Option<&str>,
        mods: TextInputModifiers,
        allow_super: bool,
        clipboard: &mut dyn ClipboardProvider,
    ) -> TextInputEvent {
        let primary = mods.primary_with_super(allow_super);

        if primary {
            match key {
                TextInputKey::KeyA => {
                    self.select_all();
                    return TextInputEvent {
                        handled: true,
                        changed: false,
                    };
                }
                TextInputKey::KeyC => {
                    if self.allow_copy_cut {
                        let to_copy = self
                            .selected_text()
                            .unwrap_or(&self.text);
                        if !to_copy.is_empty() {
                            clipboard.set_text(to_copy);
                        }
                    }
                    return TextInputEvent {
                        handled: true,
                        changed: false,
                    };
                }
                TextInputKey::KeyX => {
                    if !self.allow_copy_cut {
                        return TextInputEvent {
                            handled: true,
                            changed: false,
                        };
                    }
                    if let Some((start, end)) = self.selection_range() {
                        let cut = self.text[start..end].to_string();
                        clipboard.set_text(&cut);
                        self.delete_selection();
                        return TextInputEvent {
                            handled: true,
                            changed: true,
                        };
                    } else if !self.text.is_empty() {
                        clipboard.set_text(&self.text);
                        self.clear();
                        return TextInputEvent {
                            handled: true,
                            changed: true,
                        };
                    }
                    return TextInputEvent {
                        handled: true,
                        changed: false,
                    };
                }
                TextInputKey::KeyV => {
                    if let Some(pasted) = clipboard.get_text() {
                        let changed = self.insert_str(&pasted);
                        return TextInputEvent {
                            handled: true,
                            changed,
                        };
                    }
                    return TextInputEvent {
                        handled: true,
                        changed: false,
                    };
                }
                TextInputKey::Left => {
                    let target = self.prev_word_boundary(self.cursor);
                    self.move_cursor(target, mods.shift);
                    return TextInputEvent {
                        handled: true,
                        changed: false,
                    };
                }
                TextInputKey::Right => {
                    let target = self.next_word_boundary(self.cursor);
                    self.move_cursor(target, mods.shift);
                    return TextInputEvent {
                        handled: true,
                        changed: false,
                    };
                }
                TextInputKey::Backspace => {
                    let changed = if self.selection_range().is_some() {
                        self.delete_selection()
                    } else if self.cursor > 0 {
                        let start = self.prev_word_boundary(self.cursor);
                        self.text.drain(start..self.cursor);
                        self.cursor = start;
                        true
                    } else {
                        false
                    };
                    return TextInputEvent {
                        handled: true,
                        changed,
                    };
                }
                TextInputKey::Home => {
                    self.move_cursor(0, mods.shift);
                    return TextInputEvent {
                        handled: true,
                        changed: false,
                    };
                }
                TextInputKey::End => {
                    let end = self.text.len();
                    self.move_cursor(end, mods.shift);
                    return TextInputEvent {
                        handled: true,
                        changed: false,
                    };
                }
                _ => {
                    // Do not insert control-modified characters as literal text.
                    return TextInputEvent {
                        handled: false,
                        changed: false,
                    };
                }
            }
        }

        match key {
            TextInputKey::Left => {
                if !mods.shift {
                    if let Some((start, _)) = self.selection_range() {
                        self.cursor = start;
                        self.selection_anchor = None;
                        return TextInputEvent {
                            handled: true,
                            changed: false,
                        };
                    }
                }
                let target = self.prev_char_boundary(self.cursor);
                self.move_cursor(target, mods.shift);
                TextInputEvent {
                    handled: true,
                    changed: false,
                }
            }
            TextInputKey::Right => {
                if !mods.shift {
                    if let Some((_, end)) = self.selection_range() {
                        self.cursor = end;
                        self.selection_anchor = None;
                        return TextInputEvent {
                            handled: true,
                            changed: false,
                        };
                    }
                }
                let target = self.next_char_boundary(self.cursor);
                self.move_cursor(target, mods.shift);
                TextInputEvent {
                    handled: true,
                    changed: false,
                }
            }
            TextInputKey::Home => {
                self.move_cursor(0, mods.shift);
                TextInputEvent {
                    handled: true,
                    changed: false,
                }
            }
            TextInputKey::End => {
                let end = self.text.len();
                self.move_cursor(end, mods.shift);
                TextInputEvent {
                    handled: true,
                    changed: false,
                }
            }
            TextInputKey::Backspace => {
                let changed = if self.selection_range().is_some() {
                    self.delete_selection()
                } else if self.cursor > 0 {
                    let prev = self.prev_char_boundary(self.cursor);
                    self.text.drain(prev..self.cursor);
                    self.cursor = prev;
                    true
                } else {
                    false
                };
                TextInputEvent {
                    handled: true,
                    changed,
                }
            }
            TextInputKey::Delete => {
                let changed = if self.selection_range().is_some() {
                    self.delete_selection()
                } else if self.cursor < self.text.len() {
                    let next = self.next_char_boundary(self.cursor);
                    self.text.drain(self.cursor..next);
                    true
                } else {
                    false
                };
                TextInputEvent {
                    handled: true,
                    changed,
                }
            }
            _ => {
                if let Some(t) = text {
                    let changed = self.insert_str(t);
                    return TextInputEvent {
                        handled: changed,
                        changed,
                    };
                }
                TextInputEvent {
                    handled: false,
                    changed: false,
                }
            }
        }
    }

    /// Inserts filtered text at the caret, replacing any active selection and clamping to `max_len`.
    pub fn insert_str(&mut self, raw: &str) -> bool {
        let filtered: Vec<char> = raw
            .chars()
            .filter(|&ch| self.filter.allows(ch))
            .collect();
        if filtered.is_empty() {
            return false;
        }

        let mut changed = self.delete_selection();
        let current_chars = self.text.chars().count();
        let remaining = self.max_len.saturating_sub(current_chars);
        if remaining == 0 {
            return changed;
        }

        let to_insert: String = filtered.into_iter().take(remaining).collect();
        if !to_insert.is_empty() {
            self.text.insert_str(self.cursor, &to_insert);
            self.cursor += to_insert.len();
            changed = true;
        }
        changed
    }

    fn delete_selection(&mut self) -> bool {
        if let Some((start, end)) = self.selection_range() {
            self.text.drain(start..end);
            self.cursor = start;
            self.selection_anchor = None;
            true
        } else {
            self.selection_anchor = None;
            false
        }
    }

    fn move_cursor(&mut self, target: usize, extend_selection: bool) {
        if extend_selection {
            if self.selection_anchor.is_none() {
                self.selection_anchor = Some(self.cursor);
            }
            self.cursor = target;
            if self.selection_anchor == Some(self.cursor) {
                self.selection_anchor = None;
            }
        } else {
            self.cursor = target;
            self.selection_anchor = None;
        }
    }

    fn prev_char_boundary(&self, idx: usize) -> usize {
        if idx == 0 {
            return 0;
        }
        self.text[..idx]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn next_char_boundary(&self, idx: usize) -> usize {
        if idx >= self.text.len() {
            return self.text.len();
        }
        let mut iter = self.text[idx..].char_indices();
        let _ = iter.next();
        iter.next()
            .map(|(offset, _)| idx + offset)
            .unwrap_or(self.text.len())
    }

    fn prev_word_boundary(&self, idx: usize) -> usize {
        let mut pos = idx;
        // Skip whitespace immediately to the left of the caret
        while pos > 0 {
            let prev = self.prev_char_boundary(pos);
            let ch = self.text[prev..pos].chars().next().unwrap_or(' ');
            if !ch.is_whitespace() {
                break;
            }
            pos = prev;
        }
        // Skip non-whitespace word characters
        while pos > 0 {
            let prev = self.prev_char_boundary(pos);
            let ch = self.text[prev..pos].chars().next().unwrap_or(' ');
            if ch.is_whitespace() {
                break;
            }
            pos = prev;
        }
        pos
    }

    fn next_word_boundary(&self, idx: usize) -> usize {
        let len = self.text.len();
        let mut pos = idx;
        // Skip whitespace at or immediately after the caret
        while pos < len {
            let next = self.next_char_boundary(pos);
            let ch = self.text[pos..next].chars().next().unwrap_or(' ');
            if !ch.is_whitespace() {
                break;
            }
            pos = next;
        }
        // Skip non-whitespace word characters
        while pos < len {
            let next = self.next_char_boundary(pos);
            let ch = self.text[pos..next].chars().next().unwrap_or(' ');
            if ch.is_whitespace() {
                break;
            }
            pos = next;
        }
        pos
    }
}

/// Per-world/server in-memory sent chat message history with Up/Down navigation,
/// consecutive-duplicate skipping, draft preservation, and detach-on-edit semantics.
#[derive(Debug, Clone)]
pub struct ChatHistory {
    entries: Vec<String>,
    max_entries: usize,
    cursor: Option<usize>,
    saved_draft: String,
}

impl Default for ChatHistory {
    fn default() -> Self {
        Self::new(100)
    }
}

impl ChatHistory {
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_entries: max_entries.max(1),
            cursor: None,
            saved_draft: String::new(),
        }
    }

    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Records a sent chat message or command, skipping empty strings and consecutive duplicates.
    pub fn record(&mut self, message: &str) {
        let trimmed = message.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.entries.last().map(|s| s.as_str()) != Some(trimmed) {
            self.entries.push(trimmed.to_string());
            if self.entries.len() > self.max_entries {
                let overflow = self.entries.len() - self.max_entries;
                self.entries.drain(0..overflow);
            }
        }
        self.cursor = None;
        self.saved_draft.clear();
    }

    /// Navigates backward (older) in sent history. Saves `current_input` as the active draft
    /// the first time Up is pressed from live editing.
    pub fn navigate_up(&mut self, current_input: &str) -> Option<String> {
        if self.entries.is_empty() {
            return None;
        }
        match self.cursor {
            None => {
                self.saved_draft = current_input.to_string();
                let idx = self.entries.len() - 1;
                self.cursor = Some(idx);
                Some(self.entries[idx].clone())
            }
            Some(0) => None,
            Some(idx) => {
                let next = idx - 1;
                self.cursor = Some(next);
                Some(self.entries[next].clone())
            }
        }
    }

    /// Navigates forward (newer) in sent history, restoring the saved draft at the bottom.
    pub fn navigate_down(&mut self) -> Option<String> {
        let idx = self.cursor?;
        if idx + 1 < self.entries.len() {
            let next = idx + 1;
            self.cursor = Some(next);
            Some(self.entries[next].clone())
        } else {
            self.cursor = None;
            Some(std::mem::take(&mut self.saved_draft))
        }
    }

    /// Detaches from the current history slot when the user edits a recalled entry,
    /// leaving all saved history entries intact.
    pub fn on_input_edited(&mut self) {
        self.cursor = None;
        self.saved_draft.clear();
    }

    /// Resets active Up/Down browsing state when chat closes or reopens without clearing history.
    pub fn reset_navigation(&mut self) {
        self.cursor = None;
        self.saved_draft.clear();
    }

    /// Clears all stored history and navigation state (called when leaving a world or server).
    pub fn clear_all(&mut self) {
        self.entries.clear();
        self.cursor = None;
        self.saved_draft.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct MockClipboard {
        text: Option<String>,
    }

    impl ClipboardProvider for MockClipboard {
        fn get_text(&mut self) -> Option<String> {
            self.text.clone()
        }

        fn set_text(&mut self, text: &str) -> bool {
            self.text = Some(text.to_string());
            true
        }
    }

    fn no_mods() -> TextInputModifiers {
        TextInputModifiers::default()
    }

    fn ctrl() -> TextInputModifiers {
        TextInputModifiers {
            ctrl: true,
            shift: false,
            super_key: false,
        }
    }

    fn shift() -> TextInputModifiers {
        TextInputModifiers {
            ctrl: false,
            shift: true,
            super_key: false,
        }
    }

    fn ctrl_shift() -> TextInputModifiers {
        TextInputModifiers {
            ctrl: true,
            shift: true,
            super_key: false,
        }
    }

    #[test]
    fn caret_movement_insert_backspace_and_delete() {
        let mut input = TextInputState::new(32);
        let mut cb = MockClipboard::default();

        input.handle_key(TextInputKey::Other, Some("hello world"), no_mods(), &mut cb);
        assert_eq!(input.text(), "hello world");
        assert_eq!(input.cursor(), 11);

        // Move left 6 chars to sit right after "hello"
        for _ in 0..6 {
            input.handle_key(TextInputKey::Left, None, no_mods(), &mut cb);
        }
        assert_eq!(input.cursor(), 5);

        // Insert ", " in the middle
        input.handle_key(TextInputKey::Other, Some(","), no_mods(), &mut cb);
        assert_eq!(input.text(), "hello, world");

        // Home + Delete removes 'h'
        input.handle_key(TextInputKey::Home, None, no_mods(), &mut cb);
        input.handle_key(TextInputKey::Delete, None, no_mods(), &mut cb);
        assert_eq!(input.text(), "ello, world");

        // End + Backspace removes 'd'
        input.handle_key(TextInputKey::End, None, no_mods(), &mut cb);
        input.handle_key(TextInputKey::Backspace, None, no_mods(), &mut cb);
        assert_eq!(input.text(), "ello, worl");
    }

    #[test]
    fn word_navigation_and_ctrl_backspace() {
        let mut input = TextInputState::new(64).with_text("/log rollback r:10 t:1h");
        let mut cb = MockClipboard::default();

        // Ctrl+Left jumps over "t:1h"
        input.handle_key(TextInputKey::Left, None, ctrl(), &mut cb);
        assert_eq!(&input.text()[input.cursor()..], "t:1h");

        // Ctrl+Backspace deletes "r:10 "
        input.handle_key(TextInputKey::Backspace, None, ctrl(), &mut cb);
        assert_eq!(input.text(), "/log rollback t:1h");

        // Home then Ctrl+Right jumps past "/log"
        input.handle_key(TextInputKey::Home, None, no_mods(), &mut cb);
        input.handle_key(TextInputKey::Right, None, ctrl(), &mut cb);
        assert_eq!(&input.text()[..input.cursor()], "/log");
    }

    #[test]
    fn shift_selection_and_ctrl_a_c_x_v() {
        let mut input = TextInputState::new(64).with_text("alpha beta gamma");
        let mut cb = MockClipboard::default();

        // Ctrl+Shift+Left selects "gamma"
        input.handle_key(TextInputKey::Left, None, ctrl_shift(), &mut cb);
        assert_eq!(input.selected_text(), Some("gamma"));

        // Ctrl+C copies selection
        input.handle_key(TextInputKey::KeyC, None, ctrl(), &mut cb);
        assert_eq!(cb.text.as_deref(), Some("gamma"));

        // Ctrl+X cuts selection
        let ev = input.handle_key(TextInputKey::KeyX, None, ctrl(), &mut cb);
        assert!(ev.changed);
        assert_eq!(input.text(), "alpha beta ");
        assert_eq!(cb.text.as_deref(), Some("gamma"));

        // Ctrl+A selects all, then Ctrl+V replaces entire text
        input.handle_key(TextInputKey::KeyA, None, ctrl(), &mut cb);
        assert_eq!(input.selected_text(), Some("alpha beta "));
        cb.text = Some("pasted\nline\t2".to_string());
        let ev = input.handle_key(TextInputKey::KeyV, None, ctrl(), &mut cb);
        assert!(ev.changed);
        assert_eq!(input.text(), "pastedline2");
    }

    #[test]
    fn copy_and_cut_without_selection_operate_on_full_input() {
        let mut input = TextInputState::new(64).with_text("127.0.0.1:25565");
        let mut cb = MockClipboard::default();

        input.handle_key(TextInputKey::KeyC, None, ctrl(), &mut cb);
        assert_eq!(cb.text.as_deref(), Some("127.0.0.1:25565"));

        let ev = input.handle_key(TextInputKey::KeyX, None, ctrl(), &mut cb);
        assert!(ev.changed);
        assert_eq!(input.text(), "");
        assert_eq!(cb.text.as_deref(), Some("127.0.0.1:25565"));
    }

    #[test]
    fn macos_super_cmd_shortcuts_work_when_enabled() {
        let mut input = TextInputState::new(32).with_text("hello");
        let mut cb = MockClipboard::default();
        let cmd = TextInputModifiers {
            ctrl: false,
            shift: false,
            super_key: true,
        };

        input.handle_key_with_super(TextInputKey::KeyA, None, cmd, true, &mut cb);
        assert_eq!(input.selected_text(), Some("hello"));
        input.handle_key_with_super(TextInputKey::KeyC, None, cmd, true, &mut cb);
        assert_eq!(cb.text.as_deref(), Some("hello"));
        input.handle_key_with_super(TextInputKey::KeyV, None, cmd, true, &mut cb);
        assert_eq!(input.text(), "hello");
    }

    #[test]
    fn password_field_blocks_copy_and_cut_but_allows_paste_and_select_all() {
        let mut input = TextInputState::new(32).password().with_text("secret123");
        let mut cb = MockClipboard {
            text: Some("initial".to_string()),
        };

        assert_eq!(input.display_text(), "*********");

        // Ctrl+C and Ctrl+X are blocked
        input.handle_key(TextInputKey::KeyA, None, ctrl(), &mut cb);
        assert_eq!(input.selected_text(), Some("secret123"));
        input.handle_key(TextInputKey::KeyC, None, ctrl(), &mut cb);
        assert_eq!(cb.text.as_deref(), Some("initial"));
        let ev = input.handle_key(TextInputKey::KeyX, None, ctrl(), &mut cb);
        assert!(!ev.changed);
        assert_eq!(input.text(), "secret123");
        assert_eq!(cb.text.as_deref(), Some("initial"));

        // Ctrl+V still replaces selection
        cb.text = Some("newpass\n".to_string());
        let ev = input.handle_key(TextInputKey::KeyV, None, ctrl(), &mut cb);
        assert!(ev.changed);
        assert_eq!(input.text(), "newpass");
    }

    #[test]
    fn username_filter_and_max_length_apply_on_paste() {
        let mut input = TextInputState::new(16).with_filter(TextInputFilter::Username);
        let mut cb = MockClipboard {
            text: Some("Player!@#_1234567890_extra".to_string()),
        };

        input.handle_key(TextInputKey::KeyV, None, ctrl(), &mut cb);
        assert_eq!(input.text(), "Player_123456789");
        assert_eq!(input.text().len(), 16);
    }

    #[test]
    fn shift_left_right_home_end_and_collapse_without_shift() {
        let mut input = TextInputState::new(32).with_text("abcdef");
        let mut cb = MockClipboard::default();

        input.handle_key(TextInputKey::Left, None, shift(), &mut cb);
        input.handle_key(TextInputKey::Left, None, shift(), &mut cb);
        assert_eq!(input.selected_text(), Some("ef"));

        // Plain Left collapses to start of selection ("e")
        input.handle_key(TextInputKey::Left, None, no_mods(), &mut cb);
        assert_eq!(input.selection_range(), None);
        assert_eq!(input.cursor(), 4);

        // Shift+Home selects "abcd"
        input.handle_key(TextInputKey::Home, None, shift(), &mut cb);
        assert_eq!(input.selected_text(), Some("abcd"));

        // Plain Right collapses to end of selection
        input.handle_key(TextInputKey::Right, None, no_mods(), &mut cb);
        assert_eq!(input.selection_range(), None);
        assert_eq!(input.cursor(), 4);
    }

    #[test]
    fn chat_history_navigation_dedup_cap_draft_and_detach() {
        let mut hist = ChatHistory::new(3);
        hist.record("/help");
        hist.record("/help"); // consecutive duplicate skipped
        hist.record("hello");
        hist.record("/tp Alex");
        hist.record("/skills"); // pushes out "/help" (cap = 3)
        assert_eq!(hist.entries(), &["hello", "/tp Alex", "/skills"]);

        // Start typing a draft, press Up twice, then Down back to draft
        assert_eq!(hist.navigate_up("/"), Some("/skills".to_string()));
        assert_eq!(hist.navigate_up("/skills"), Some("/tp Alex".to_string()));
        assert_eq!(hist.navigate_up("/tp Alex"), Some("hello".to_string()));
        assert_eq!(hist.navigate_up("hello"), None); // already at oldest

        assert_eq!(hist.navigate_down(), Some("/tp Alex".to_string()));
        assert_eq!(hist.navigate_down(), Some("/skills".to_string()));
        assert_eq!(hist.navigate_down(), Some("/".to_string())); // draft restored
        assert_eq!(hist.navigate_down(), None);

        // Recall and edit -> detaches without mutating stored entry
        assert_eq!(hist.navigate_up(""), Some("/skills".to_string()));
        hist.on_input_edited();
        assert_eq!(hist.navigate_down(), None);
        assert_eq!(hist.entries(), &["hello", "/tp Alex", "/skills"]);

        // Leaving world clears history completely
        hist.clear_all();
        assert!(hist.entries().is_empty());
        assert_eq!(hist.navigate_up("draft"), None);
    }
}
