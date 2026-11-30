//! What the screen layer asks of the reader: `bread_app::App`, or a recording fake in tests.
use crate::item::Notice;
use bread_app::{text, App, Braille, FileChange, Frame, Pick, Picked, Presented, Result, Row, ScreenId, SurfaceFlags, System, SystemKind, TextAt, TextFlags, WaitFlags};
use std::time::Duration;

/// The native calls the screens are built from (a subset of [`App`]'s).
pub trait Native {
    fn width(&self) -> usize;
    fn rows(&mut self, screen: ScreenId, rows: &[Row]) -> Result<()>;
    fn label(&mut self, screen: ScreenId, index: usize, text: &str) -> Result<()>;
    fn insert_row(&mut self, screen: ScreenId, index: usize, id: u32, label: &str) -> Result<()>;
    fn remove_row(&mut self, screen: ScreenId, index: usize) -> Result<()>;
    /// Move a row or widget, the cursor staying on its row.
    fn move_row(&mut self, screen: ScreenId, from: usize, to: usize) -> Result<()>;
    fn cursor(&mut self, screen: ScreenId, index: usize) -> Result<()>;
    fn can_back(&mut self, screen: ScreenId, can_back: bool) -> Result<()>;
    fn add_toggle(&mut self, screen: ScreenId, id: u32, label: &str, on: bool) -> Result<()>;
    fn set_toggle(&mut self, screen: ScreenId, id: u32, on: bool) -> Result<()>;
    fn toggle(&self, screen: ScreenId, id: u32) -> Result<bool>;
    fn add_text(&mut self, screen: ScreenId, id: u32, label: &str, value: &str, flags: TextFlags) -> Result<()>;
    fn set_text(&mut self, screen: ScreenId, id: u32, value: &str) -> Result<()>;
    fn text(&self, screen: ScreenId, id: u32) -> Result<String>;
    fn add_choice(&mut self, screen: ScreenId, id: u32, label: &str, options: &[&str], selected: usize) -> Result<()>;
    fn set_choice(&mut self, screen: ScreenId, id: u32, index: usize) -> Result<()>;
    fn choice(&self, screen: ScreenId, id: u32) -> Result<usize>;
    fn add_status(&mut self, screen: ScreenId, id: u32, text: &str) -> Result<()>;
    fn set_status(&mut self, screen: ScreenId, id: u32, text: &str, announce: bool) -> Result<()>;
    fn add_progress(&mut self, screen: ScreenId, id: u32, label: &str, step: bool) -> Result<()>;
    fn update_progress(&mut self, screen: ScreenId, id: u32, done: u32, total: u32, step: Option<&str>) -> Result<()>;
    fn push(&mut self, screen: ScreenId) -> Result<()>;
    fn push_surface(&mut self, screen: ScreenId, flags: SurfaceFlags) -> Result<()>;
    fn pop(&mut self, screen: ScreenId) -> Result<()>;
    fn present(&mut self, frame: &Frame) -> Result<Presented>;
    fn ask(&mut self, screen: ScreenId, question: &str) -> Result<()>;
    fn ask_choice(&mut self, screen: ScreenId, options: &[&str], initial: usize) -> Result<()>;
    fn value(&mut self, screen: ScreenId, label: &str, initial: &str) -> Result<()>;
    fn value_text(&self, screen: ScreenId) -> Result<String>;
    fn editor(&mut self, screen: ScreenId, label: &str, initial: &str) -> Result<()>;
    fn editor_text(&self, screen: ScreenId) -> Result<String>;
    fn form(&mut self, screen: ScreenId, title: &str) -> Result<()>;
    /// A form whose confirm and cancel rows say `confirm` and `cancel`.
    fn form_with(&mut self, screen: ScreenId, title: &str, confirm: &str, cancel: &str) -> Result<()> {
        let _ = (confirm, cancel);
        self.form(screen, title)
    }
    fn document(&mut self, screen: ScreenId, text: &str) -> Result<()>;
    /// The stock editors' file picker; it answers once.
    fn pick_file(&mut self, screen: ScreenId, pick: &Pick) -> Result<()>;
    /// A picker's answer, until the next poll.
    fn picked(&self, screen: ScreenId) -> Result<Picked>;
    /// What a picker renamed or deleted, until the next poll.
    fn file_change(&self, screen: ScreenId) -> Result<Option<FileChange>>;
    fn message(&mut self, screen: ScreenId, text: &str, timeout: Option<Duration>) -> Result<()>;
    fn wait(&mut self, screen: ScreenId, message: &str, flags: WaitFlags) -> Result<()>;
    fn set_wait(&mut self, screen: ScreenId, message: &str) -> Result<()>;
    fn progress(&mut self, screen: ScreenId, done: u32, total: u32) -> Result<()>;
    fn speak(&mut self, text: &str) -> Result<bool>;
    /// Speak after what is being said instead of interrupting it.
    fn speak_after(&mut self, text: &str) -> Result<bool>;
    /// A firmware sound (FeedbackType) now.
    fn feedback(&mut self, feedback: i32) -> Result<bool>;
    /// A system dialog from the notification centre: its id, which its answer carries.
    fn system(&mut self, kind: SystemKind, notice: &Notice) -> Result<u32>;
    /// Close a system dialog that is showing (it answers 0).
    fn system_close(&mut self, id: u32) -> Result<()>;
    /// A braille cell as the computer braille table of the device's language reads it, whatever
    /// grade the user reads ("" if it cannot).
    fn backtranslate(&mut self, dots: u8) -> String;
    /// The key codes a list takes from the firmware, and whether the keys it leaves unhandled.
    fn keys(&mut self, screen: ScreenId, codes: &[u32], unhandled: bool) -> Result<()>;
    fn toast(&mut self, n: &Notice) -> Result<()>;
    /// Move focus to another menu activity (another app).
    fn focus(&mut self, activity: i32) -> Result<bool>;
    /// Whether the app is in the foreground.
    fn foreground(&self) -> bool;
    fn home(&mut self) -> Result<()>;
    /// A firmware message id in the device's language, or `id` itself when there is none.
    fn translate(&mut self, id: &str) -> String;

