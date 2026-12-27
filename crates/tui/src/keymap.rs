//! Translates keys and the mouse into actions.

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Position;

use crate::action::{Action, Direction, InReview, Spot, Walk, Window};
use crate::ask::Shown;
use crate::motion::{Find, Motion};
use crate::state::App;
use crate::state::dialogs::{Pending, ThemePicker};

/// Action of the key in the current state. While searching, letters are text.
/// Ignores `KeyEventKind::Release`, which some terminals send.
#[must_use]
pub fn action_for(app: &App, key: KeyEvent) -> Option<Action> {
    if key.kind == KeyEventKind::Release {
        return None;
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        let is_covered = app.help.is_some()
            || app.picker.is_some()
            || app.search.is_some()
            || app.command.is_some();
        return match key.code {
            KeyCode::Char('c') => Some(Action::Quit),
            _ if is_covered => None,
            _ if app.commit.is_some() => with_control(key.code, false),
            _ if app.peek().is_some() => with_control(key.code, false),
            _ if app.panel.is_some() => None,
            _ => {
                let reader = app.reader.as_ref();
                let reader = reader.filter(|reader| reader.typing.is_none())?;
                match reader.pending.prefix {
                    Some(_) => Some(Action::Walk(Walk::Cancel)),
                    None => with_control(key.code, true),
                }
            }
        };
    }
    if key.modifiers.contains(KeyModifiers::ALT) {
        return None;
    }
    let is_command = app.command.is_some();
    let is_theme = |picker: &ThemePicker| picker.typing.is_some();
    let is_typing = app.search.is_some()
        || app
            .reader
            .as_ref()
            .is_some_and(|reader| reader.typing.is_some())
        || app
            .panel
            .as_ref()
            .is_some_and(|panel| panel.typing.is_some());
    // The list of themes is over everything else.
    let is_typing = match &app.picker {
        Some(picker) => is_theme(picker),
        None => is_command || (is_typing && app.commit.is_none()),
    };
    if is_typing && app.help.is_none() {
        return match key.code {
            KeyCode::Char(letter) => Some(Action::SearchInput(letter)),
            KeyCode::Backspace => Some(Action::SearchErase),
            KeyCode::Enter => Some(Action::Enter),
            KeyCode::Esc => Some(Action::Back),
            KeyCode::Up => Some(Action::Move(Direction::Up)),
            KeyCode::Down => Some(Action::Move(Direction::Down)),
            _ => None,
        };
    }
    let is_list = app.panel.as_ref().is_some_and(|panel| panel.list.is_some());
    let special = if app.help.is_some() || app.picker.is_some() {
        None
    } else if let Some(view) = &app.commit {
        // On the changes of a review, the space marks what was read.
        match (&view.shown, key.code) {
            (Shown::Review(_), KeyCode::Char(' ')) => Some(Action::ToggleSeen),
            _ => in_commit(key.code),
        }
    } else if app
        .panel
        .as_ref()
        .is_some_and(|panel| panel.review.is_some())
    {
        let beside = app.peek().and_then(|_| in_peek(key.code));
        beside.or_else(|| in_review(key.code))
    } else if is_list {
        in_git_list(key.code)
    } else if let Some(reader) = app.reader.as_ref().filter(|_| app.panel.is_none()) {
        in_code(reader.pending, key.code)
    } else if app.windows.is_busy() {
        in_window(key)
    } else {
        None
    };
    if special.is_some() {
        return special;
    }
    let is_shifted = key.modifiers.contains(KeyModifiers::SHIFT);
    Some(match key.code {
        KeyCode::Up if is_shifted => Action::Scroll(false),
        KeyCode::Down if is_shifted => Action::Scroll(true),
        KeyCode::Char('K') => Action::Scroll(false),
        KeyCode::Char('J') => Action::Scroll(true),
        KeyCode::PageUp => Action::Page(false),
        KeyCode::PageDown => Action::Page(true),
        KeyCode::Home => Action::Edge(false),
        KeyCode::End => Action::Edge(true),
        KeyCode::Char('+' | '=') => Action::Zoom(true),
        KeyCode::Char('-') => Action::Zoom(false),
        KeyCode::Up | KeyCode::Char('k') => Action::Move(Direction::Up),
        KeyCode::Down | KeyCode::Char('j') => Action::Move(Direction::Down),
        KeyCode::Left | KeyCode::Char('h') => Action::Move(Direction::Left),
        KeyCode::Right | KeyCode::Char('l') => Action::Move(Direction::Right),
        KeyCode::Enter => Action::Enter,
        KeyCode::Esc | KeyCode::Backspace => Action::Back,
        KeyCode::Tab => Action::CycleFolder(true),
        KeyCode::BackTab => Action::CycleFolder(false),
        KeyCode::Char('/') => Action::StartSearch,
        KeyCode::Char('?') => Action::ToggleHelp,
        KeyCode::Char('1') => Action::ToggleWindow(Window::Details),
        KeyCode::Char('2') => Action::ToggleWindow(Window::Activity),
        KeyCode::Char('3') => Action::ToggleWindow(Window::Folder),
        KeyCode::Char('4') => Action::ToggleWindow(Window::Structure),
        KeyCode::Char('v') => Action::OpenReader,
        KeyCode::Char('i') => Action::ShowReading,
        KeyCode::Char('x') => Action::ShowImpact,
        KeyCode::Char('m') => Action::MarkPath,
        KeyCode::Char('y') => Action::ShowCycle,
        KeyCode::Char('d') => Action::ShowDiff,
        KeyCode::Char(' ') => Action::ToggleSeen,
        KeyCode::Char('u') => Action::ShowCoupling,
        KeyCode::Char('L') => Action::ShowLibraries,
        KeyCode::Char('z') => Action::ShowLoose,
        KeyCode::Char('b') => Action::ToggleTrail,
        KeyCode::Char('B') => Action::ShowTrail,
        KeyCode::Char('H') => Action::ShowHistory,
        KeyCode::Char('A') => Action::ShowPeople,
        KeyCode::Char('G') => Action::OpenGit,
        KeyCode::Char('O') => Action::OpenLink,
        KeyCode::Char('w') => Action::ChooseWindow,
        KeyCode::Char('0') => Action::ResetWindows,
        KeyCode::Char('o') => Action::OpenInEditor,
        KeyCode::Char('e') => Action::FollowEditor,
        KeyCode::Char('c') => Action::ToggleHeat,
        KeyCode::Char('g') => Action::ShowImports,
        KeyCode::Char('t') => Action::ShowFolders,
        KeyCode::Char('s') => Action::ShowContents,
        KeyCode::Char('f') => Action::ShowFileColumns,
        KeyCode::Char('r') => Action::ShowRelations,
        KeyCode::Char('n') => Action::CycleFile(true),
        KeyCode::Char('p') => Action::CycleFile(false),
        KeyCode::Char(']') => Action::CycleModule(true),
        KeyCode::Char('[') => Action::CycleModule(false),
        KeyCode::Char('T') => Action::ShowThemes,
        KeyCode::Char('R') => Action::Rescan,
        KeyCode::Char(':') => Action::Walk(Walk::Command),
        KeyCode::Char('q') => Action::HowToQuit,
        _ => return None,
    })
}

