//! What screens are made of: rows, actions, menus and form fields.
use crate::{Ctx, Key};
use bread_app::{SurfaceFlags, TextFlags};
use std::collections::HashMap;
use std::rc::Rc;

/// What a row, action or menu item does when chosen.
pub type Run<A> = Rc<dyn Fn(&mut A, &mut Ctx<A>)>;
/// What a widget row tells the app: the new state, text or index.
pub type With<A, T> = Rc<dyn Fn(&mut A, &mut Ctx<A>, T)>;

/// Something the menu key offers, for the row in hand or for the screen, and the key that runs it
/// too, if any. One with no name is only on its key.
pub struct Action<A> { pub name: String, pub run: Run<A>, pub key: Option<Key> }
impl<A> Action<A> {
    pub fn new(name: impl Into<String>, run: impl Fn(&mut A, &mut Ctx<A>) + 'static) -> Self {
        Action { name: name.into(), run: Rc::new(run), key: None }
    }
    /// Also run by `key`.
    pub fn on(mut self, key: Key) -> Self { self.key = Some(key); self }
}
impl<A> Clone for Action<A> { fn clone(&self) -> Self { Action { name: self.name.clone(), run: self.run.clone(), key: self.key } } }

/// What kind of native row an [`Item`] is.
pub enum Kind<A> {
    /// A row to read, which does nothing when chosen.
    Plain,
    /// An action row: Enter runs it.
    Open(Run<A>),
    /// A check box (the firmware's toggle): Enter flips it, then the app is told the new state.
    Check { checked: bool, toggle: With<A, bool> },
    /// An inline text field: Enter edits it in place, Enter again commits, then the app is told.
    Field { value: String, flags: TextFlags, commit: With<A, String> },
    /// A choice row: the firmware's own list of options; the app is told the chosen index.
    Choice { options: Vec<String>, selected: usize, chosen: With<A, usize> },
    /// A status row: its text, kept up to date in place; `announce` speaks a change while it is
    /// in hand.
    Status { announce: bool },
    /// A progress row: the text, then how far along (`done` of `total`) and what step it is on.
    Progress { done: u32, total: u32, step: Option<String> },
}

/// A row that folds ([`Item::fold`]): whether the rows under it show, and what to tell the app.
pub struct Fold<A> { pub expanded: bool, pub fold: With<A, bool> }
impl<A> Clone for Fold<A> { fn clone(&self) -> Self { Fold { expanded: self.expanded, fold: self.fold.clone() } } }

/// One row of a list screen, read again whenever the screen is.
pub struct Item<A> {
    /// What names the row across rereads, so the row in hand stays on it.
    pub key: String,
    /// What the row says, ahead of [`Item::detail`] (for a widget, its label).
    pub text: String,
    /// Said after the text, joined with a comma: its state, its count, what else it holds. A
    /// firmware message id (`Mess_Folder`) is shown in the device's language.
    pub detail: String,
    pub kind: Kind<A>,
    /// Its own actions, first on the menu key's menu while it is in hand.
    pub actions: Vec<Action<A>>,
    /// Whether the rows under it show, if it folds.
    pub fold: Option<Fold<A>>,
}