    // ---- surfaces --------------------------------------------------------------------------

    /// Make the root a surface (an app opened without widgets): `view` names what it shows.
    fn surface(&mut self, view: u64, flags: SurfaceFlags) -> Result<()>;
    /// The serial of the last frame written to the display.
    fn frame_serial(&self) -> u64;
    /// The serial of the frame shown when the input the last poll returned was pressed.
    fn input_frame(&self) -> u64;
    /// The firmware's translation revision; asking once makes a change a state change.
    fn translation_revision(&mut self) -> Result<u32>;
    /// Inputs and widget events dropped since the last call.
    fn lost(&mut self) -> u64;
    /// `text` translated as a frame shows it, with its positions.
    fn braille(&mut self, text: &str, computer: bool, cursor: usize) -> Result<Box<dyn Positions>>;
    /// Cells back-translated together.
    fn backtranslate_cells(&self, cells: &[u8], computer: bool) -> Result<String>;
    /// What the input the last poll returned means in the keymap `context`.
    fn input_command(&mut self, context: &str) -> Result<Option<String>>;
}

/// A line translated as the display shows it, with its positions (`bread_app::Braille` on the
/// reader): see [`crate::Reader::braille`].
pub trait Positions {
    /// The cells (bit 0 dot 1 ... bit 7 dot 8).
    fn cells(&self) -> &[u8];
    /// The text's length in characters: the end index.
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool { self.len() == 0 }
    /// The cell of the cursor given when it was translated.
    fn cursor_cell(&self) -> usize;
    /// The translation revision it was made with: translate again when the reader's differs.
    fn revision(&self) -> u32;
    /// The first cell of text index `index` (the end is the cell count).
    fn cell_of(&mut self, index: usize) -> Result<usize>;
    /// Where cell `cell` is in the text (a routing key: the pan plus its cell).
    fn text_of(&mut self, cell: usize) -> Result<TextAt>;
}
impl Positions for Braille {
    fn cells(&self) -> &[u8] { Braille::cells(self) }
    fn len(&self) -> usize { Braille::len(self) }
    fn cursor_cell(&self) -> usize { Braille::cursor_cell(self) }
    fn revision(&self) -> u32 { Braille::revision(self) }
    fn cell_of(&mut self, index: usize) -> Result<usize> { Braille::cell_of(self, index) }
    fn text_of(&mut self, cell: usize) -> Result<TextAt> { Braille::text_of(self, cell) }
}