/// Keys that change meaning on the changes of a commit.
fn in_commit(code: KeyCode) -> Option<Action> {
    Some(match code {
        KeyCode::PageDown | KeyCode::Char(' ') => Action::Page(true),
        KeyCode::PageUp => Action::Page(false),
        KeyCode::End | KeyCode::Char('G') => Action::Edge(true),
        KeyCode::Home | KeyCode::Char('g') => Action::Edge(false),
        KeyCode::Char(']') => Action::NextSymbol(true),
        KeyCode::Char('[') => Action::NextSymbol(false),
        _ => return None,
    })
}

/// Keys held with `Ctrl`, as in Neovim. `Ctrl+i` is `Tab` for a terminal. Only the code has
/// jumps.
fn with_control(code: KeyCode, is_code: bool) -> Option<Action> {
    Some(match code {
        KeyCode::Char('f') => Action::Page(true),
        KeyCode::Char('b') => Action::Page(false),
        KeyCode::Char('d') => half_page(true, is_code),
        KeyCode::Char('u') => half_page(false, is_code),
        KeyCode::Char('e') => Action::Scroll(true),
        KeyCode::Char('y') => Action::Scroll(false),
        KeyCode::Char('o') if is_code => Action::Walk(Walk::Jump(false)),
        KeyCode::Char('i') if is_code => Action::Walk(Walk::Jump(true)),
        KeyCode::Home if is_code => Action::Walk(Walk::Go(Motion::FirstLine)),
        KeyCode::End if is_code => Action::Walk(Walk::Go(Motion::LastLine)),
        _ => return None,
    })
}

const fn half_page(is_down: bool, is_code: bool) -> Action {
    if is_code {
        Action::Walk(Walk::HalfPage(is_down))
    } else {
        Action::Page(is_down)
    }
}

