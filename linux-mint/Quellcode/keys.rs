// SPDX-License-Identifier: GPL-3.0-only
fn hotkey(key: usize, ctrl: bool, v: &View) -> Option<Action> {
    if ctrl {
        Some(match key {
            0x35 if !v.mini => Action::Mode(0),
            0x31..=0x34 if !v.mini => Action::Page(key - 0x31),
            0x36 if !v.mini => Action::Mode(1),
            0x38 if !v.mini => Action::Page(6),
            0x37 if !v.mini => Action::Mode(2),
            0xbc if !v.mini => Action::Page(5),
            0x4c => Action::Theme,
            0x4b => Action::Palette((v.scheme + 1) % 3),
            0x47 => Action::Auto(!v.auto),
            0x4e => Action::Adapter,
            0x5a => Action::Span,
            0x4d => Action::Mini,
            _ => return None,
        })
    } else if key == 27 {
        Some(if v.mini {
            Action::Mini
        } else {
            Action::Page(0)
        })
    } else {
        None
    }
}