impl Native for App {
    fn width(&self) -> usize { App::width(self) }
    fn rows(&mut self, screen: ScreenId, rows: &[Row]) -> Result<()> { App::rows(self, screen, rows) }
    fn label(&mut self, screen: ScreenId, index: usize, text: &str) -> Result<()> { App::label(self, screen, index, text) }
    fn insert_row(&mut self, screen: ScreenId, index: usize, id: u32, label: &str) -> Result<()> { App::insert_row(self, screen, index, Row::new(id, label)) }
    fn remove_row(&mut self, screen: ScreenId, index: usize) -> Result<()> { App::remove_row(self, screen, index) }
    fn move_row(&mut self, screen: ScreenId, from: usize, to: usize) -> Result<()> { App::move_row(self, screen, from, to) }
    fn cursor(&mut self, screen: ScreenId, index: usize) -> Result<()> { App::cursor(self, screen, index) }
    fn can_back(&mut self, screen: ScreenId, can_back: bool) -> Result<()> { App::can_back(self, screen, can_back) }
    fn add_toggle(&mut self, screen: ScreenId, id: u32, label: &str, on: bool) -> Result<()> { App::add_toggle(self, screen, id, label, text::ON, text::OFF, on) }
    fn set_toggle(&mut self, screen: ScreenId, id: u32, on: bool) -> Result<()> { App::set_toggle(self, screen, id, on) }
    fn toggle(&self, screen: ScreenId, id: u32) -> Result<bool> { App::toggle(self, screen, id) }
    fn add_text(&mut self, screen: ScreenId, id: u32, label: &str, value: &str, flags: TextFlags) -> Result<()> { App::add_text(self, screen, id, label, value, flags) }
    fn set_text(&mut self, screen: ScreenId, id: u32, value: &str) -> Result<()> { App::set_text(self, screen, id, value) }
    fn text(&self, screen: ScreenId, id: u32) -> Result<String> { App::text(self, screen, id) }
    fn add_choice(&mut self, screen: ScreenId, id: u32, label: &str, options: &[&str], selected: usize) -> Result<()> { App::add_choice(self, screen, id, label, options, selected) }
    fn set_choice(&mut self, screen: ScreenId, id: u32, index: usize) -> Result<()> { App::set_choice(self, screen, id, index) }
    fn choice(&self, screen: ScreenId, id: u32) -> Result<usize> { App::choice(self, screen, id) }
    fn add_status(&mut self, screen: ScreenId, id: u32, text: &str) -> Result<()> { App::add_status(self, screen, id, text, false) }
    fn set_status(&mut self, screen: ScreenId, id: u32, text: &str, announce: bool) -> Result<()> { App::set_status(self, screen, id, text, announce) }
    fn add_progress(&mut self, screen: ScreenId, id: u32, label: &str, step: bool) -> Result<()> {
        App::add_progress(self, screen, id, label, WaitFlags { percent: true, step })
    }
    fn update_progress(&mut self, screen: ScreenId, id: u32, done: u32, total: u32, step: Option<&str>) -> Result<()> {
        App::update_progress(self, screen, id, done, total, step)
    }
    fn push(&mut self, screen: ScreenId) -> Result<()> { App::push(self, screen, true) }
    fn push_surface(&mut self, screen: ScreenId, flags: SurfaceFlags) -> Result<()> { App::push_surface(self, screen, flags) }
    fn pop(&mut self, screen: ScreenId) -> Result<()> { App::pop(self, screen) }
    fn present(&mut self, frame: &Frame) -> Result<Presented> { App::present(self, frame) }
    fn ask(&mut self, screen: ScreenId, question: &str) -> Result<()> { App::ask(self, screen, question, text::YES, text::NO, 0) }
    fn ask_choice(&mut self, screen: ScreenId, options: &[&str], initial: usize) -> Result<()> {
        let rows: Vec<Row> = options.iter().enumerate().map(|(i, o)| Row::new(i as u32, *o)).collect();
        App::ask_choice(self, screen, &rows, initial)
    }
    fn value(&mut self, screen: ScreenId, label: &str, initial: &str) -> Result<()> { App::value(self, screen, label, initial, text::OK, text::CANCEL, TextFlags::default()) }
    fn value_text(&self, screen: ScreenId) -> Result<String> { App::value_text(self, screen) }
    fn editor(&mut self, screen: ScreenId, label: &str, initial: &str) -> Result<()> { App::editor(self, screen, label, initial) }
    fn editor_text(&self, screen: ScreenId) -> Result<String> { App::editor_text(self, screen) }
    fn form(&mut self, screen: ScreenId, title: &str) -> Result<()> { App::form(self, screen, title, text::OK, text::CANCEL) }
    fn form_with(&mut self, screen: ScreenId, title: &str, confirm: &str, cancel: &str) -> Result<()> { App::form(self, screen, title, confirm, cancel) }
    fn document(&mut self, screen: ScreenId, text: &str) -> Result<()> { App::document(self, screen, text) }
    fn pick_file(&mut self, screen: ScreenId, pick: &Pick) -> Result<()> { App::pick_file(self, screen, pick) }
    fn picked(&self, screen: ScreenId) -> Result<Picked> { App::picked(self, screen) }
    fn file_change(&self, screen: ScreenId) -> Result<Option<FileChange>> { App::file_change(self, screen) }
    fn message(&mut self, screen: ScreenId, text: &str, timeout: Option<Duration>) -> Result<()> { App::message(self, screen, text, timeout, 0) }
    fn wait(&mut self, screen: ScreenId, message: &str, flags: WaitFlags) -> Result<()> { App::wait(self, screen, message, flags) }
    fn set_wait(&mut self, screen: ScreenId, message: &str) -> Result<()> { App::set_wait(self, screen, message) }
    fn progress(&mut self, screen: ScreenId, done: u32, total: u32) -> Result<()> { App::progress(self, screen, done, total) }
    fn speak(&mut self, text: &str) -> Result<bool> { App::speak(self, text) }
    fn speak_after(&mut self, text: &str) -> Result<bool> { App::speak_after(self, text) }
    fn feedback(&mut self, feedback: i32) -> Result<bool> { App::feedback(self, feedback) }
    fn keys(&mut self, screen: ScreenId, codes: &[u32], unhandled: bool) -> Result<()> { App::keys(self, screen, codes, unhandled) }
    fn backtranslate(&mut self, dots: u8) -> String { App::backtranslate(self, dots).unwrap_or_default() }
    fn system(&mut self, kind: SystemKind, n: &Notice) -> Result<u32> {
        let mut dialog = System::new(kind, n.text.as_str());
        dialog.answers = n.answers.as_ref().map(|(a, b)| (a.into(), b.into()));
        dialog.details = n.details.as_ref().map(|(a, b)| (a.into(), b.into()));
        dialog.feedback = n.sound.code();
        (dialog.flush, dialog.log, dialog.forced) = (n.flush, n.log, n.forced);
        App::system(self, &dialog)
    }
    fn system_close(&mut self, id: u32) -> Result<()> { App::system_close(self, id) }
    fn toast(&mut self, n: &Notice) -> Result<()> { App::toast(self, &n.text, n.sound.code(), n.flush, n.log) }
    fn focus(&mut self, activity: i32) -> Result<bool> { App::focus(self, activity) }
    fn foreground(&self) -> bool { App::state(self).map(|s| s.focused).unwrap_or(false) }
    fn home(&mut self) -> Result<()> { App::home(self) }
    fn translate(&mut self, id: &str) -> String {
        std::ffi::CString::new(id).ok().and_then(|c| App::translate(self, &c, false).ok()).unwrap_or_else(|| id.to_string())
    }
    fn surface(&mut self, view: u64, flags: SurfaceFlags) -> Result<()> { App::surface(self, view, flags) }
    fn frame_serial(&self) -> u64 { App::frame_serial(self) }
    fn input_frame(&self) -> u64 { App::input_frame(self) }
    fn translation_revision(&mut self) -> Result<u32> { App::translation_revision(self) }
    fn lost(&mut self) -> u64 { App::lost(self) }
    fn braille(&mut self, text: &str, computer: bool, cursor: usize) -> Result<Box<dyn Positions>> {
        Ok(Box::new(Braille::new(self, text, computer, cursor)?))
    }
    fn backtranslate_cells(&self, cells: &[u8], computer: bool) -> Result<String> { App::backtranslate_cells(self, cells, computer) }
    fn input_command(&mut self, context: &str) -> Result<Option<String>> { App::input_command(self, context) }
}