/// Keys that change meaning in the code dialog: those of Neovim that go somewhere, and the ones
/// about git.
fn in_code(pending: Pending, code: KeyCode) -> Option<Action> {
    if let Some(prefix) = pending.prefix {
        return Some(after(prefix, code));
    }
    let KeyCode::Char(letter) = code else {
        return Some(match code {
            KeyCode::PageDown => Action::Page(true),
            KeyCode::PageUp => Action::Page(false),
            KeyCode::End => Action::Walk(Walk::Go(Motion::LineEnd)),
            KeyCode::Home => Action::Walk(Walk::Go(Motion::LineStart)),
            KeyCode::Tab => Action::Walk(Walk::Jump(true)),
            KeyCode::BackTab => Action::SwitchPane,
            KeyCode::Backspace => Action::Walk(Walk::Go(Motion::Left)),
            _ => return None,
        });
    };
    let motion = match letter {
        '0' if pending.count.is_none() => Motion::LineStart,
        '^' | '_' => Motion::FirstText,
        '$' => Motion::LineEnd,
        '|' => Motion::Column,
        '+' => Motion::TextOfLine(true),
        '-' => Motion::TextOfLine(false),
        'w' => Motion::Word(false),
        'W' => Motion::Word(true),
        'b' => Motion::WordBack(false),
        'B' => Motion::WordBack(true),
        'e' => Motion::WordEnd(false),
        'E' => Motion::WordEnd(true),
        '}' => Motion::Paragraph(true),
        '{' => Motion::Paragraph(false),
        '%' => Motion::Pair,
        'G' => Motion::LastLine,
        _ => {
            return Some(match letter {
                '0'..='9' | 'g' | 'z' | 'f' | 'F' | 't' | 'T' | ']' | '[' => {
                    Action::Walk(Walk::Await(letter))
                }
                ' ' => Action::Page(true),
                ';' => Action::Walk(Walk::Again(true)),
                ',' => Action::Walk(Walk::Again(false)),
                'H' => Action::Walk(Walk::Screen(Spot::Top)),
                'M' => Action::Walk(Walk::Screen(Spot::Middle)),
                'L' => Action::Walk(Walk::Screen(Spot::Bottom)),
                '*' => Action::Walk(Walk::Word(true)),
                '#' => Action::Walk(Walk::Word(false)),
                ':' => Action::Walk(Walk::Command),
                'n' => Action::FindNext(true),
                'N' => Action::FindNext(false),
                'd' => Action::ShowChanges,
                '<' => Action::WalkRevisions(true),
                '>' => Action::WalkRevisions(false),
                'a' => Action::ToggleBlame,
                'c' => Action::ShowCommit,
                _ => return None,
            });
        }
    };
    Some(Action::Walk(Walk::Go(motion)))
}

/// The second key of two. One that means nothing gives up on both.
fn after(prefix: char, code: KeyCode) -> Action {
    let go = |motion| Action::Walk(Walk::Go(motion));
    let align = |spot| Action::Walk(Walk::Align(spot));
    match (prefix, code) {
        ('f' | 'F' | 't' | 'T', KeyCode::Char(letter)) => go(Motion::Letter(Find {
            letter,
            forward: prefix.is_lowercase(),
            till: prefix.eq_ignore_ascii_case(&'t'),
        })),
        ('g', KeyCode::Char('g')) => go(Motion::FirstLine),
        ('g', KeyCode::Char('e')) => go(Motion::WordEndBack(false)),
        ('g', KeyCode::Char('E')) => go(Motion::WordEndBack(true)),
        ('g', KeyCode::Char('_')) => go(Motion::LastText),
        ('g', KeyCode::Char('j') | KeyCode::Down) => go(Motion::Down),
        ('g', KeyCode::Char('k') | KeyCode::Up) => go(Motion::Up),
        ('g', KeyCode::Char('d' | 'D')) => Action::Walk(Walk::Declaration),
        ('g', KeyCode::Char('O')) => Action::SwitchPane,
        // `T` alone goes to a letter here.
        ('g', KeyCode::Char('T')) => Action::ShowThemes,
        ('g', KeyCode::Char('h')) => Action::ShowHistory,
        ('g', KeyCode::Char('l')) => Action::ShowLineHistory,
        ('z', KeyCode::Char('t') | KeyCode::Enter) => align(Spot::Top),
        ('z', KeyCode::Char('z' | '.')) => align(Spot::Middle),
        ('z', KeyCode::Char('b' | '-')) => align(Spot::Bottom),
        (']', KeyCode::Char(']' | 'm')) => Action::NextSymbol(true),
        ('[', KeyCode::Char('[' | 'm')) => Action::NextSymbol(false),
        (']', KeyCode::Char('c')) => Action::Walk(Walk::Change(true)),
        ('[', KeyCode::Char('c')) => Action::Walk(Walk::Change(false)),
        _ => Action::Walk(Walk::Cancel),
    }
}

