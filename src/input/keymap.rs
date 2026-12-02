use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

/// Converts a crossterm `KeyEvent` into Neovim's `nvim_input` key notation.
/// Returns `None` for events that should not be forwarded (e.g., key releases or unsupported keys).
pub fn key_event_to_nvim_input(event: KeyEvent) -> Option<String> {
    if event.kind == KeyEventKind::Release {
        return None;
    }

    let mods = event.modifiers;
    let ctrl = mods.contains(KeyModifiers::CONTROL);
    let alt = mods.contains(KeyModifiers::ALT);
    let shift = mods.contains(KeyModifiers::SHIFT);

    match event.code {
        KeyCode::Char(c) => {
            if !ctrl && !alt {
                if c == '<' {
                    Some("<LT>".to_string())
                } else {
                    Some(c.to_string())
                }
            } else {
                let mut out = String::from("<");
                if ctrl {
                    out.push_str("C-");
                }
                if alt {
                    out.push_str("M-");
                }
                let effective_shift = shift || c.is_ascii_uppercase();
                if effective_shift {
                    out.push_str("S-");
                }
                match c {
                    '<' => out.push_str("LT"),
                    ' ' => out.push_str("Space"),
                    _ if c.is_ascii_alphabetic() => out.push(c.to_ascii_lowercase()),
                    _ => out.push(c),
                }
                out.push('>');
                Some(out)
            }
        }
        KeyCode::BackTab => Some(format_special("Tab", ctrl, alt, true)),
        KeyCode::Enter => Some(format_special("CR", ctrl, alt, shift)),
        KeyCode::Backspace => Some(format_special("BS", ctrl, alt, shift)),
        KeyCode::Tab => Some(format_special("Tab", ctrl, alt, shift)),
        KeyCode::Esc => Some(format_special("Esc", ctrl, alt, shift)),
        KeyCode::Left => Some(format_special("Left", ctrl, alt, shift)),
        KeyCode::Right => Some(format_special("Right", ctrl, alt, shift)),
        KeyCode::Up => Some(format_special("Up", ctrl, alt, shift)),
        KeyCode::Down => Some(format_special("Down", ctrl, alt, shift)),
        KeyCode::Home => Some(format_special("Home", ctrl, alt, shift)),
        KeyCode::End => Some(format_special("End", ctrl, alt, shift)),
        KeyCode::PageUp => Some(format_special("PageUp", ctrl, alt, shift)),
        KeyCode::PageDown => Some(format_special("PageDown", ctrl, alt, shift)),
        KeyCode::Delete => Some(format_special("Del", ctrl, alt, shift)),
        KeyCode::Insert => Some(format_special("Insert", ctrl, alt, shift)),
        KeyCode::F(n) => {
            let name = format!("F{}", n);
            Some(format_special(&name, ctrl, alt, shift))
        }
        _ => None,
    }
}

fn format_special(name: &str, ctrl: bool, alt: bool, shift: bool) -> String {
    let mut out = String::from("<");
    if ctrl {
        out.push_str("C-");
    }
    if alt {
        out.push_str("M-");
    }
    if shift {
        out.push_str("S-");
    }
    out.push_str(name);
    out.push('>');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    #[test]
    fn converts_plain_and_escaped_chars() {
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::Char('a'), KeyModifiers::NONE)),
            Some("a".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::Char('A'), KeyModifiers::SHIFT)),
            Some("A".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::Char('<'), KeyModifiers::NONE)),
            Some("<LT>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::Char('あ'), KeyModifiers::NONE)),
            Some("あ".to_string())
        );
    }

    #[test]
    fn converts_modified_chars() {
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some("<C-c>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::Char('j'), KeyModifiers::ALT)),
            Some("<M-j>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(
                KeyCode::Char('x'),
                KeyModifiers::CONTROL | KeyModifiers::ALT
            )),
            Some("<C-M-x>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::Char(' '), KeyModifiers::CONTROL)),
            Some("<C-Space>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(
                KeyCode::Char('p'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )),
            Some("<C-S-p>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(
                KeyCode::Char('P'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )),
            Some("<C-S-p>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::Char('P'), KeyModifiers::CONTROL)),
            Some("<C-S-p>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(
                KeyCode::Char('1'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )),
            Some("<C-S-1>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(
                KeyCode::BackTab,
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )),
            Some("<C-S-Tab>".to_string())
        );
    }

    #[test]
    fn converts_special_keys() {
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::Enter, KeyModifiers::NONE)),
            Some("<CR>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::Esc, KeyModifiers::NONE)),
            Some("<Esc>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::BackTab, KeyModifiers::SHIFT)),
            Some("<S-Tab>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::Up, KeyModifiers::CONTROL)),
            Some("<C-Up>".to_string())
        );
        assert_eq!(
            key_event_to_nvim_input(key(KeyCode::F(5), KeyModifiers::NONE)),
            Some("<F5>".to_string())
        );
    }

    #[test]
    fn ignores_key_release() {
        let mut ev = key(KeyCode::Char('a'), KeyModifiers::NONE);
        ev.kind = KeyEventKind::Release;
        assert_eq!(key_event_to_nvim_input(ev), None);
    }
}
