//! OS-independent key handling shared by the Windows and macOS front ends.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Pass,
    Suppress,
    Newline,
    Send,
}

/// Tracks the main and keypad Enter keys so that one physical press is converted once.
#[derive(Default)]
pub struct Policy {
    held: [Option<Action>; 2],
}

impl Policy {
    /// `remap` is `None` to leave a new press alone, otherwise `Some(send)`.
    /// Auto-repeats of a converted press are suppressed.
    pub fn down(&mut self, keypad: bool, remap: Option<bool>) -> Action {
        let slot = &mut self.held[keypad as usize];
        match *slot {
            Some(Action::Pass) => Action::Pass,
            Some(_) => Action::Suppress,
            None => {
                let action = match remap {
                    None => Action::Pass,
                    Some(true) => Action::Send,
                    Some(false) => Action::Newline,
                };
                *slot = Some(action);
                action
            }
        }
    }

    /// Returns the action chosen when this key went down.
    pub fn up(&mut self, keypad: bool) -> Action {
        self.held[keypad as usize].take().unwrap_or(Action::Pass)
    }
}

/// Discord, Discord PTB, Discord Canary, ... on both Windows (`DiscordPTB.exe`)
/// and macOS (`Discord PTB`): any executable whose file name starts with "Discord".
pub fn is_discord(path: &str) -> bool {
    path.rsplit(['/', '\\'])
        .next()
        .and_then(|name| name.as_bytes().get(..7))
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"discord"))
}

pub const KEY_ENTER: u16 = 0x0D;
pub const KEY_LSHIFT: u16 = 0xA0;
pub const KEY_LCTRL: u16 = 0xA2;
pub const KEY_RCTRL: u16 = 0xA3;

/// Windows key events `(virtual key, key up)` replacing one Enter press.
/// Newline is Shift+Enter; Send releases the held Ctrl keys around a plain Enter.
pub fn sequence(send: bool, left_ctrl: bool, right_ctrl: bool) -> Vec<(u16, bool)> {
    let mods: Vec<u16> = if send {
        [(left_ctrl, KEY_LCTRL), (right_ctrl, KEY_RCTRL)]
            .into_iter()
            .filter_map(|(held, vk)| held.then_some(vk))
            .collect()
    } else {
        vec![KEY_LSHIFT]
    };
    // Newline presses Shift first; Send releases Ctrl first.
    let mut keys: Vec<(u16, bool)> = mods.iter().map(|&vk| (vk, send)).collect();
    keys.extend([(KEY_ENTER, false), (KEY_ENTER, true)]);
    keys.extend(mods.iter().map(|&vk| (vk, !send)));
    keys
}

pub const MAC_SHIFT: u64 = 1 << 17;
pub const MAC_CONTROL: u64 = 1 << 18;
pub const MAC_OPTION: u64 = 1 << 19;
pub const MAC_COMMAND: u64 = 1 << 20;
/// Device-dependent left/right Command bits.
const MAC_DEVICE_COMMAND: u64 = 0x08 | 0x10;

/// macOS rewrites the event's modifier flags instead of injecting new events.
pub fn mac_flags(flags: u64, send: bool) -> u64 {
    if send {
        flags & !(MAC_COMMAND | MAC_DEVICE_COMMAND)
    } else {
        flags | MAC_SHIFT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_conversion_per_press() {
        let mut p = Policy::default();
        assert_eq!(p.down(false, Some(false)), Action::Newline);
        assert_eq!(p.down(false, Some(true)), Action::Suppress);
        assert_eq!(p.up(false), Action::Newline);
        assert_eq!(p.down(false, Some(true)), Action::Send);
        assert_eq!(p.up(false), Action::Send);
    }

    #[test]
    fn untouched_press_stays_untouched() {
        let mut p = Policy::default();
        assert_eq!(p.down(false, None), Action::Pass);
        assert_eq!(p.down(false, Some(true)), Action::Pass);
        assert_eq!(p.up(false), Action::Pass);
        assert_eq!(p.up(false), Action::Pass);
    }

    #[test]
    fn keypad_is_independent() {
        let mut p = Policy::default();
        assert_eq!(p.down(false, Some(false)), Action::Newline);
        assert_eq!(p.down(true, Some(true)), Action::Send);
        assert_eq!(p.up(false), Action::Newline);
        assert_eq!(p.down(true, None), Action::Suppress);
    }

    #[test]
    fn discord_editions() {
        for path in [
            r"C:\Users\a\AppData\Local\Discord\app-1.0.9269\Discord.exe",
            r"C:\x\DiscordPTB.exe",
            r"C:\x\DiscordCanary.exe",
            "/Applications/Discord PTB.app/Contents/MacOS/Discord PTB",
            "/Applications/Discord Canary.app/Contents/MacOS/Discord Canary",
            "/Applications/Discord.app/Contents/MacOS/Discord",
        ] {
            assert!(is_discord(path), "{path}");
        }
        for path in [
            r"C:\Discord\Update.exe",
            "/Applications/Slack.app/Contents/MacOS/Slack",
            "Disc",
            "",
            "ディスコード",
        ] {
            assert!(!is_discord(path), "{path}");
        }
    }

    #[test]
    fn windows_sequences() {
        assert_eq!(
            sequence(false, false, false),
            [
                (KEY_LSHIFT, false),
                (KEY_ENTER, false),
                (KEY_ENTER, true),
                (KEY_LSHIFT, true)
            ]
        );
        assert_eq!(
            sequence(true, true, true),
            [
                (KEY_LCTRL, true),
                (KEY_RCTRL, true),
                (KEY_ENTER, false),
                (KEY_ENTER, true),
                (KEY_LCTRL, false),
                (KEY_RCTRL, false),
            ]
        );
        assert_eq!(
            sequence(true, false, true),
            [
                (KEY_RCTRL, true),
                (KEY_ENTER, false),
                (KEY_ENTER, true),
                (KEY_RCTRL, false)
            ]
        );
    }

    #[test]
    fn mac_flag_rewrites() {
        let caps = 1 << 16;
        assert_eq!(mac_flags(caps, false), caps | MAC_SHIFT);
        assert_eq!(
            mac_flags(MAC_COMMAND | MAC_DEVICE_COMMAND | caps, true),
            caps
        );
    }
}