impl<A> Item<A> {
    /// A row to read.
    pub fn new(key: impl Into<String>, text: impl Into<String>) -> Self {
        Item { key: key.into(), text: text.into(), detail: String::new(), kind: Kind::Plain, actions: Vec::new(), fold: None }
    }
    pub fn detail(mut self, detail: impl Into<String>) -> Self { self.detail = detail.into(); self }
    /// Enter runs `run`.
    pub fn open(mut self, run: impl Fn(&mut A, &mut Ctx<A>) + 'static) -> Self { self.kind = Kind::Open(Rc::new(run)); self }
    /// A check box, `checked` or not; `toggle` gets the new state.
    pub fn check(mut self, checked: bool, toggle: impl Fn(&mut A, &mut Ctx<A>, bool) + 'static) -> Self {
        self.kind = Kind::Check { checked, toggle: Rc::new(toggle) }; self
    }
    /// An inline text field holding `value`; `commit` gets what was typed.
    pub fn field(mut self, value: impl Into<String>, flags: TextFlags, commit: impl Fn(&mut A, &mut Ctx<A>, String) + 'static) -> Self {
        self.kind = Kind::Field { value: value.into(), flags, commit: Rc::new(commit) }; self
    }
    /// A choice of `options`, `selected` in hand; `chosen` gets the new index.
    pub fn choice(mut self, options: Vec<String>, selected: usize, chosen: impl Fn(&mut A, &mut Ctx<A>, usize) + 'static) -> Self {
        self.kind = Kind::Choice { options, selected, chosen: Rc::new(chosen) }; self
    }
    /// A status row: the text (and detail) as it is now; with `announce`, a change is spoken
    /// while it is in hand.
    pub fn status(mut self, announce: bool) -> Self { self.kind = Kind::Status { announce }; self }
    /// A progress row, `done` of `total`, its text the label.
    pub fn progress(mut self, done: u32, total: u32) -> Self { self.kind = Kind::Progress { done, total, step: None }; self }
    /// What step a progress row is on, said after it.
    pub fn step(mut self, step: impl Into<String>) -> Self {
        if let Kind::Progress { step: s, .. } = &mut self.kind { *s = Some(step.into()); }
        self
    }
    /// A row that folds, `expanded` or not: `fold` gets the new state, and the app gives the rows
    /// under it or not. Show and hide are first on the menu key's menu, and on the screen's fold
    /// keys ([`crate::ListScreen::fold_keys`]); Enter folds too, unless the row does something else
    /// on Enter ([`Item::open`], or a widget). The firmware has no words for the state: say it in
    /// [`Item::detail`] if the rows under it do not.
    pub fn fold(mut self, expanded: bool, fold: impl Fn(&mut A, &mut Ctx<A>, bool) + 'static) -> Self {
        self.fold = Some(Fold { expanded, fold: Rc::new(fold) }); self
    }
    /// An action for the menu key while this row is in hand.
    pub fn action(mut self, name: impl Into<String>, run: impl Fn(&mut A, &mut Ctx<A>) + 'static) -> Self {
        self.actions.push(Action::new(name, run)); self
    }
    /// An action on the menu key's menu and on `key`, while the row is in hand.
    pub fn action_on(mut self, key: Key, name: impl Into<String>, run: impl Fn(&mut A, &mut Ctx<A>) + 'static) -> Self {
        self.actions.push(Action::new(name, run).on(key)); self
    }
    /// What `key` does while the row is in hand, with no place on the menu.
    pub fn hotkey(mut self, key: Key, run: impl Fn(&mut A, &mut Ctx<A>) + 'static) -> Self {
        self.actions.push(Action::new("", run).on(key)); self
    }
    /// The row's text, then its detail (untranslated).
    pub fn line(&self) -> String {
        if self.detail.is_empty() { self.text.clone() } else { format!("{}, {}", self.text, self.detail) }
    }
}

/// A surface the app draws itself, as a [`crate::Screen`] shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Surface {
    pub text: String,
    /// Spoken when it changes; `None` speaks the text.
    pub speech: Option<String>,
    pub computer: bool,
    pub pan: usize,
    pub cursor: Option<usize>,
    /// One byte per display cell, added after translation (see `bread_app::Frame`).
    pub dots: Option<Vec<u8>>,
    /// How the surface takes keys. Exit is always the screen's [`crate::Screen::back`].
    pub flags: SurfaceFlags,
}

/// A sound the firmware plays, with a toast ([`Ctx::toast`]), a system dialog, or alone
/// ([`Ctx::sound`]), as its own messages do. The NLS eReader's firmware plays none of its tones,
/// but its notification centre does play [`Feedback::Alert`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Feedback {
    #[default]
    None,
    /// The error tone.
    Error,
    /// The tone for a key that does nothing here.
    InvalidKey,
    /// The tone for the start or end of a list or text.
    Boundary,
    /// The firmware's default tone.
    Default,
    /// The notification centre's alert, for a toast or system dialog that must be noticed (a
    /// reminder): a long beep and a long vibration on the NLS eReader 3.1, from the centre's own
    /// buzzer and vibrator, so it sounds there too. FeedbackType 16. 2.6 has the same code; its
    /// models aren't tested. Alone ([`Ctx::sound`]) it plays nothing.
    Alert,
    /// Any FeedbackType by its number, such as 3 (read as the centre's vibration and short beep;
    /// not tried on a reader).
    Code(i32),
}
impl Feedback {
    /// The firmware's FeedbackType.
    pub fn code(self) -> i32 {
        match self {
            Feedback::None => 0, Feedback::Error => 6, Feedback::InvalidKey => 8, Feedback::Boundary => 21, Feedback::Default => 22,
            Feedback::Alert => 16, Feedback::Code(code) => code,
        }
    }
}

/// What the firmware's notification centre shows ([`Ctx::toast`], [`Ctx::system_question`] and
/// the like), over whatever is current, this app's screens or another app's, so also while the
/// app is in the background. Texts may be firmware message ids, shown in the device's language.
/// A toast takes its text, sound, `log` and `flush`. A system message or question goes ahead
/// of the toasts still waiting there, as the firmware's apps' do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    /// A question's two answers, in place of the firmware's own.
    pub answers: Option<(String, String)>,
    /// A question's extra message: a row named by the first that opens the second.
    pub details: Option<(String, String)>,
    pub sound: Feedback,
    /// Kept in the centre's log.
    pub log: bool,
    /// Drops the app's dialogs and toasts still waiting at the centre.
    pub flush: bool,
    /// A question's "forced".
    pub forced: bool,
}
impl Notice {
    pub fn new(text: impl Into<String>) -> Self { Notice { text: text.into(), ..Default::default() } }
    /// A question's two answers: the first answers yes, the second no.
    pub fn answers(mut self, yes: impl Into<String>, no: impl Into<String>) -> Self { self.answers = Some((yes.into(), no.into())); self }
    /// A question's extra message, on a row named `title` before the answers.
    pub fn details(mut self, title: impl Into<String>, text: impl Into<String>) -> Self { self.details = Some((title.into(), text.into())); self }
    pub fn sound(mut self, sound: Feedback) -> Self { self.sound = sound; self }
    pub fn log(mut self) -> Self { self.log = true; self }
    pub fn flush(mut self) -> Self { self.flush = true; self }
    pub fn forced(mut self) -> Self { self.forced = true; self }
}
impl From<&str> for Notice { fn from(text: &str) -> Self { Notice::new(text) } }
impl From<String> for Notice { fn from(text: String) -> Self { Notice::new(text) } }

