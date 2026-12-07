//! Renders an issue description's markdown as styled terminal lines.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};

const CODE: Style = Style::new().fg(Color::Cyan);
const DIM: Style = Style::new().fg(Color::DarkGray);

/// Styled lines for `markdown`. Lines are not wrapped; the caller's widget wraps them.
pub fn render(markdown: &str) -> Vec<Line<'static>> {
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES;
    let mut out = Renderer::default();
    for event in Parser::new_ext(markdown, options) {
        out.event(event);
    }
    out.end_line();
    while out.lines.last().is_some_and(|l| l.spans.is_empty()) {
        out.lines.pop();
    }
    out.lines
}

#[derive(Default)]
struct Renderer {
    lines: Vec<Line<'static>>,
    /// The line being built; empty until its first span, which the prefix precedes.
    current: Vec<Span<'static>>,
    /// Inline styles in effect, innermost last.
    styles: Vec<Style>,
    /// Open lists, innermost last: the next number of an ordered list, `None` for bullets.
    lists: Vec<Option<u64>>,
    /// Width of each open list item's marker, which its later lines are indented by.
    indents: Vec<usize>,
    /// The marker of a list item whose first line has not started yet.
    marker: Option<String>,
    quotes: usize,
    in_code_block: bool,
    /// The target of the open link, shown after its text when the two differ.
    link: Option<(String, String)>,
}

impl Renderer {
    fn style(&self) -> Style {
        self.styles.last().copied().unwrap_or_default()
    }

    fn push_style(&mut self, change: impl FnOnce(Style) -> Style) {
        self.styles.push(change(self.style()));
    }

    /// Starts the current line with its blockquote bars and list marker or indent.
    fn start_line(&mut self) {
        if !self.current.is_empty() {
            return;
        }
        if self.quotes > 0 {
            self.current.push(Span::styled("│ ".repeat(self.quotes), DIM));
        }
        let marker = self.marker.take();
        let outer = self.indents.len() - usize::from(marker.is_some() && !self.indents.is_empty());
        let mut prefix = " ".repeat(self.indents[..outer].iter().sum());
        prefix.push_str(marker.as_deref().unwrap_or(""));
        // An empty span still marks the line as started, so a blank code line is kept.
        self.current.push(Span::raw(prefix));
    }

    fn text(&mut self, text: &str, style: Style) {
        self.start_line();
        let text = crate::display::safe(text).replace('\t', "    ");
        if let Some((_, shown)) = &mut self.link {
            shown.push_str(&text);
        }
        self.current.push(Span::styled(text, style));
    }

    /// Ends the line being built. A line that never started adds nothing, unless a list
    /// marker is still waiting to be shown.
    fn end_line(&mut self) {
        if self.marker.is_some() {
            self.start_line();
        }
        if !self.current.is_empty() {
            self.lines.push(Line::from(std::mem::take(&mut self.current)));
        }
    }

