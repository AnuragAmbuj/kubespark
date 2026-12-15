#![allow(dead_code)]

use crate::theme::ThemeColors;
use gpui::prelude::*;
use gpui::{
    div, px, App, FocusHandle, FontWeight, InteractiveElement, KeyDownEvent, ParentElement,
    SharedString, Styled, Window,
};

/// A small, dependency-free text editor state used for manifests and compact inputs.
/// The cursor is a byte offset into `text` and always sits on a character boundary.
#[derive(Clone, Debug, Default)]
pub struct TextEditor {
    pub text: String,
    pub cursor: usize,
    pub single_line: bool,
}

impl TextEditor {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let cursor = text.len();
        Self {
            text,
            cursor,
            single_line: false,
        }
    }

    pub fn single_line(text: impl Into<String>) -> Self {
        let mut editor = Self::new(text);
        editor.single_line = true;
        editor.text.retain(|c| c != '\n' && c != '\r');
        editor.cursor = editor.text.len();
        editor
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        if self.single_line {
            self.text.retain(|c| c != '\n' && c != '\r');
        }
        self.cursor = self.text.len();
    }

    pub fn value(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    pub fn line_col(&self) -> (usize, usize) {
        let before = &self.text[..self.cursor.min(self.text.len())];
        let line = before.matches('\n').count();
        let column = before
            .rsplit('\n')
            .next()
            .map(|s| s.chars().count())
            .unwrap_or(0);
        (line, column)
    }

    fn prev_boundary(&self) -> usize {
        self.text[..self.cursor]
            .char_indices()
            .last()
            .map(|(index, _)| index)
            .unwrap_or(0)
    }

    fn next_boundary(&self) -> usize {
        if self.cursor >= self.text.len() {
            return self.text.len();
        }
        self.text[self.cursor..]
            .char_indices()
            .nth(1)
            .map(|(index, _)| self.cursor + index)
            .unwrap_or(self.text.len())
    }

    fn line_start(&self) -> usize {
        self.text[..self.cursor]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0)
    }

    fn line_end(&self) -> usize {
        self.text[self.cursor..]
            .find('\n')
            .map(|index| self.cursor + index)
            .unwrap_or(self.text.len())
    }

    pub fn insert_str(&mut self, value: &str) {
        self.text.insert_str(self.cursor, value);
        self.cursor += value.len();
    }

    pub fn insert_char(&mut self, value: char) {
        self.text.insert(self.cursor, value);
        self.cursor += value.len_utf8();
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let start = self.prev_boundary();
        self.text.replace_range(start..self.cursor, "");
        self.cursor = start;
    }

    pub fn delete_forward(&mut self) {
        if self.cursor >= self.text.len() {
            return;
        }
        let end = self.next_boundary();
        self.text.replace_range(self.cursor..end, "");
    }

    pub fn move_left(&mut self) {
        self.cursor = self.prev_boundary();
    }

    pub fn move_right(&mut self) {
        self.cursor = self.next_boundary();
    }

    pub fn move_up(&mut self) {
        let line_start = self.line_start();
        if line_start == 0 {
            return;
        }
        let column = self.text[line_start..self.cursor].chars().count();
        let previous_start = self.text[..line_start - 1]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        let previous_end = line_start - 1;
        self.cursor = byte_index_for_column(&self.text[previous_start..previous_end], column)
            + previous_start;
    }

    pub fn move_down(&mut self) {
        let line_end = self.line_end();
        if line_end >= self.text.len() {
            return;
        }
        let line_start = self.line_start();
        let column = self.text[line_start..self.cursor].chars().count();
        let next_start = line_end + 1;
        let next_end = self.text[next_start..]
            .find('\n')
            .map(|index| next_start + index)
            .unwrap_or(self.text.len());
        self.cursor = byte_index_for_column(&self.text[next_start..next_end], column) + next_start;
    }

    pub fn move_home(&mut self) {
        self.cursor = self.line_start();
    }

    pub fn move_end(&mut self) {
        self.cursor = self.line_end();
    }

    /// Apply a key event. Returns true when the editor handled it.
    pub fn handle_key(&mut self, event: &KeyDownEvent) -> bool {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;

        match key {
            "enter" => {
                if self.single_line {
                    return false;
                }
                self.insert_char('\n');
                true
            }
            "backspace" => {
                self.backspace();
                true
            }
            "delete" => {
                self.delete_forward();
                true
            }
            "left" => {
                self.move_left();
                true
            }
            "right" => {
                self.move_right();
                true
            }
            "up" => {
                if !self.single_line {
                    self.move_up();
                }
                true
            }
            "down" => {
                if !self.single_line {
                    self.move_down();
                }
                true
            }
            "home" => {
                self.move_home();
                true
            }
            "end" => {
                self.move_end();
                true
            }
            "tab" => {
                if self.single_line {
                    return false;
                }
                self.insert_str("  ");
                true
            }
            _ => {
                if modifiers.platform || modifiers.control || modifiers.alt {
                    return false;
                }
                let Some(text) = &event.keystroke.key_char else {
                    return false;
                };
                if text.chars().any(|c| c.is_control()) {
                    return false;
                }
                if self.single_line && text.contains('\n') {
                    return false;
                }
                self.insert_str(text);
                true
            }
        }
    }
}

fn byte_index_for_column(line: &str, column: usize) -> usize {
    line.char_indices()
        .nth(column)
        .map(|(index, _)| index)
        .unwrap_or(line.len())
}

const EDITOR_FONT: &str = "'JetBrains Mono', 'Fira Code', 'SF Mono', Menlo, monospace";
const EDITOR_LINE_HEIGHT: f32 = 20.0;
const EDITOR_CHAR_WIDTH: f32 = 7.8;