/// Keys that change meaning on the review.
fn in_review(code: KeyCode) -> Option<Action> {
    Some(Action::Review(match code {
        KeyCode::Char(digit @ '1'..='5') => InReview::Tab(usize::from(digit as u8 - b'0')),
        KeyCode::Left | KeyCode::Char('h') | KeyCode::BackTab => InReview::Beside(false),
        KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => InReview::Beside(true),
        KeyCode::Char('o') => InReview::Order,
        KeyCode::Char('f') => InReview::Whole,
        KeyCode::Char(key @ ('a' | 'x' | 'c' | 'm' | 'r')) => InReview::Button(key),
        _ => return None,
    }))
}

/// Keys that change meaning while they are on the changes beside the list of the review.
fn in_peek(code: KeyCode) -> Option<Action> {
    Some(match code {
        KeyCode::Char(']') => Action::NextSymbol(true),
        KeyCode::Char('[') => Action::NextSymbol(false),
        KeyCode::Char('g') => Action::Edge(false),
        KeyCode::Char('G') => Action::Edge(true),
        KeyCode::Left | KeyCode::Char('h') => Action::Move(Direction::Left),
        KeyCode::Right | KeyCode::Char('l') => Action::Move(Direction::Right),
        _ => return None,
    })
}

/// Keys that change meaning on a list that comes from git.
fn in_git_list(code: KeyCode) -> Option<Action> {
    Some(match code {
        KeyCode::Char('c') => Action::Compare,
        _ => return None,
    })
}

/// Keys that change meaning while a tile is chosen.
fn in_window(key: KeyEvent) -> Option<Action> {
    let is_shifted = key.modifiers.contains(KeyModifiers::SHIFT);
    Some(match key.code {
        KeyCode::Char('H') => Action::PushWindow(Direction::Left),
        KeyCode::Char('J') => Action::PushWindow(Direction::Down),
        KeyCode::Char('K') => Action::PushWindow(Direction::Up),
        KeyCode::Char('L') => Action::PushWindow(Direction::Right),
        KeyCode::Left if is_shifted => Action::PushWindow(Direction::Left),
        KeyCode::Down if is_shifted => Action::PushWindow(Direction::Down),
        KeyCode::Up if is_shifted => Action::PushWindow(Direction::Up),
        KeyCode::Right if is_shifted => Action::PushWindow(Direction::Right),
        KeyCode::Char('s') => Action::TurnWindow,
        KeyCode::Char('>') => Action::ResizeWindow(Direction::Right),
        KeyCode::Char('<') => Action::ResizeWindow(Direction::Left),
        KeyCode::Char('+' | '=') => Action::ResizeWindow(Direction::Down),
        KeyCode::Char('-') => Action::ResizeWindow(Direction::Up),
        _ => return None,
    })
}

/// The keys that a name of the keys dialog or of the last row stands for, one after the other.
/// `None` if it is not that of a key, as `wheel`, or if it is that of several.
#[must_use]
pub fn keys_of(name: &str) -> Option<Vec<KeyEvent>> {
    let plain = |code: KeyCode| Some(vec![KeyEvent::from(code)]);
    let letter = |name: &str| {
        let mut letters = name.chars();
        let letter = letters.next().filter(|_| letters.next().is_none())?;
        Some(KeyEvent::from(KeyCode::Char(letter)))
    };
    match name {
        "←" => plain(KeyCode::Left),
        "→" => plain(KeyCode::Right),
        "↑" => plain(KeyCode::Up),
        "↓" => plain(KeyCode::Down),
        "enter" => plain(KeyCode::Enter),
        "esc" => plain(KeyCode::Esc),
        "tab" => plain(KeyCode::Tab),
        "shift tab" => plain(KeyCode::BackTab),
        "PgUp" => plain(KeyCode::PageUp),
        "PgDn" => plain(KeyCode::PageDown),
        "Home" => plain(KeyCode::Home),
        "End" => plain(KeyCode::End),
        // The name of a file comes next.
        ":e" => Some(":e ".chars().map(|key| KeyCode::Char(key).into()).collect()),
        _ if name.starts_with(':') && name.len() > 1 => {
            let keys = name.chars().map(KeyCode::Char);
            Some(keys.chain([KeyCode::Enter]).map(KeyEvent::from).collect())
        }
        _ => match name.split_once(' ') {
            None => Some(vec![letter(name)?]),
            Some(("ctrl", key)) => {
                let key = letter(key)?;
                Some(vec![KeyEvent::new(key.code, KeyModifiers::CONTROL)])
            }
            Some((first, second)) => Some(vec![letter(first)?, letter(second)?]),
        },
    }
}