    /// Ends the current block with one blank line after it.
    fn end_block(&mut self) {
        self.end_line();
        if self.lines.last().is_some_and(|l| !l.spans.is_empty()) {
            self.lines.push(Line::default());
        }
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) if self.in_code_block => {
                for line in text.lines() {
                    self.start_line();
                    self.text(&format!("  {line}"), CODE);
                    self.end_line();
                }
            }
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                let style = self.style();
                self.text(&text, style);
            }
            Event::Code(code) => self.text(&code, CODE),
            Event::TaskListMarker(done) => {
                let style = self.style();
                self.text(if done { "[x] " } else { "[ ] " }, style);
            }
            // Keep the author's line breaks: a narrow pane reads better than one long run.
            Event::SoftBreak | Event::HardBreak => self.end_line(),
            Event::Rule => {
                self.text("────────", DIM);
                self.end_block();
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Heading { level, .. } => {
                self.push_style(|s| match level {
                    HeadingLevel::H1 | HeadingLevel::H2 => {
                        s.add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
                    }
                    _ => s.add_modifier(Modifier::BOLD),
                });
            }
            Tag::BlockQuote(_) => {
                self.end_line();
                self.quotes += 1;
            }
            Tag::CodeBlock(kind) => {
                self.end_line();
                self.in_code_block = true;
                if let CodeBlockKind::Fenced(language) = kind {
                    if !language.is_empty() {
                        self.text(&format!("  {language}"), DIM);
                        self.end_line();
                    }
                }
            }
            Tag::List(first) => {
                self.end_line();
                self.lists.push(first);
            }
            Tag::Item => {
                self.end_line();
                let marker = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        *number += 1;
                        format!("{}. ", *number - 1)
                    }
                    _ => "• ".to_string(),
                };
                self.indents.push(Span::raw(marker.as_str()).width());
                self.marker = Some(marker);
            }
            Tag::Emphasis => self.push_style(|s| s.add_modifier(Modifier::ITALIC)),
            Tag::Strong => self.push_style(|s| s.add_modifier(Modifier::BOLD)),
            Tag::Strikethrough => self.push_style(|s| s.add_modifier(Modifier::CROSSED_OUT)),
            Tag::Link { dest_url, .. } => {
                self.push_style(|s| s.fg(Color::Blue).add_modifier(Modifier::UNDERLINED));
                self.link = Some((dest_url.to_string(), String::new()));
            }
            Tag::Image { dest_url, .. } => {
                self.text("[image: ", DIM);
                self.push_style(|_| DIM);
                self.link = Some((dest_url.to_string(), String::new()));
            }
            Tag::TableHead => self.push_style(|s| s.add_modifier(Modifier::BOLD)),
            Tag::TableCell if !self.current.is_empty() => self.text(" │ ", DIM),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph if self.lists.is_empty() => self.end_block(),
            TagEnd::Paragraph => self.end_line(),
            TagEnd::Heading(_) => {
                self.styles.pop();
                self.end_block();
            }
            TagEnd::BlockQuote(_) => {
                self.end_line();
                self.quotes -= 1;
                if self.quotes == 0 {
                    self.end_block();
                }
            }
            TagEnd::CodeBlock => {
                self.in_code_block = false;
                self.end_block();
            }
            TagEnd::List(_) => {
                self.end_line();
                self.lists.pop();
                if self.lists.is_empty() {
                    self.end_block();
                }
            }
            TagEnd::Item => {
                self.end_line();
                self.indents.pop();
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
                self.styles.pop();
            }
            TagEnd::Link | TagEnd::Image => {
                self.styles.pop();
                let image = tag == TagEnd::Image;
                if let Some((url, shown)) = self.link.take() {
                    if url != shown && !url.is_empty() {
                        let url = if image && shown.is_empty() {
                            url
                        } else {
                            format!(" ({url})")
                        };
                        self.text(&url, DIM);
                    }
                }
                if image {
                    self.text("]", DIM);
                }
            }
            TagEnd::TableHead => {
                self.styles.pop();
                self.end_line();
            }
            TagEnd::TableRow => self.end_line(),
            TagEnd::Table => self.end_block(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(markdown: &str) -> Vec<String> {
        render(markdown).iter().map(Line::to_string).collect()
    }

    fn span<'a>(lines: &'a [Line<'static>], content: &str) -> &'a Span<'static> {
        lines
            .iter()
            .flat_map(|l| &l.spans)
            .find(|s| s.content == content)
            .unwrap_or_else(|| panic!("no span {content:?} in {lines:?}"))
    }

    #[test]
    fn markup_is_replaced_by_styles() {
        let lines = render("## Goal\n\nMake **this** work with `code` and *care*.");
        assert_eq!(
            lines.iter().map(Line::to_string).collect::<Vec<_>>(),
            ["Goal", "", "Make this work with code and care."]
        );
        let bold = Style::new().add_modifier(Modifier::BOLD);
        assert_eq!(span(&lines, "Goal").style, bold.add_modifier(Modifier::UNDERLINED));
        assert_eq!(span(&lines, "this").style, bold);
        assert_eq!(span(&lines, "code").style, CODE);
        assert_eq!(span(&lines, "care").style, Style::new().add_modifier(Modifier::ITALIC));
    }

    #[test]
    fn lists_show_markers_nesting_and_checkboxes() {
        assert_eq!(
            plain("- one\n  - inner\n- [x] done\n- [ ] todo\n\n1. first\n2. second\n   more"),
            [
                "• one",
                "  • inner",
                "• [x] done",
                "• [ ] todo",
                "",
                "1. first",
                "2. second",
                "   more"
            ]
        );
    }

    #[test]
    fn code_blocks_keep_their_lines_and_blank_lines() {
        assert_eq!(
            plain("before\n\n```sh\ncargo build\n\n# *not* emphasis\n```\n\nafter"),
            ["before", "", "  sh", "  cargo build", "  ", "  # *not* emphasis", "", "after"]
        );
    }

    #[test]
    fn links_quotes_rules_and_tables_stay_readable() {
        assert_eq!(
            plain("See [the spec](https://example.com/spec) or <https://example.com>.\n\n> quoted\n> text\n\n---\n\n| a | b |\n| - | - |\n| 1 | 2 |"),
            [
                "See the spec (https://example.com/spec) or https://example.com.",
                "",
                "│ quoted",
                "│ text",
                "",
                "────────",
                "",
                "a │ b",
                "1 │ 2"
            ]
        );
    }

    #[test]
    fn single_newlines_stay_line_breaks_and_controls_are_made_visible() {
        assert_eq!(plain("one\ntwo\u{202e}"), ["one", "two<U+202E>"]);
        assert!(render("").is_empty());
    }
}
