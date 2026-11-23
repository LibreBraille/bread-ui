//! Keys a screen takes from the firmware: braille chords, typed characters and thumb keys, by the
//! codes the firmware gives them (`native_runtime.h`, KEYS).
use std::fmt;

const CHORD: u32 = 0xF800;
const CHAR: u32 = 0x2800;
/// The firmware's mark, on the NLS eReader, for a chord typed without Space in contracted braille.
const FAKE_SPACE: u32 = 0x200_0000;
/// Set on some typed characters by the firmware; not part of what was typed.
const CHAR_FLAG: u32 = 0x1_0000;
const BACKSPACE: u8 = 0x40;
const ENTER: u8 = 0x80;

/// A key combination. Braille chords are Space with dots; Backspace is dot 7 and Enter dot 8, and
/// a chord may have both. In computer braille, Backspace or Enter with a letter needs Space, or it
/// is typed as text; in contracted braille Space may be left out, and either way is the same key.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Key(u32);

impl Key {
    /// The Next thumb key.
    pub const NEXT: Key = Key(0x80_0000);
    /// The Previous thumb key.
    pub const PREVIOUS: Key = Key(0x10_0000);
    /// The Advance thumb key.
    pub const ADVANCE: Key = Key(0x40_0000);
    /// The Back thumb key.
    pub const BACK: Key = Key(0x20_0000);

    /// Space with these dots: bit n-1 for dot n (0x40 Backspace, 0x80 Enter).
    pub const fn chord(dots: u8) -> Key { Key(CHORD | dots as u32) }
    /// Space with a letter (a to z): `Key::space('r')` is Space+R.
    pub fn space(letter: char) -> Key { Key::chord(letter_dots(letter)) }
    /// Enter with a letter: `Key::enter('t')` is Enter+T.
    pub fn enter(letter: char) -> Key { Key::chord(letter_dots(letter) | ENTER) }
    /// Backspace with a letter: `Key::backspace('d')` is Backspace+D.
    pub fn backspace(letter: char) -> Key { Key::chord(letter_dots(letter) | BACKSPACE) }
    /// The same chord with Enter too.
    pub const fn with_enter(self) -> Key { if self.is_chord() { Key(self.0 | ENTER as u32) } else { self } }
    /// The same chord with Backspace too.
    pub const fn with_backspace(self) -> Key { if self.is_chord() { Key(self.0 | BACKSPACE as u32) } else { self } }
    /// A letter typed on its own. A list uses letters to move to the row they start; a screen
    /// that takes one gives that up for it.
    pub fn typed(letter: char) -> Key { Key::typed_dots(letter_dots(letter)) }
    /// Dots typed on their own, as a character.
    pub const fn typed_dots(dots: u8) -> Key { Key(CHAR | dots as u32) }
    /// Whether it is a character typed on its own.
    pub const fn is_typed(self) -> bool { self.0 & !0xFF == CHAR }
    /// A key by the firmware's code, as an app receives it.
    pub const fn from_code(code: u32) -> Key {
        if code & 0xFF00 == CHORD { Key(code & !FAKE_SPACE) }
        else if code & !(CHAR_FLAG | 0xFF) == CHAR { Key(code & !CHAR_FLAG) }
        else { Key(code) }
    }
    /// Its code, as the firmware gives it with Space.
    pub const fn code(self) -> u32 { self.0 }
    /// A chord's or typed character's dots (bit n-1 for dot n).
    pub const fn dots(self) -> Option<u8> {
        if self.is_chord() || self.0 & !0xFF == CHAR { Some(self.0 as u8) } else { None }
    }
    const fn is_chord(self) -> bool { self.0 & !0xFF == CHORD }
    /// Every code the firmware gives this key: a chord with Backspace or Enter and dots also comes
    /// without Space, marked, on the NLS eReader.
    pub(crate) fn codes(self) -> Vec<u32> {
        let mut codes = vec![self.0];
        if self.is_chord() && self.0 & 0xC0 != 0 && self.0 & 0x3F != 0 { codes.push(self.0 | FAKE_SPACE); }
        if self.is_typed() { codes.push(self.0 | CHAR_FLAG); }
        codes
    }
}

impl fmt::Display for Key {
    /// As the firmware's own help names keys: "Space+R", "Enter+T", "Backspace+Enter+T".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Key::NEXT => return f.write_str("Next"),
            Key::PREVIOUS => return f.write_str("Previous"),
            Key::ADVANCE => return f.write_str("Advance"),
            Key::BACK => return f.write_str("Back"),
            _ => {}
        }
        let Some(dots) = self.dots() else { return write!(f, "key {:#x}", self.0) };
        let rest = dots & 0x3F;
        let name = LETTERS.iter().position(|&d| d == rest).map(|i| char::from(b'A' + i as u8).to_string())
            .unwrap_or_else(|| format!("Dots{}", (1..=6).filter(|n| rest >> (n - 1) & 1 == 1).map(|n| n.to_string()).collect::<String>()));
        if !self.is_chord() { return f.write_str(&name.to_lowercase()); }
        let mut parts = Vec::new();
        if dots & BACKSPACE != 0 { parts.push("Backspace".to_string()); }
        if dots & ENTER != 0 { parts.push("Enter".to_string()); }
        if parts.is_empty() { parts.push("Space".to_string()); }
        if rest != 0 { parts.push(name); }
        f.write_str(&parts.join("+"))
    }
}

/// The letters a to z, as dots (bit n-1 for dot n).
const LETTERS: [u8; 26] = [
    0x01, 0x03, 0x09, 0x19, 0x11, 0x0B, 0x1B, 0x13, 0x0A, 0x1A, 0x05, 0x07, 0x0D,
    0x1D, 0x15, 0x0F, 0x1F, 0x17, 0x0E, 0x1E, 0x25, 0x27, 0x3A, 0x2D, 0x3D, 0x35,
];

fn letter_dots(letter: char) -> u8 {
    let c = letter.to_ascii_lowercase();
    assert!(c.is_ascii_lowercase(), "a letter key is a to z; use Key::chord for other dots");
    LETTERS[(c as u8 - b'a') as usize]
}