/// Action of the mouse: the left button is for what is under the pointer, and the right one goes
/// back.
#[must_use]
pub fn action_for_mouse(event: MouseEvent) -> Option<Action> {
    let position = Position::new(event.column, event.row);
    let is_zoom = event.modifiers.contains(KeyModifiers::CONTROL);
    match event.kind {
        MouseEventKind::ScrollUp if is_zoom => Some(Action::Zoom(true)),
        MouseEventKind::ScrollDown if is_zoom => Some(Action::Zoom(false)),
        MouseEventKind::ScrollUp => Some(Action::Wheel(position, false)),
        MouseEventKind::ScrollDown => Some(Action::Wheel(position, true)),
        MouseEventKind::Down(MouseButton::Left) => Some(Action::Click(position)),
        MouseEventKind::Down(MouseButton::Right) => Some(Action::Back),
        MouseEventKind::Drag(MouseButton::Left) => Some(Action::Drag(position)),
        MouseEventKind::Up(MouseButton::Left) => Some(Action::Release),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Search;

    #[test]
    fn letters_are_text_only_while_searching() {
        let quit = KeyEvent::from(KeyCode::Char('q'));
        let searching = App {
            search: Some(Search::default()),
            ..App::default()
        };
        assert_eq!(action_for(&App::default(), quit), Some(Action::HowToQuit));
        assert_eq!(action_for(&searching, quit), Some(Action::SearchInput('q')));

        let interrupt = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(action_for(&searching, interrupt), Some(Action::Quit));
    }

    #[test]
    fn every_key_is_in_the_dialog() {
        use crate::state::dialogs::Page;
        let sections = Page::ALL.into_iter().flat_map(crate::keys::sections);
        let keys = sections.flatten().flat_map(|section| section.keys);
        let named: Vec<&str> = keys.flat_map(|(names, _)| *names).copied().collect();
        let app = App::default();
        for letter in '!'..='~' {
            let action = action_for(&app, KeyEvent::from(KeyCode::Char(letter)));
            match action {
                // `=` is `+` without the shift.
                None | Some(Action::HowToQuit) => {}
                Some(_) if letter == '=' => {}
                // It is there with what can be typed after it.
                Some(_) if letter == ':' => {}
                Some(action) => {
                    let name = letter.to_string();
                    assert!(named.contains(&name.as_str()), "{letter}: {action:?}");
                }
            }
        }
    }

    #[test]
    fn every_key_of_the_code_is_in_its_pages() {
        use crate::state::dialogs::Page;
        let sections = [Page::Code, Page::Lines].into_iter();
        let keys = sections.flat_map(crate::keys::sections).flatten();
        let keys = keys.flat_map(|section| section.keys);
        let named: Vec<&str> = keys.flat_map(|(names, _)| *names).copied().collect();
        let is_named = |keys: &str| assert!(named.contains(&keys), "{keys} is not there");
        for letter in '!'..='~' {
            let is_alone = !matches!(letter, '1'..='9' | 'g' | 'z' | ']' | '[' | '_');
            if is_alone && in_code(Pending::default(), KeyCode::Char(letter)).is_some() {
                is_named(&letter.to_string());
            }
            for prefix in ['g', 'z', ']', '['] {
                let is_other = matches!(
                    (prefix, letter),
                    ('g', 'j' | 'k' | 'D') | ('z', '.' | '-') | (_, 'm')
                );
                let action = after(prefix, KeyCode::Char(letter));
                if action != Action::Walk(Walk::Cancel) && !is_other {
                    is_named(&format!("{prefix} {letter}"));
                }
            }
        }
    }

    #[test]
    fn released_keys_do_nothing() {
        let key =
            KeyEvent::new_with_kind(KeyCode::Enter, KeyModifiers::NONE, KeyEventKind::Release);
        assert_eq!(action_for(&App::default(), key), None);
    }
}
