//! Screens for Bread apps on HumanWare braille readers, in the reader's own widgets.
//!
//! An app is a stack of [`Screen`]s over its state `A`. A screen says what it shows ([`View`]):
//! a list of [`Item`]s — action rows, check boxes, text fields, choices — or a surface it draws.
//! After everything that happens, the top screen's view is read again and the reader's widgets are
//! brought in line with it, with as few changes as keep the reader's place (see [`Ui`]).
//! Callbacks act through [`Ctx`]: push and close screens, put the row in hand, speak, and open the
//! firmware's dialogs — questions, choices, lines of text, forms, menus, documents, messages and
//! wait screens — and pick files with the stock editors' file picker ([`Picker`]). A [`LiveForm`] is a form whose fields the app keeps
//! while it is open. The menu key offers the row in hand's actions,
//! then the screen's; an action can also be on a [`Key`].
//!
//! ```no_run
//! use bread_ui::{run, Item, ListScreen};
//! # fn main() -> bread_app::Result<()> {
//! # let app: bread_app::App = unimplemented!();
//! struct Notes { notes: Vec<String> }
//! let screen = ListScreen::new("no notes", |n: &Notes| {
//!     n.notes.iter().enumerate().map(|(i, text)| Item::new(i.to_string(), text.as_str())
//!         .action("delete", move |n: &mut Notes, _| { n.notes.remove(i); })).collect()
//! }).action("new note", |_, ui| ui.ask_line("note", "", false, |n: &mut Notes, _, text| {
//!     if let Some(text) = text { n.notes.push(text); }
//! }));
//! run(app, Notes { notes: Vec::new() }, screen)
//! # }
//! ```

mod item;
mod key;
mod native;
mod picker;
mod run;
mod ui;

pub use item::{Action, Feedback, Field, Fold, FormChange, FormValues, Notice, Item, Kind, MenuItem, Run, Surface, View, With};
pub use key::Key;
pub use native::{Native, Positions};
pub use picker::Picker;
pub use run::run;
pub use ui::{Ctx, Drawn, FormKey, ListScreen, LiveForm, Once, Reader, Screen, ScreenKey, Sender, SystemKey, Timer, Ui, Wait};

#[cfg(test)]
mod tests;