/// Render a multi-line code editor. The outer element must be given an id and a
/// focus handle so that GPUI routes key presses to the owning entity.
pub fn render_editor(
    id: impl Into<SharedString>,
    editor: &TextEditor,
    focus: &FocusHandle,
    colors: &ThemeColors,
    on_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let id: SharedString = id.into();
    let colors = colors.clone();
    let focus_for_click = focus.clone();
    let (cursor_line, cursor_column) = editor.line_col();
    let lines: Vec<String> = editor
        .text
        .split('\n')
        .map(|line| line.to_string())
        .collect();

    let mut content = div()
        .id(id)
        .track_focus(focus)
        .on_key_down(on_key)
        .on_click(move |_, window, _| window.focus(&focus_for_click))
        .flex()
        .flex_col()
        .w_full()
        .min_h(px(0.0))
        .h_full()
        .overflow_y_scroll()
        .rounded_md()
        .bg(colors.bg_app)
        .border_1()
        .border_color(colors.border)
        .font_family(EDITOR_FONT)
        .text_size(px(13.0))
        .text_color(colors.text_primary);

    for (index, line) in lines.into_iter().enumerate() {
        let is_cursor_line = index == cursor_line;
        let row_bg = if is_cursor_line {
            colors.bg_element
        } else {
            colors.bg_app
        };
        let mut row = div()
            .id(SharedString::from(format!("editor-line-{index}")))
            .flex()
            .items_center()
            .h(px(EDITOR_LINE_HEIGHT))
            .w_full()
            .flex_shrink_0()
            .bg(row_bg)
            .child(
                div()
                    .w(px(48.0))
                    .pr_3()
                    .text_right()
                    .text_color(colors.text_muted)
                    .child(SharedString::from(format!("{}", index + 1))),
            )
            .child(div().relative().flex_1().child(if line.is_empty() {
                SharedString::from(" ")
            } else {
                SharedString::from(line)
            }));

        if is_cursor_line {
            row = row.child(
                div().relative().w(px(0.0)).h_full().child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .left(px(cursor_column as f32 * EDITOR_CHAR_WIDTH))
                        .w(px(2.0))
                        .h(px(EDITOR_LINE_HEIGHT - 4.0))
                        .bg(colors.accent),
                ),
            );
        }

        content = content.child(row);
    }

    content
}

/// A compact single-line input rendered with the same visual language.
pub fn render_input(
    id: impl Into<SharedString>,
    editor: &TextEditor,
    focus: &FocusHandle,
    placeholder: &str,
    colors: &ThemeColors,
    on_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let id: SharedString = id.into();
    let colors = colors.clone();
    let focus_for_click = focus.clone();
    let value = editor.text.clone();
    let empty = value.is_empty();
    let (_, column) = editor.line_col();

    div()
        .id(id)
        .track_focus(focus)
        .on_key_down(on_key)
        .on_click(move |_, window, _| window.focus(&focus_for_click))
        .flex()
        .items_center()
        .h(px(36.0))
        .w_full()
        .px_3()
        .rounded_md()
        .bg(colors.bg_panel)
        .border_1()
        .border_color(colors.border)
        .text_sm()
        .text_color(if empty {
            colors.text_muted
        } else {
            colors.text_primary
        })
        .cursor(gpui::CursorStyle::IBeam)
        .child(
            div()
                .relative()
                .flex_1()
                .child(if empty {
                    SharedString::from(placeholder.to_string())
                } else {
                    SharedString::from(value)
                })
                .when(!empty, |el| {
                    el.child(
                        div()
                            .absolute()
                            .top(px(1.0))
                            .left(px(column as f32 * EDITOR_CHAR_WIDTH))
                            .w(px(1.5))
                            .h(px(16.0))
                            .bg(colors.accent),
                    )
                }),
        )
}

/// Render a keyboard-hint footer for a dialog.
pub fn render_hint(text: &str, colors: &ThemeColors) -> impl IntoElement {
    div()
        .text_xs()
        .font_weight(FontWeight::NORMAL)
        .text_color(colors.text_muted)
        .child(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserts_and_deletes_at_cursor() {
        let mut editor = TextEditor::new("kind: Pod");
        editor.backspace();
        assert_eq!(editor.value(), "kind: Po");
        editor.move_home();
        editor.insert_str("apiVersion: v1\n");
        assert_eq!(editor.value(), "apiVersion: v1\nkind: Po");
    }

    #[test]
    fn navigates_lines_and_columns() {
        let mut editor = TextEditor::new("one\ntwo\nthree");
        assert_eq!(editor.line_col(), (2, 5));
        editor.move_home();
        assert_eq!(editor.line_col(), (2, 0));
        editor.move_up();
        assert_eq!(editor.line_col(), (1, 0));
        editor.move_end();
        assert_eq!(editor.line_col(), (1, 3));
        editor.move_up();
        assert_eq!(editor.line_col(), (0, 3));
        editor.move_down();
        editor.move_down();
        assert_eq!(editor.line_col(), (2, 3));
    }

    #[test]
    fn single_line_rejects_newlines() {
        let mut editor = TextEditor::single_line("default");
        editor.set_text("one\ntwo");
        assert_eq!(editor.value(), "onetwo");
    }

    #[test]
    fn backspace_handles_multibyte_characters() {
        let mut editor = TextEditor::new("héllo");
        editor.backspace();
        assert_eq!(editor.value(), "héll");
        assert_eq!(editor.cursor, "héll".len());
    }
}
