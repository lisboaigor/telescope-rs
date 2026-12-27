//! The parts of the first line of a commit that say something by themselves: its kind, as in
//! `fix(api):`, and the numbers of issues and pull requests, as `#42`.

use ratatui::buffer::Buffer;
use ratatui::style::Style;

use crate::canvas::{width, write};
use crate::theme::Theme;

/// Colors those parts of `subject`, which is already written at `x`, `y`.
pub(super) fn color_subject(buffer: &mut Buffer, (x, y): (u16, u16), subject: &str, theme: &Theme) {
    if let Some((kind, _)) = subject.split_once(':') {
        let (name, scope) = kind.split_once('(').unwrap_or((kind, ""));
        let name = name.trim_end_matches('!').to_ascii_lowercase();
        let color = match name.as_str() {
            "feat" => Some(theme.ok),
            "fix" | "hotfix" | "revert" => Some(theme.cycle),
            "docs" | "doc" | "test" | "tests" => Some(theme.incoming),
            "refactor" | "perf" | "style" => Some(theme.keyword),
            "chore" | "build" | "ci" | "merge" => Some(theme.outgoing),
            _ => None,
        };
        let is_scope = scope.is_empty() || scope.trim_end_matches('!').ends_with(')');
        if let Some(color) = color.filter(|_| is_scope) {
            let text = format!("{kind}:");
            write(buffer, x, y, &text, Style::new().fg(color).bold());
        }
    }
    for (at, _) in subject.match_indices('#') {
        let digits = subject[at + 1..].chars().take_while(char::is_ascii_digit);
        let end = at + 1 + digits.count();
        if end > at + 1 {
            let style = Style::new().fg(theme.focus);
            write(
                buffer,
                x + width(&subject[..at]),
                y,
                &subject[at..end],
                style,
            );
        }
    }
}