/// What a screen shows.
pub enum View<A> {
    /// A native list: `items`, or `empty` read as its one row when there are none.
    List { items: Vec<Item<A>>, empty: String },
    /// A surface the app draws; its keys go to [`crate::Screen::input`].
    Surface(Surface),
}

/// An item of a menu ([`Ctx::menu`]): a submenu when it has children, else one that runs.
pub struct MenuItem<A> { pub name: String, pub children: Vec<MenuItem<A>>, pub run: Option<Run<A>> }
impl<A> MenuItem<A> {
    pub fn new(name: impl Into<String>, run: impl Fn(&mut A, &mut Ctx<A>) + 'static) -> Self {
        MenuItem { name: name.into(), children: Vec::new(), run: Some(Rc::new(run)) }
    }
    pub fn submenu(name: impl Into<String>, children: Vec<MenuItem<A>>) -> Self {
        MenuItem { name: name.into(), children, run: None }
    }
}
impl<A> Clone for MenuItem<A> {
    fn clone(&self) -> Self { MenuItem { name: self.name.clone(), children: self.children.clone(), run: self.run.clone() } }
}

/// One control of a form ([`Ctx::form`]), read back by its key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    /// A text field holding `value`.
    Line { key: String, label: String, value: String, flags: TextFlags },
    /// A choice of `options`, `selected` in hand.
    Choice { key: String, label: String, options: Vec<String>, selected: usize },
    /// A check box.
    Check { key: String, label: String, checked: bool },
    /// A line to read, which holds nothing.
    Text { key: String, value: String },
    /// A row Enter presses, without closing the form (bread-app-runtime 0.4-5): a live form hears
    /// [`FormChange::Pressed`], and can open something over the form (an editor for a long field)
    /// and come back to it as the person left it. A [`crate::Ctx::form`] has no one to tell.
    Button { key: String, label: String },
}
impl Field {
    pub fn line(key: &str, label: &str, value: &str) -> Field {
        Field::Line { key: key.into(), label: label.into(), value: value.into(), flags: TextFlags::default() }
    }
    pub fn choice(key: &str, label: &str, options: &[&str], selected: usize) -> Field {
        Field::Choice { key: key.into(), label: label.into(), options: options.iter().map(|o| o.to_string()).collect(), selected }
    }
    pub fn check(key: &str, label: &str, checked: bool) -> Field { Field::Check { key: key.into(), label: label.into(), checked } }
    pub fn text(key: &str, value: &str) -> Field { Field::Text { key: key.into(), value: value.into() } }
    pub fn button(key: &str, label: &str) -> Field { Field::Button { key: key.into(), label: label.into() } }
    pub(crate) fn key(&self) -> &str {
        match self {
            Field::Line { key, .. } | Field::Choice { key, .. } | Field::Check { key, .. } | Field::Text { key, .. }
            | Field::Button { key, .. } => key,
        }
    }
}

/// What the person did on a live form ([`crate::LiveForm`]), by the field's key. The reader already
/// shows it; the app's next fields decide what stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormChange {
    /// A line confirmed with Enter: its text.
    Line { key: String, value: String },
    /// An option chosen: its index.
    Choice { key: String, index: usize },
    /// A check box flipped: whether it is checked now.
    Check { key: String, checked: bool },
    /// The field in hand changed, to the one with this key.
    Focus { key: String },
    /// A [`Field::Button`] pressed; the form stays open.
    Pressed { key: String },
}

/// What a form held when it was confirmed, by each field's key. A key the form had no such field
/// of panics, so a misspelt key is found at once rather than read as empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormValues {
    pub(crate) texts: HashMap<String, String>,
    pub(crate) choices: HashMap<String, usize>,
    pub(crate) checks: HashMap<String, bool>,
}
impl FormValues {
    pub fn text(&self, key: &str) -> &str {
        self.texts.get(key).unwrap_or_else(|| panic!("the form has no line called {key:?}"))
    }
    pub fn choice(&self, key: &str) -> usize {
        *self.choices.get(key).unwrap_or_else(|| panic!("the form has no choice called {key:?}"))
    }
    pub fn checked(&self, key: &str) -> bool {
        *self.checks.get(key).unwrap_or_else(|| panic!("the form has no check called {key:?}"))
    }
}
