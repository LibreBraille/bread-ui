//! The screen stack: what each screen shows, kept in sync with the reader's widgets.
use crate::item::{Action, Feedback, Field, Fold, FormChange, FormValues, Item, Kind, MenuItem, Notice, Surface, View};
use crate::key::Key;
use crate::native::{Native, Positions};
use crate::picker::Picker;
use bread_app::{Command, Error, Event, Frame, Input, Picked, Result, Row, ScreenId, SystemKind, WaitFlags, ROOT};
use std::any::Any;
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One screen of the stack: a native list, or a surface the app draws. Screens see the app's
/// state `A` and act on the stack through [`Ctx`].
pub trait Screen<A> {
    /// What the screen shows, read again after everything that happens while it is on top.
    fn view(&mut self, app: &A) -> View<A>;
    /// The screen's own actions, after the row in hand's on the menu key's menu.
    fn actions(&self, _app: &A) -> Vec<Action<A>> { Vec::new() }
    /// Exit, unless the screen deals with it (true); false closes it. On the bottom screen
    /// closing goes to the device's home screen.
    fn back(&mut self, _app: &mut A, _ui: &mut Ctx<A>) -> bool { false }
    /// The screen came to the top: pushed, or what was over it closed.
    fn on_top(&mut self, _app: &mut A, _ui: &mut Ctx<A>) {}
    /// The screen left the stack.
    fn closed(&mut self, _app: &mut A, _ui: &mut Ctx<A>) {}
    /// Whether the screen still stands: one that does not is closed.
    fn stands(&self, _app: &A) -> bool { true }
    /// A surface's key (its Exit goes to [`Screen::back`]). `reader` translates and measures
    /// braille now, as an editor needs to move its cursor or follow a routing key. A routing key
    /// pressed on a frame older than the one last drawn never arrives: it named a cell of
    /// something no longer shown.
    fn input(&mut self, _app: &mut A, _ui: &mut Ctx<A>, _reader: &mut Reader, _input: Input) {}
    /// A surface's drawing, made with `reader` (to lay out cells from [`Reader::braille`]), in
    /// place of the one its view gives; `None` keeps the view's. Drawn after everything that
    /// happens while it is on top, a state change included: a change of the user's braille
    /// table or grade is one, so compare [`Reader::translation_revision`] with what was translated.
    fn draw(&mut self, _app: &A, _reader: &mut Reader) -> Option<Surface> { None }
    /// Whether what a list shows has arrived: until it has, the list reads "loading" (the
    /// firmware's word) rather than that it is empty.
    fn loaded(&self, _app: &A) -> bool { true }
    /// The screen's own menu tree for the menu key, in place of the row in hand's actions and
    /// the screen's: submenus open their own level and Exit goes up one, as [`Ctx::menu`].
    /// `in_hand` is the row in hand's key.
    fn menu(&self, _app: &A, _in_hand: Option<&str>) -> Option<Vec<MenuItem<A>>> { None }
    /// The row in hand changed, to the row with `key` (`None`: the list is empty): the person
    /// moved, type-ahead found a row, or a rebuild moved it. A move the app made itself with
    /// [`Ctx::land`] isn't reported.
    fn moved(&mut self, _app: &mut A, _ui: &mut Ctx<A>, _key: Option<&str>) {}
    /// The app came to the foreground (true) or left it. Every screen is told, bottom first.
    fn foreground(&mut self, _app: &mut A, _ui: &mut Ctx<A>, _foreground: bool) {}
    /// How long a list waits for the next letter typed to find a row: typing "bl" goes to the
    /// first row starting "bl", and one letter again and again goes through the rows starting with
    /// it. `None` leaves letters to the firmware, which goes by the first letter only.
    fn type_ahead(&self, _app: &A) -> Option<Duration> { Some(TYPE_AHEAD) }
    /// Keys that show and hide the rows under a folding row in hand ([`Item::fold`]); the same key
    /// twice shows or hides by turns.
    fn fold_keys(&self, _app: &A) -> Option<(Key, Key)> { None }
    /// Whether a list takes the keys the firmware leaves unhandled, for [`Screen::key`].
    fn other_keys(&self, _app: &A) -> bool { false }
    /// A key no action of the row in hand or of the screen has: true if the screen used it, else
    /// the firmware's invalid-key sound plays.
    fn key(&mut self, _app: &mut A, _ui: &mut Ctx<A>, _key: Key) -> bool { false }
}

/// A list screen from a function of the app's state.
type Items<A> = Box<dyn Fn(&A) -> Vec<Item<A>>>;
type Hook<A, T> = Box<dyn FnMut(&mut A, &mut Ctx<A>, T)>;
type Test<A> = Box<dyn Fn(&A) -> bool>;
type OnKey<A> = Box<dyn FnMut(&mut A, &mut Ctx<A>, Key) -> bool>;
type OnMove<A> = Box<dyn FnMut(&mut A, &mut Ctx<A>, Option<&str>)>;
pub struct ListScreen<A> {
    items: Items<A>,
    empty: String,
    actions: Vec<Action<A>>,
    loaded: Option<Test<A>>,
    on_top: Option<Hook<A, ()>>,
    foreground: Option<Hook<A, bool>>,
    on_key: Option<OnKey<A>>,
    on_move: Option<OnMove<A>>,
    type_ahead: Option<Duration>,
    fold_keys: Option<(Key, Key)>,
}
impl<A> ListScreen<A> {
    /// `items` is read again whenever the screen is; `empty` is read when it gives none.
    pub fn new(empty: impl Into<String>, items: impl Fn(&A) -> Vec<Item<A>> + 'static) -> Self {
        ListScreen { items: Box::new(items), empty: empty.into(), actions: Vec::new(), loaded: None, on_top: None, foreground: None, on_key: None,
                     on_move: None, type_ahead: Some(TYPE_AHEAD), fold_keys: None }
    }
    pub fn action(mut self, name: impl Into<String>, run: impl Fn(&mut A, &mut Ctx<A>) + 'static) -> Self {
        self.actions.push(Action::new(name, run)); self
    }
    /// An action on the menu key's menu and on `key`.
    pub fn action_on(mut self, key: Key, name: impl Into<String>, run: impl Fn(&mut A, &mut Ctx<A>) + 'static) -> Self {
        self.actions.push(Action::new(name, run).on(key)); self
    }
    /// What `key` does on this screen, with no place on the menu.
    pub fn hotkey(mut self, key: Key, run: impl Fn(&mut A, &mut Ctx<A>) + 'static) -> Self {
        self.actions.push(Action::new("", run).on(key)); self
    }
    /// How long to wait for the next letter typed ([`Screen::type_ahead`]; one second by default),
    /// or `None` for the firmware's first-letter navigation.
    pub fn type_ahead(mut self, wait: Option<Duration>) -> Self { self.type_ahead = wait; self }
    /// Keys that show and hide a folding row's rows ([`Screen::fold_keys`]).
    pub fn fold_keys(mut self, show: Key, hide: Key) -> Self { self.fold_keys = Some((show, hide)); self }
    /// The keys the firmware leaves unhandled ([`Screen::other_keys`]): `run` says whether it used
    /// the key.
    pub fn on_key(mut self, run: impl FnMut(&mut A, &mut Ctx<A>, Key) -> bool + 'static) -> Self { self.on_key = Some(Box::new(run)); self }
    /// Run when the row in hand changes ([`Screen::moved`]).
    pub fn on_move(mut self, run: impl FnMut(&mut A, &mut Ctx<A>, Option<&str>) + 'static) -> Self { self.on_move = Some(Box::new(run)); self }
    /// Whether its rows have arrived ([`Screen::loaded`]).
    pub fn loaded(mut self, loaded: impl Fn(&A) -> bool + 'static) -> Self { self.loaded = Some(Box::new(loaded)); self }
    /// Run when it comes to the top ([`Screen::on_top`]).
    pub fn on_top(mut self, run: impl FnMut(&mut A, &mut Ctx<A>) + 'static) -> Self {
        let mut run = run;
        self.on_top = Some(Box::new(move |app, ui, ()| run(app, ui))); self
    }
    /// Run when the app comes to the foreground or leaves it ([`Screen::foreground`]).
    pub fn foreground(mut self, run: impl FnMut(&mut A, &mut Ctx<A>, bool) + 'static) -> Self { self.foreground = Some(Box::new(run)); self }
}
impl<A> Screen<A> for ListScreen<A> {
    fn view(&mut self, app: &A) -> View<A> { View::List { items: (self.items)(app), empty: self.empty.clone() } }
    fn actions(&self, _app: &A) -> Vec<Action<A>> { self.actions.clone() }
    fn loaded(&self, app: &A) -> bool { self.loaded.as_ref().is_none_or(|l| l(app)) }
    fn on_top(&mut self, app: &mut A, ui: &mut Ctx<A>) { if let Some(run) = &mut self.on_top { run(app, ui, ()); } }
    fn foreground(&mut self, app: &mut A, ui: &mut Ctx<A>, on: bool) { if let Some(run) = &mut self.foreground { run(app, ui, on); } }
    fn other_keys(&self, _app: &A) -> bool { self.on_key.is_some() }
    fn type_ahead(&self, _app: &A) -> Option<Duration> { self.type_ahead }
    fn fold_keys(&self, _app: &A) -> Option<(Key, Key)> { self.fold_keys }
    fn key(&mut self, app: &mut A, ui: &mut Ctx<A>, key: Key) -> bool { self.on_key.as_mut().is_some_and(|run| run(app, ui, key)) }
    fn moved(&mut self, app: &mut A, ui: &mut Ctx<A>, key: Option<&str>) { if let Some(run) = &mut self.on_move { run(app, ui, key); } }
}

/// A form whose fields the app keeps while it is open ([`Ctx::live_form`]): the firmware's own
/// form, worked by the person as any, with what they do told as it happens ([`FormChange`]).
/// `fields` is read again after everything that happens while it is open, and the reader is
/// brought in line with it on the same form: values set (a line being typed in keeps what was
/// typed), fields removed, added and moved, the reader staying on its field. A value the app does
/// not take (its fields still hold the old one) is put back, and a
/// refusal is a [`Field::Text`] line, so it stays on the form. The confirm row and the cancel row
/// (or Exit) close it, as the firmware does: the app opens another to go on asking. A
/// [`Field::Button`] does not: it is pressed ([`FormChange::Pressed`]) and the form stays.
pub struct LiveForm<A> {
    title: String,
    buttons: Option<(String, String)>,
    fields: Fields<A>,
    changed: Option<Hook<A, FormChange>>,
    confirmed: Option<Once<A, ()>>,
    cancelled: Option<Once<A, ()>>,
    stands: Option<Test<A>>,
    actions: Option<FieldActions<A>>,
    focus: Option<String>,
}
type FieldActions<A> = Box<dyn Fn(&A, &str) -> Vec<Action<A>>>;
type Fields<A> = Box<dyn Fn(&A) -> Vec<Field>>;
/// A live form's fields as shown, each with its widget id, and the key of the field in hand.
type Opened = (Vec<(Field, u32)>, Option<String>);
impl<A> LiveForm<A> {
    /// `title` is the form's silent name; `fields` its fields now.
    pub fn new(title: impl Into<String>, fields: impl Fn(&A) -> Vec<Field> + 'static) -> Self {
        LiveForm { title: title.into(), buttons: None, fields: Box::new(fields), changed: None, confirmed: None, cancelled: None,
                   stands: None, actions: None, focus: None }
    }
    /// What its confirm and cancel rows say (the firmware's OK and Cancel by default).
    pub fn buttons(mut self, confirm: impl Into<String>, cancel: impl Into<String>) -> Self {
        self.buttons = Some((confirm.into(), cancel.into())); self
    }
    /// Told what the person does, as it happens.
    pub fn on_change(mut self, run: impl FnMut(&mut A, &mut Ctx<A>, FormChange) + 'static) -> Self { self.changed = Some(Box::new(run)); self }
    /// The confirm row: the form closes.
    pub fn on_confirm(mut self, run: impl FnOnce(&mut A, &mut Ctx<A>) + 'static) -> Self {
        self.confirmed = Some(Box::new(move |app, ui, ()| run(app, ui))); self
    }
    /// The cancel row or Exit, or the screen under it closing: the form closes. Values the person
    /// changed were told as they changed, and are the app's to undo.
    pub fn on_cancel(mut self, run: impl FnOnce(&mut A, &mut Ctx<A>) + 'static) -> Self {
        self.cancelled = Some(Box::new(move |app, ui, ()| run(app, ui))); self
    }
    /// Whether it still stands: one that does not is closed, and told nothing.
    pub fn stands(mut self, stands: impl Fn(&A) -> bool + 'static) -> Self { self.stands = Some(Box::new(stands)); self }
    /// The actions of the field with a key, on the menu key's menu (bread-app-runtime 0.3-7 reports
    /// the menu key on a form).
    pub fn actions(mut self, actions: impl Fn(&A, &str) -> Vec<Action<A>> + 'static) -> Self { self.actions = Some(Box::new(actions)); self }
    /// Open on the field with `key` instead of the first. A form opening on a line starts editing
    /// it, as the firmware's forms do.
    pub fn focus(mut self, key: impl Into<String>) -> Self { self.focus = Some(key.into()); self }
}

/// A live form, as [`Ctx::live_form`] returns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FormKey(u64);

/// A screen on the stack, as [`Ctx::push`] returns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ScreenKey(u64);

/// A surface's frame as it went on the display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// Translated cells in the whole text, for panning.
    pub extent: usize,
    /// Text cells visible in the frame: a routing key beyond them is on blank cells.
    pub occupied: usize,
    /// The frame's serial: routing keys pressed on another frame are dropped.
    pub frame: u64,
}

/// What a surface asks of the reader while it handles a key or draws ([`Screen::input`],
/// [`Screen::draw`]): translating and measuring braille now, rather than after the callback as
/// [`Ctx`] does what it is asked.
pub struct Reader<'a> {
    native: &'a mut dyn Native,
    drawn: Option<Drawn>,
}
impl<'a> Reader<'a> {
    fn new(native: &'a mut dyn Native, drawn: Option<Drawn>) -> Reader<'a> { Reader { native, drawn } }
    /// The display's width in cells.
    pub fn width(&self) -> usize { self.native.width() }
    /// The screen's last frame on the display, if it has been drawn.
    pub fn drawn(&self) -> Option<Drawn> { self.drawn }
    /// `text` translated as a frame shows it (with the table the firmware uses for the display, or
    /// computer braille), with the cell each character starts and the characters each cell
    /// belongs to. Draw its cells as a frame with empty text and them as its dots, and the display
    /// is exactly them. `cursor` is a text index.
    pub fn braille(&mut self, text: &str, computer: bool, cursor: usize) -> Result<Box<dyn Positions>> {
        self.native.braille(text, computer, cursor)
    }
    /// Cells typed on a surface with `raw_cells`, translated together, so a capital or number
    /// sign or a contraction means what it does with what follows it.
    pub fn backtranslate_cells(&self, cells: &[u8], computer: bool) -> Result<String> { self.native.backtranslate_cells(cells, computer) }
    /// What the key just handled means in the firmware's keymap `context` ("EditPrompt"...): the
    /// name of its command, as an editor names its editing keys with `edit_keys`.
    pub fn input_command(&mut self, context: &str) -> Result<Option<String>> { self.native.input_command(context) }
    /// The firmware's translation revision: it changes with the braille table, grade or language.
    pub fn translation_revision(&mut self) -> Result<u32> { self.native.translation_revision() }
    /// Inputs dropped since the last call: keys typed during a screen change, or past a full
    /// queue (bread-ui's surfaces recover from one, as a state change).
    pub fn lost(&mut self) -> u64 { self.native.lost() }
    /// A firmware message id in the device's language.
    pub fn translate(&mut self, id: &str) -> String { self.native.translate(id) }
}
#[cfg(test)]
impl ScreenKey { pub(crate) fn first() -> ScreenKey { ScreenKey(1) } }
/// A wait screen from [`Ctx::wait`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Wait(ScreenId);

/// A one-shot answer: a dialog's, or a cancellation's (`T` = `()`).
pub type Once<A, T> = Box<dyn FnOnce(&mut A, &mut Ctx<A>, T)>;

/// A system dialog asked for ([`Ctx::system_question`] and the like).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SystemKey(u64);


type Message<A> = Box<dyn FnOnce(&mut A, &mut Ctx<A>) + Send>;
type Finished<A> = Box<dyn FnOnce(&mut A, &mut Ctx<A>, Box<dyn Any + Send>)>;
enum Mail<A> { Run(Message<A>), Done(u64, Box<dyn Any + Send>) }
struct Inbox<A> { mail: Mutex<VecDeque<Mail<A>>>, wake: Mutex<Option<UnixStream>>, next_task: AtomicU64 }

/// Reaches the screens from another thread: what is sent runs on the app's thread, with the
/// app's state and a [`Ctx`], and the screens are brought in line after it. Sending after the
/// app has stopped does nothing.
pub struct Sender<A> { inbox: Arc<Inbox<A>> }
impl<A> Clone for Sender<A> { fn clone(&self) -> Self { Sender { inbox: self.inbox.clone() } } }
impl<A> Sender<A> {
    fn new() -> Self { Sender { inbox: Arc::new(Inbox { mail: Mutex::new(VecDeque::new()), wake: Mutex::new(None), next_task: AtomicU64::new(0) }) } }
    /// Run `run` on the app's thread.
    pub fn send(&self, run: impl FnOnce(&mut A, &mut Ctx<A>) + Send + 'static) { self.post(Mail::Run(Box::new(run))); }
    fn post(&self, mail: Mail<A>) {
        self.inbox.mail.lock().unwrap_or_else(|e| e.into_inner()).push_back(mail);
        // A full socket already holds a wake-up: losing this byte loses nothing.
        if let Some(wake) = self.inbox.wake.lock().unwrap_or_else(|e| e.into_inner()).as_ref() { let _ = (&*wake).write(&[1]); }
    }
    fn take(&self) -> VecDeque<Mail<A>> { std::mem::take(&mut *self.inbox.mail.lock().unwrap_or_else(|e| e.into_inner())) }
}

enum Op<A> {
    Push(ScreenKey, Box<dyn Screen<A>>),
    Insert(ScreenKey, Box<dyn Screen<A>>, ScreenKey),
    Replace(ScreenKey, ScreenKey, Box<dyn Screen<A>>),
    Toast(Notice),
    System(u64, SystemKind, Notice, Option<Once<A, Option<bool>>>),
    CloseSystem(u64),
    Focus(i32),
    Spawn(u64, Finished<A>),
    Close(Option<ScreenKey>),
    Land(String),
    Say(String),
    SayAfter(String),
    Sound(Feedback),
    Confirm(ScreenId, String, Once<A, bool>),
    Choose(ScreenId, Vec<String>, usize, Once<A, Option<usize>>),
    Line(ScreenId, String, String, bool, Once<A, Option<String>>),
    Pick(ScreenId, Picker<A>, Once<A, Picked>),
    Form(ScreenId, String, Vec<Field>, Once<A, Option<FormValues>>),
    LiveForm(FormKey, ScreenId, LiveForm<A>),
    CloseForm(FormKey),
    Menu(ScreenId, Vec<MenuItem<A>>, Option<Once<A, ()>>),
    Document(ScreenId, String),
    Message(ScreenId, String, Option<Duration>),
    Wait(ScreenId, String, WaitFlags, Option<Once<A, ()>>),
    SetWait(ScreenId, String),
    Progress(ScreenId, u32, u32),
    EndWait(ScreenId),
    After(Duration, Timer<A>),
    Home,
    Quit,
}

/// How a callback acts on the screens. What it asks is done once the callback returns, in order.
pub struct Ctx<A> {
    ops: Vec<Op<A>>,
    this: Option<ScreenKey>,
    next_screen: u32,
    next_key: u64,
    sender: Sender<A>,
    foreground: bool,
}
impl<A> Ctx<A> {
    fn screen_id(&mut self) -> ScreenId { self.next_screen += 1; ScreenId(self.next_screen) }
    /// The screen whose callback this is, if any.
    pub fn this(&self) -> Option<ScreenKey> { self.this }
    fn key(&mut self) -> ScreenKey { self.next_key += 1; ScreenKey(self.next_key) }
    /// Show `screen` over the top one.
    pub fn push(&mut self, screen: impl Screen<A> + 'static) -> ScreenKey {
        let key = self.key();
        self.ops.push(Op::Push(key, Box::new(screen)));
        key
    }
    /// Put `screen` just over `above`, wherever that is: Exit from it goes to `above`. A dialog
    /// open over the screens it lifts is closed.
    pub fn insert(&mut self, screen: impl Screen<A> + 'static, above: ScreenKey) -> ScreenKey {
        let key = self.key();
        self.ops.push(Op::Insert(key, Box::new(screen), above));
        key
    }
    /// Put `screen` where `old` is, closing `old` (the screens over it stay). The bottom screen
    /// is replaced in place, by one of the same kind (a list for a list).
    pub fn replace(&mut self, old: ScreenKey, screen: impl Screen<A> + 'static) -> ScreenKey {
        let key = self.key();
        self.ops.push(Op::Replace(old, key, Box::new(screen)));
        key
    }
    /// Close this callback's screen (the top one outside a screen), and every screen over it.
    pub fn close(&mut self) { self.ops.push(Op::Close(self.this)); }
    pub fn close_screen(&mut self, screen: ScreenKey) { self.ops.push(Op::Close(Some(screen))); }
    /// Put the top list's row in hand on the row with `key`.
    pub fn land(&mut self, key: impl Into<String>) { self.ops.push(Op::Land(key.into())); }
    /// Speak now, interrupting other speech.
    pub fn say(&mut self, text: impl Into<String>) { self.ops.push(Op::Say(text.into())); }
    /// Speak once the screens are brought up to date, after what they say (the row now in hand)
    /// rather than interrupting it: "deleted" after the row that took the deleted one's place.
    /// Moving to another row still cuts it off.
    pub fn say_after(&mut self, text: impl Into<String>) { self.ops.push(Op::SayAfter(text.into())); }
    /// A firmware sound now, such as [`Feedback::Error`] for something that cannot be done.
    /// The NLS eReader's firmware plays none.
    pub fn sound(&mut self, feedback: Feedback) { self.ops.push(Op::Sound(feedback)); }
    /// A toast from the firmware's notification centre, over whatever is current, also while
    /// the app is in the background: `ctx.toast("Saved")`, or a [`Notice`] with a sound, `log`
    /// or `flush`. It shows for as long as the user's toast display time (a System Settings
    /// setting).
    pub fn toast(&mut self, notice: impl Into<Notice>) { self.ops.push(Op::Toast(notice.into())); }
    /// A message from the notification centre ([`Notice`]), over whatever is current, also while
    /// the app is in the background. Unlike a toast it takes the user's keys until they dismiss
    /// it. Its key closes it ([`Ctx::close_system`]).
    pub fn system_message(&mut self, notice: impl Into<Notice>) -> SystemKey {
        self.system(SystemKind::Message, notice.into(), None)
    }
    /// A question from the notification centre, with the firmware's answers or the notice's own
    /// ([`Notice::answers`]): `done` gets true for the first, false for the second (or when it was
    /// closed), `None` if the centre refused it.
    pub fn system_question(&mut self, notice: impl Into<Notice>, done: impl FnOnce(&mut A, &mut Ctx<A>, Option<bool>) + 'static) -> SystemKey {
        self.system(SystemKind::Question, notice.into(), Some(Box::new(done)))
    }
    /// Close a system dialog that is showing: a question then answers false. One still waiting
    /// behind another shows in its turn.
    pub fn close_system(&mut self, key: SystemKey) { self.ops.push(Op::CloseSystem(key.0)); }
    fn system(&mut self, kind: SystemKind, notice: Notice, done: Option<Once<A, Option<bool>>>) -> SystemKey {
        self.next_key += 1;
        self.ops.push(Op::System(self.next_key, kind, notice, done));
        SystemKey(self.next_key)
    }
    /// Move focus to another menu activity, such as another app.
    pub fn focus(&mut self, activity: i32) { self.ops.push(Op::Focus(activity)); }
    /// Whether the app is in the foreground (see [`Screen::foreground`]).
    pub fn foreground(&self) -> bool { self.foreground }
    /// A [`Sender`] for other threads.
    pub fn sender(&self) -> Sender<A> { self.sender.clone() }
    /// Run `work` on a thread of its own, then `done` with what it gives, on the app's thread.
    /// Progress on the way goes through a [`Sender`].
    pub fn spawn<T: Send + 'static>(&mut self, work: impl FnOnce() -> T + Send + 'static,
                                    done: impl FnOnce(&mut A, &mut Ctx<A>, T) + 'static) where A: 'static {
        let id = self.sender.inbox.next_task.fetch_add(1, Ordering::Relaxed);
        self.ops.push(Op::Spawn(id, Box::new(move |app, ui, value| {
            done(app, ui, *value.downcast::<T>().expect("a task's own result"))
        })));
        // Its result is read only after this callback's ops (the Spawn among them) are applied.
        let sender = self.sender.clone();
        std::thread::spawn(move || { let value = work(); sender.post(Mail::Done(id, Box::new(value))); });
    }
    /// A yes/no question: `answered` gets true for yes, false for no or Exit.
    pub fn confirm(&mut self, question: impl Into<String>, answered: impl FnOnce(&mut A, &mut Ctx<A>, bool) + 'static) {
        let id = self.screen_id();
        self.ops.push(Op::Confirm(id, question.into(), Box::new(answered)));
    }
    /// Choose one of `options` (`selected` in hand): `chosen` gets its index, or None for Exit.
    pub fn choose(&mut self, options: Vec<String>, selected: usize, chosen: impl FnOnce(&mut A, &mut Ctx<A>, Option<usize>) + 'static) {
        let id = self.screen_id();
        self.ops.push(Op::Choose(id, options, selected, Box::new(chosen)));
    }
    /// A line of text, edited from `initial`: `answered` gets it, or None when cancelled. With
    /// `multi_line`, the firmware's full-screen editor (Exit finishes it).
    pub fn ask_line(&mut self, prompt: impl Into<String>, initial: impl Into<String>, multi_line: bool,
                    answered: impl FnOnce(&mut A, &mut Ctx<A>, Option<String>) + 'static) {
        let id = self.screen_id();
        self.ops.push(Op::Line(id, prompt.into(), initial.into(), multi_line, Box::new(answered)));
    }
    /// A form of `fields`: `done` gets their values when it is confirmed, or None.
    pub fn form(&mut self, title: impl Into<String>, fields: Vec<Field>, done: impl FnOnce(&mut A, &mut Ctx<A>, Option<FormValues>) + 'static) {
        let id = self.screen_id();
        self.ops.push(Op::Form(id, title.into(), fields, Box::new(done)));
    }
    /// A form whose fields the app keeps while it is open ([`LiveForm`]).
    pub fn live_form(&mut self, form: LiveForm<A>) -> FormKey {
        self.next_key += 1;
        let key = FormKey(self.next_key);
        let id = self.screen_id();
        self.ops.push(Op::LiveForm(key, id, form));
        key
    }
    /// Close a live form, telling it nothing.
    pub fn close_form(&mut self, key: FormKey) { self.ops.push(Op::CloseForm(key)); }
    /// A menu of `items` (submenus open their own level; Exit goes up one); `cancelled` runs
    /// when Exit leaves its first level.
    pub fn menu(&mut self, items: Vec<MenuItem<A>>, cancelled: Option<Once<A, ()>>) {
        let id = self.screen_id();
        self.ops.push(Op::Menu(id, items, cancelled));
    }
    /// Long text, read with the firmware's document reader; Exit closes it.
    pub fn document(&mut self, text: impl Into<String>) { let id = self.screen_id(); self.ops.push(Op::Document(id, text.into())); }
    /// One row of text, dismissed by a key or after `timeout`.
    pub fn message(&mut self, text: impl Into<String>, timeout: Option<Duration>) {
        let id = self.screen_id();
        self.ops.push(Op::Message(id, text.into(), timeout));
    }
    /// The firmware's wait screen, until [`Ctx::end_wait`]; `cancelled` runs if Exit closes it.
    pub fn wait(&mut self, message: impl Into<String>, flags: WaitFlags, cancelled: Option<Once<A, ()>>) -> Wait {
        let id = self.screen_id();
        self.ops.push(Op::Wait(id, message.into(), flags, cancelled));
        Wait(id)
    }
    pub fn set_wait(&mut self, wait: Wait, message: impl Into<String>) { self.ops.push(Op::SetWait(wait.0, message.into())); }
    pub fn progress(&mut self, wait: Wait, done: u32, total: u32) { self.ops.push(Op::Progress(wait.0, done, total)); }
    pub fn end_wait(&mut self, wait: Wait) { self.ops.push(Op::EndWait(wait.0)); }
    /// Pick a file or folder with the stock editors' file picker ([`Picker`]): `picked` gets the
    /// answer, whose `path` is None when it was cancelled. Its screens go over this one and close
    /// when it answers.
    pub fn pick(&mut self, picker: Picker<A>, picked: impl FnOnce(&mut A, &mut Ctx<A>, Picked) + 'static) {
        let id = self.screen_id();
        self.ops.push(Op::Pick(id, picker, Box::new(picked)));
    }
    /// Run `run` once, after `delay`.
    pub fn after(&mut self, delay: Duration, run: impl FnOnce(&mut A, &mut Ctx<A>) + 'static) { self.ops.push(Op::After(delay, Box::new(run))); }
    /// Go to the device's home screen (the app keeps running).
    pub fn home(&mut self) { self.ops.push(Op::Home); }
    /// Stop the app.
    pub fn quit(&mut self) { self.ops.push(Op::Quit); }
}

#[derive(Clone, Debug, PartialEq)]
enum Shape {
    Plain,
    Check(bool),
    Field(String),
    Choice(Vec<String>, usize),
    /// Its text and whether a change is announced (the label is empty).
    Status(String, bool),
    /// Whether it has a step line, and where it is.
    Progress { step_row: bool, done: u32, total: u32, step: Option<String> },
}
#[derive(Clone, Debug, PartialEq)]
struct Shown { key: String, id: u32, label: String, shape: Shape }
impl Shown {
    fn widget(&self) -> bool { self.shape != Shape::Plain }
    fn same_widget(&self, other: &Shown) -> bool {
        match (&self.shape, &other.shape) {
            (Shape::Plain, Shape::Plain) | (Shape::Check(_), Shape::Check(_)) | (Shape::Field(_), Shape::Field(_))
            | (Shape::Status(..), Shape::Status(..)) => true,
            (Shape::Progress { step_row: a, .. }, Shape::Progress { step_row: b, .. }) => a == b,
            (Shape::Choice(a, _), Shape::Choice(b, _)) => a == b,
            _ => false,
        }
    }
}

const EMPTY_KEY: &str = "\0empty";
const LOADING: &str = "Mess_Loading";
/// How long speech for after a live form opens or changes shape waits for the reader to apply it
/// (past the next poll).
const FORM_SPEECH: Duration = Duration::from_millis(100);
/// How long a list waits for the next letter of a row's start.
const TYPE_AHEAD: Duration = Duration::from_secs(1);

struct Entry<A> {
    key: ScreenKey,
    screen: Box<dyn Screen<A>>,
    native: ScreenId,
    surface: bool,
    /// A surface's last frame on the display.
    drawn: Option<Drawn>,
    shown: Option<Vec<Shown>>,
    items: Vec<Item<A>>,
    row_ids: HashMap<String, u32>,
    next_row: u32,
    in_hand: Option<String>,
    /// The key codes, and whether unhandled keys, last given to the reader.
    keys: (Vec<u32>, bool),
    /// Letters typed to find a row, and when the last came.
    typed: String,
    typed_at: Option<Instant>,
}
impl<A> Entry<A> {
    fn row_id(&mut self, key: &str) -> u32 {
        if let Some(&id) = self.row_ids.get(key) { return id; }
        self.next_row += 1;
        self.row_ids.insert(key.to_string(), self.next_row);
        self.next_row
    }
}

enum Dialog<A> {
    Confirm(Once<A, bool>),
    Choose(Once<A, Option<usize>>),
    Line(bool, Once<A, Option<String>>),
    Pick(Once<A, Picked>, Option<crate::picker::Changed<A>>),
    Form(Vec<(Field, u32)>, Once<A, Option<FormValues>>),
    Live(Box<Live<A>>),
    Menu { levels: Vec<(Vec<MenuItem<A>>, usize)>, cancelled: Option<Once<A, ()>> },
    Actions(Vec<Action<A>>),
    Wait(Option<Once<A, ()>>),
    Passive,
}

/// A live form open on the reader: its fields as last shown, each with its widget id, and the key
/// of the field in hand.
struct Live<A> { key: FormKey, form: LiveForm<A>, shown: Vec<(Field, u32)>, in_hand: Option<String> }

/// The app's screens. [`crate::run`] drives it; tests drive it with a fake [`Native`].
pub struct Ui<A> {
    stack: Vec<Entry<A>>,
    dialogs: HashMap<u32, Dialog<A>>,
    /// How many screens were on the stack when each dialog opened: it is over the screen below.
    dialog_depth: HashMap<u32, usize>,
    /// Dialogs taken off the reader with a screen under them, to be answered as cancelled.
    abandoned: Vec<Dialog<A>>,
    next_screen: u32,
    next_key: u64,
    timers: Vec<(Duration, Timer<A>)>,
    top_told: Option<ScreenKey>,
    quit: bool,
    sender: Sender<A>,
    tasks: HashMap<u64, Finished<A>>,
    foreground: bool,
    /// Speech for after the screens are brought up to date ([`Ctx::say_after`]).
    after_sync: Vec<String>,
    /// Whether a live form was opened since the screens were last brought up to date.
    form_opened: bool,
    /// System dialogs: the reader's id for each asked, and what waits on its answer.
    system_ids: HashMap<u64, u32>,
    system_done: HashMap<u32, Once<A, Option<bool>>>,
    /// Message ids in details, as the firmware shows them.
    texts: HashMap<String, String>,
    /// Where the last file picker was left, and the name chosen, for the next to start at.
    last_pick: Option<(PathBuf, String)>,
}

impl<A: 'static> Default for Ui<A> { fn default() -> Self { Ui::new() } }

impl<A: 'static> Ui<A> {
    pub fn new() -> Self {
        Ui { stack: Vec::new(), dialogs: HashMap::new(), dialog_depth: HashMap::new(), abandoned: Vec::new(), next_screen: 1000, next_key: 0, timers: Vec::new(), top_told: None, quit: false, texts: HashMap::new(),
             sender: Sender::new(), tasks: HashMap::new(), foreground: false, after_sync: Vec::new(), form_opened: false,
             system_ids: HashMap::new(), system_done: HashMap::new(), last_pick: None }
    }
    /// Whether a callback asked to stop.
    pub fn quitting(&self) -> bool { self.quit }
    #[cfg(test)]
    pub(crate) fn last_pick_for_tests(&mut self, last: (PathBuf, String)) { self.last_pick = Some(last); }
    /// Timers asked for since the last call, to schedule (see [`Ui::timer`]).
    pub fn take_timers(&mut self) -> Vec<(Duration, Timer<A>)> { std::mem::take(&mut self.timers) }

    fn ctx(&self, this: Option<ScreenKey>) -> Ctx<A> {
        Ctx { ops: Vec::new(), this, next_screen: self.next_screen, next_key: self.next_key, sender: self.sender.clone(), foreground: self.foreground }
    }
    /// A [`Sender`] to this app's screens.
    pub fn sender(&self) -> Sender<A> { self.sender.clone() }
    /// Write a byte to `wake` whenever something is sent, so a loop watching its other end
    /// knows to call [`Ui::receive`] ([`crate::run`] does this).
    pub fn set_waker(&mut self, wake: UnixStream) { *self.sender.inbox.wake.lock().unwrap_or_else(|e| e.into_inner()) = Some(wake); }

    /// Run what was sent from other threads, and finished tasks' callbacks.
    pub fn receive(&mut self, native: &mut dyn Native, app: &mut A) -> Result<()> {
        let mut ctx = self.ctx(None);
        for mail in self.sender.take() {
            match mail {
                Mail::Run(run) => run(app, &mut ctx),
                Mail::Done(id, value) => { if let Some(done) = self.tasks.remove(&id) { done(app, &mut ctx, value); } }
            }
        }
        self.settle(native, app, ctx)
    }

    /// Tell every screen, bottom first, when the app came to the foreground or left it.
    fn check_foreground(&mut self, native: &mut dyn Native, app: &mut A, ctx: &mut Ctx<A>) {
        let now = native.foreground();
        if now == self.foreground { return; }
        self.foreground = now;
        ctx.foreground = now;
        for entry in &mut self.stack {
            ctx.this = Some(entry.key);
            entry.screen.foreground(app, ctx, now);
        }
        ctx.this = None;
    }

    /// Show the bottom screen, on the root.
    pub fn start(&mut self, native: &mut dyn Native, app: &mut A, base: impl Screen<A> + 'static) -> Result<()> {
        self.foreground = native.foreground();
        // From now on a change of the user's braille table or grade is a state change, which draws
        // the top surface again. A firmware without the revision only never reports one.
        let _ = native.translation_revision();
        let mut ctx = self.ctx(None);
        ctx.push(base);
        self.settle(native, app, ctx)
    }

    /// A widget screen's event.
    pub fn event(&mut self, native: &mut dyn Native, app: &mut A, event: Event) -> Result<()> {
        let mut ctx = self.ctx(None);
        if let Event::Activated { screen, .. } | Event::Focused { screen, .. } | Event::Menu { screen, .. } = event {
            if matches!(self.dialogs.get(&screen.0), Some(Dialog::Live(_))) {
                self.live_event(native, app, &mut ctx, event)?;
                return self.settle(native, app, ctx);
            }
        }
        match event {
            Event::Activated { screen, id } => self.activated(native, app, &mut ctx, screen, id)?,
            Event::Focused { screen, id, .. } => {
                if let Some(i) = self.stack.iter().position(|e| e.native == screen) {
                    let row = self.stack[i].shown.as_ref().and_then(|rows| rows.iter().find(|r| r.id == id));
                    if let Some(key) = row.map(|row| Some(row.key.clone()).filter(|k| k != EMPTY_KEY)) { self.hand(app, &mut ctx, i, key); }
                }
            }
            Event::Back { screen } => {
                if let Some(i) = self.stack.iter().position(|e| e.native == screen) { self.back(app, &mut ctx, i); }
            }
            Event::Menu { screen, .. } => self.menu_key(native, app, &mut ctx, screen)?,
            Event::System { id, answer } => {
                self.system_ids.retain(|_, &mut known| known != id);
                if let Some(done) = self.system_done.remove(&id) { done(app, &mut ctx, (answer >= 0).then_some(answer == 1)); }
            }
            Event::Key { screen, id, code } => self.key(native, app, &mut ctx, screen, id, Key::from_code(code))?,
            Event::Answered { screen, id, value } => self.answered(native, app, &mut ctx, screen, id, value)?,
            Event::Closed { screen, .. } => self.closed_dialog(native, app, &mut ctx, screen)?,
            Event::FileChanged { screen } => {
                if let Some(Dialog::Pick(_, Some(changed))) = self.dialogs.get(&screen.0) {
                    let changed = changed.clone();
                    if let Some(change) = native.file_change(screen)? { changed(app, &mut ctx, change); }
                }
            }
            // Documents: bread-ui opens none of its own yet.
            Event::Changed { .. } | Event::Cursor { .. } => {}
        }
        self.settle(native, app, ctx)
    }

    /// A surface's input, or a state change (draw again).
    pub fn input(&mut self, native: &mut dyn Native, app: &mut A, input: Input) -> Result<()> {
        let mut ctx = self.ctx(None);
        if input == Input::State { self.check_foreground(native, app, &mut ctx); }
        if let Some(i) = self.stack.len().checked_sub(1) {
            match input {
                Input::State => {}
                Input::Command(Command::Back) if self.stack[i].surface => self.back(app, &mut ctx, i),
                // A routing key names a cell of the frame shown when it was pressed: of an older
                // one, it would land on the wrong character.
                Input::Route(_) if self.stack[i].surface && self.stack[i].drawn.map(|d| d.frame) != Some(native.input_frame()) => {}
                other if self.stack[i].surface => {
                    ctx.this = Some(self.stack[i].key);
                    let entry = &mut self.stack[i];
                    let mut reader = Reader::new(native, entry.drawn);
                    entry.screen.input(app, &mut ctx, &mut reader, other);
                }
                _ => {}
            }
        }
        self.settle(native, app, ctx)
    }

    /// A timer from [`Ui::take_timers`] came due.
    pub fn timer(&mut self, native: &mut dyn Native, app: &mut A, run: Timer<A>) -> Result<()> {
        let mut ctx = self.ctx(None);
        run(app, &mut ctx);
        self.settle(native, app, ctx)
    }

    /// Show the app's current state: after something changed it outside an event (data arriving).
    pub fn refresh(&mut self, native: &mut dyn Native, app: &mut A) -> Result<()> {
        let ctx = self.ctx(None);
        self.settle(native, app, ctx)
    }

    fn back(&mut self, app: &mut A, ctx: &mut Ctx<A>, i: usize) {
        ctx.this = Some(self.stack[i].key);
        if !self.stack[i].screen.back(app, ctx) { ctx.ops.push(Op::Close(Some(self.stack[i].key))); }
    }

    fn activated(&mut self, native: &mut dyn Native, app: &mut A, ctx: &mut Ctx<A>, screen: ScreenId, id: u32) -> Result<()> {
        let Some(entry) = self.stack.iter().find(|e| e.native == screen) else { return Ok(()) };
        let Some(index) = entry.shown.as_ref().and_then(|rows| rows.iter().position(|r| r.id == id)) else { return Ok(()) };
        let Some(item) = entry.items.get(index) else { return Ok(()) };
        ctx.this = Some(entry.key);
        match &item.kind {
            Kind::Plain => if let Some(Fold { expanded, fold }) = item.fold.clone() { fold(app, ctx, !expanded); },
            Kind::Status { .. } | Kind::Progress { .. } => {}
            Kind::Open(run) => { let run = run.clone(); run(app, ctx); }
            Kind::Check { toggle, .. } => { let (toggle, on) = (toggle.clone(), native.toggle(screen, id)?); toggle(app, ctx, on); }
            Kind::Field { commit, .. } => { let (commit, value) = (commit.clone(), native.text(screen, id)?); commit(app, ctx, value); }
            Kind::Choice { chosen, .. } => { let (chosen, index) = (chosen.clone(), native.choice(screen, id)?); chosen(app, ctx, index); }
        }
        Ok(())
    }

    /// The menu key: the row in hand's actions, then the screen's.
    fn menu_key(&mut self, native: &mut dyn Native, app: &mut A, ctx: &mut Ctx<A>, screen: ScreenId) -> Result<()> {
        let Some(entry) = self.stack.iter().find(|e| e.native == screen) else { return Ok(()) };
        if let Some(tree) = entry.screen.menu(app, entry.in_hand.as_deref()) {
            if !tree.is_empty() { self.show_menu(native, ctx, vec![(tree, 0)], None)?; }
            return Ok(());
        }
        let in_hand = entry.in_hand.as_ref().and_then(|key| entry.items.iter().find(|i| &i.key == key));
        let mut actions: Vec<Action<A>> = Vec::new();
        if let Some(Fold { expanded, fold }) = in_hand.and_then(|item| item.fold.clone()) {
            actions.push(Action::new(if expanded { "Mess_Hide" } else { "Mess_Show" }, move |app, ui| fold(app, ui, !expanded)));
        }
        actions.extend(in_hand.map(|item| item.actions.clone()).unwrap_or_default());
        actions.extend(entry.screen.actions(app));
        actions.retain(|a| !a.name.is_empty());       // only on their keys
        if actions.is_empty() { return Ok(()); }
        let id = ctx.screen_id();
        let names: Vec<&str> = actions.iter().map(|a| a.name.as_str()).collect();
        native.ask_choice(id, &names, 0)?;
        self.open_dialog(id.0, Dialog::Actions(actions));
        Ok(())
    }

    /// A key the screen takes: the action on it of the row it came on, else of the screen; else a
    /// fold key on a folding row; else a letter finding a row; else the screen's [`Screen::key`];
    /// else the firmware's invalid-key sound.
    fn key(&mut self, native: &mut dyn Native, app: &mut A, ctx: &mut Ctx<A>, screen: ScreenId, id: u32, key: Key) -> Result<()> {
        let Some(i) = self.stack.iter().position(|e| e.native == screen) else { return Ok(()) };
        let entry = &self.stack[i];
        let at = entry.shown.as_ref().and_then(|rows| rows.iter().position(|r| r.id == id));
        let item = at.and_then(|n| entry.items.get(n));
        let action = item.and_then(|item| item.actions.iter().find(|a| a.key == Some(key)).cloned())
            .or_else(|| entry.screen.actions(app).into_iter().find(|a| a.key == Some(key)));
        let fold = match (item.and_then(|item| item.fold.clone()), entry.screen.fold_keys(app)) {
            (Some(fold), Some((show, hide))) if key == show || key == hide =>
                Some((fold.fold, if show == hide { !fold.expanded } else { key == show })),
            _ => None,
        };
        let wait = entry.screen.type_ahead(app);
        ctx.this = Some(entry.key);
        if let Some(action) = action { (action.run)(app, ctx); }
        else if let Some((fold, show)) = fold { fold(app, ctx, show); }
        else if !(key.is_typed() && wait.is_some() && match self.find_typed(native, i, at, key, wait.unwrap_or_default())? {
                Some(found) => { self.hand(app, ctx, i, Some(found)); true }
                None => false,
            }) && !self.stack[i].screen.key(app, ctx, key) {
            native.feedback(Feedback::InvalidKey.code())?;
        }
        ctx.this = None;
        Ok(())
    }

    /// Puts the row with KEY in hand on screen I, telling the screen when that's a change.
    fn hand(&mut self, app: &mut A, ctx: &mut Ctx<A>, i: usize, key: Option<String>) {
        let entry = &mut self.stack[i];
        if entry.in_hand == key { return; }
        entry.in_hand = key.clone();
        let this = ctx.this.replace(entry.key);
        entry.screen.moved(app, ctx, key.as_deref());
        ctx.this = this;
    }

    /// Type-ahead: the letters typed within `wait` of each other, each cell read with the computer
    /// braille table (a letter, never a contraction: z is "z", not "as"), find the next row starting with them (from the row in hand, AT), moving
    /// the cursor there; one letter again and again goes through the rows starting with it. The row's key, or
    /// `None`, and the letter forgotten, when no row starts so.
    fn find_typed(&mut self, native: &mut dyn Native, i: usize, at: Option<usize>, key: Key, wait: Duration) -> Result<Option<String>> {
        let Some(dots) = key.dots() else { return Ok(None) };
        let letter = native.backtranslate(dots).to_lowercase();
        let entry = &mut self.stack[i];
        if letter.trim().is_empty() || entry.items.is_empty() { return Ok(None); }
        let now = Instant::now();
        if entry.typed_at.is_none_or(|then| now.duration_since(then) > wait) { entry.typed.clear(); }
        entry.typed_at = Some(now);
        entry.typed.push_str(&letter);
        let starts: Vec<String> = entry.items.iter().map(|item| item.text.trim_start().to_lowercase()).collect();
        let from = at.unwrap_or(0);
        let find = |prefix: &str, start: usize| (0..starts.len()).map(|k| (start + k) % starts.len()).find(|&r| starts[r].starts_with(prefix));
        let typed = entry.typed.clone();
        let mut chars = typed.chars();
        let first = chars.next().map(String::from).unwrap_or_default();
        let found = if typed == first { find(&typed, from + 1) } else {
            find(&typed, from).or_else(|| if chars.all(|c| first.starts_with(c)) { find(&first, from + 1) } else { None })
        };
        let Some(row) = found else {
            entry.typed.truncate(typed.len() - letter.len());
            return Ok(None);
        };
        if Some(row) != at { native.cursor(entry.native, row)?; }
        Ok(Some(entry.items[row].key.clone()))
    }

    fn answered(&mut self, native: &mut dyn Native, app: &mut A, ctx: &mut Ctx<A>, screen: ScreenId, _id: u32, value: i32) -> Result<()> {
        let Some(dialog) = self.take_dialog(screen.0) else { return Ok(()) };
        match dialog {
            Dialog::Confirm(done) => done(app, ctx, value == 1),
            Dialog::Choose(done) => done(app, ctx, usize::try_from(value).ok()),
            Dialog::Line(_, done) => {
                let text = if value == 1 { Some(native.value_text(screen)?) } else { None };
                done(app, ctx, text);
            }
            Dialog::Pick(done, _) => {
                let picked = native.picked(screen)?;
                if let Some(folder) = &picked.folder { self.last_pick = Some((folder.clone(), picked.name.clone())); }
                done(app, ctx, picked);
            }
            Dialog::Form(fields, done) => {
                let values = if value == 1 { Some(read_form(native, screen, &fields)?) } else { None };
                done(app, ctx, values);
            }
            Dialog::Live(mut live) => {
                let done = if value == 1 { live.form.confirmed.take() } else { live.form.cancelled.take() };
                if let Some(done) = done { done(app, ctx, ()); }
            }
            Dialog::Actions(actions) => {
                if let Some(action) = usize::try_from(value).ok().and_then(|i| actions.get(i)) { (action.run.clone())(app, ctx); }
            }
            Dialog::Menu { mut levels, cancelled } => {
                let index = usize::try_from(value).unwrap_or(0);
                let Some((items, at)) = levels.last_mut() else { return Ok(()) };
                *at = index;
                let Some(item) = items.get(index).cloned() else { return Ok(()) };
                if item.children.is_empty() {
                    if let Some(run) = item.run { run(app, ctx); }
                } else {
                    levels.push((item.children, 0));
                    self.show_menu(native, ctx, levels, cancelled)?;
                }
            }
            other => { self.open_dialog(screen.0, other); }
        }
        Ok(())
    }

    fn open_dialog(&mut self, id: u32, dialog: Dialog<A>) {
        self.dialogs.insert(id, dialog);
        self.dialog_depth.entry(id).or_insert(self.stack.len());
    }
    fn take_dialog(&mut self, id: u32) -> Option<Dialog<A>> {
        self.dialog_depth.remove(&id);
        self.dialogs.remove(&id)
    }
    /// The screen at `i` is coming off the reader, and every dialog over it with it, unanswered.
    fn abandon_from(&mut self, i: usize) {
        let mut gone: Vec<u32> = self.dialog_depth.iter().filter(|&(_, &depth)| depth > i).map(|(&id, _)| id).collect();
        gone.sort_unstable_by(|a, b| b.cmp(a));                  // the latest first
        for id in gone { if let Some(dialog) = self.take_dialog(id) { self.abandoned.push(dialog); } }
    }
    /// A dialog that went with the screen under it: answered as cancelled.
    fn cancel_dialog(app: &mut A, ctx: &mut Ctx<A>, dialog: Dialog<A>) {
        match dialog {
            Dialog::Confirm(done) => done(app, ctx, false),
            Dialog::Choose(done) => done(app, ctx, None),
            Dialog::Line(_, done) => done(app, ctx, None),
            Dialog::Pick(done, _) => done(app, ctx, Picked::default()),
            Dialog::Form(_, done) => done(app, ctx, None),
            Dialog::Live(mut live) => { if let Some(done) = live.form.cancelled.take() { done(app, ctx, ()); } }
            Dialog::Menu { cancelled: Some(cancelled), .. } | Dialog::Wait(Some(cancelled)) => cancelled(app, ctx, ()),
            Dialog::Menu { .. } | Dialog::Actions(_) | Dialog::Wait(None) | Dialog::Passive => {}
        }
    }

    fn closed_dialog(&mut self, native: &mut dyn Native, app: &mut A, ctx: &mut Ctx<A>, screen: ScreenId) -> Result<()> {
        let Some(dialog) = self.take_dialog(screen.0) else { return Ok(()) };
        match dialog {
            Dialog::Confirm(done) => done(app, ctx, false),
            Dialog::Choose(done) => done(app, ctx, None),
            Dialog::Line(multi_line, done) => {
                // The editor has no cancel: Exit finishes it. A value dialog closed without an answer is cancelled.
                let text = if multi_line { Some(native.editor_text(screen)?) } else { None };
                done(app, ctx, text);
            }
            // The picker answers rather than closing; a close is a cancel.
            Dialog::Pick(done, _) => done(app, ctx, Picked::default()),
            Dialog::Form(_, done) => done(app, ctx, None),
            Dialog::Live(mut live) => { if let Some(done) = live.form.cancelled.take() { done(app, ctx, ()); } }
            Dialog::Menu { mut levels, cancelled } => {
                levels.pop();
                if levels.is_empty() { if let Some(cancelled) = cancelled { cancelled(app, ctx, ()); } }
                else { self.show_menu(native, ctx, levels, cancelled)?; }
            }
            Dialog::Wait(Some(cancelled)) => cancelled(app, ctx, ()),
            Dialog::Actions(_) | Dialog::Wait(None) | Dialog::Passive => {}
        }
        Ok(())
    }

    fn show_menu(&mut self, native: &mut dyn Native, ctx: &mut Ctx<A>, levels: Vec<(Vec<MenuItem<A>>, usize)>, cancelled: Option<Once<A, ()>>) -> Result<()> {
        let id = ctx.screen_id();
        let (items, at) = levels.last().expect("a menu level");
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        native.ask_choice(id, &names, *at)?;
        self.open_dialog(id.0, Dialog::Menu { levels, cancelled });
        Ok(())
    }

    /// Apply what callbacks asked, until nothing more is asked; then close screens that no longer
    /// stand, tell a new top screen, and bring the top screen's widgets in line with its view.
    fn settle(&mut self, native: &mut dyn Native, app: &mut A, ctx: Ctx<A>) -> Result<()> {
        let mut pending = vec![ctx];
        loop {
            while let Some(ctx) = pending.pop() {
                self.next_screen = self.next_screen.max(ctx.next_screen);
                self.next_key = self.next_key.max(ctx.next_key);
                for op in ctx.ops { if let Some(more) = self.apply(native, app, op)? { pending.push(more); } }
            }
            if let Some(i) = (0..self.stack.len()).rev().find(|&i| !self.stack[i].screen.stands(app)) {
                pending.push(self.close_from(native, app, i)?);
                continue;
            }
            if !self.abandoned.is_empty() {
                let mut ctx = self.ctx(None);
                for dialog in std::mem::take(&mut self.abandoned) { Self::cancel_dialog(app, &mut ctx, dialog); }
                pending.push(ctx);
                continue;
            }
            let top = self.stack.last().map(|e| e.key);
            if top != self.top_told {
                self.top_told = top;
                let mut ctx = self.ctx(top);
                if let Some(entry) = self.stack.last_mut() {
                    entry.screen.on_top(app, &mut ctx);
                    pending.push(ctx);
                    continue;
                }
            }
            break;
        }
        if let Some(i) = self.stack.len().checked_sub(1) { self.show(native, app, i)?; }
        let after = std::mem::take(&mut self.after_sync);
        let reshaped = self.sync_forms(native, app)?;
        if (reshaped || std::mem::take(&mut self.form_opened)) && !after.is_empty() {
            // A live form opened or reshaped speaks or draws its field when the reader applies it,
            // at the next poll, which would cut off speech given now: it waits for that.
            self.timers.push((FORM_SPEECH, Box::new(move |_: &mut A, ui: &mut Ctx<A>| for text in after { ui.say_after(text); })));
        } else {
            for text in after { native.speak_after(&text)?; }
        }
        Ok(())
    }

    fn live_id(&self, key: FormKey) -> Option<u32> {
        self.dialogs.iter().find_map(|(&id, dialog)| matches!(dialog, Dialog::Live(live) if live.key == key).then_some(id))
    }

    /// What the person did on a live form: a field changed (its widget's value is what the reader
    /// now shows), the field in hand moved, or the menu key on a field.
    fn live_event(&mut self, native: &mut dyn Native, app: &mut A, ctx: &mut Ctx<A>, event: Event) -> Result<()> {
        let (screen, id, menu) = match event {
            Event::Activated { screen, id } | Event::Focused { screen, id, .. } => (screen, id, false),
            Event::Menu { screen, id, .. } => (screen, id, true),
            _ => return Ok(()),
        };
        let Some(Dialog::Live(live)) = self.dialogs.get_mut(&screen.0) else { return Ok(()) };
        let Some(field) = live.shown.iter_mut().find(|(_, n)| *n == id).map(|(field, _)| field) else { return Ok(()) };
        let key = field.key().to_string();
        if menu {
            let actions: Vec<Action<A>> = live.form.actions.as_ref().map(|actions| actions(app, &key)).unwrap_or_default()
                .into_iter().filter(|a| !a.name.is_empty()).collect();
            if actions.is_empty() { return Ok(()); }
            let menu = ctx.screen_id();
            let names: Vec<&str> = actions.iter().map(|a| a.name.as_str()).collect();
            native.ask_choice(menu, &names, 0)?;
            self.open_dialog(menu.0, Dialog::Actions(actions));
            return Ok(());
        }
        let change = if let Event::Focused { .. } = event {
            if live.in_hand.as_deref() == Some(key.as_str()) { return Ok(()); }
            live.in_hand = Some(key.clone());
            FormChange::Focus { key }
        } else {
            match field {
                Field::Line { value, .. } => {
                    *value = native.text(screen, id)?;
                    FormChange::Line { key, value: value.clone() }
                }
                Field::Choice { selected, .. } => { *selected = native.choice(screen, id)?; FormChange::Choice { key, index: *selected } }
                Field::Check { checked, .. } => { *checked = native.toggle(screen, id)?; FormChange::Check { key, checked: *checked } }
                Field::Button { .. } => FormChange::Pressed { key },
                Field::Text { .. } => return Ok(()),
            }
        };
        if let Some(changed) = &mut live.form.changed { changed(app, ctx, change); }
        Ok(())
    }

    /// Bring every live form in line with its fields, on the form that shows: fields gone
    /// removed, new ones added and moved into place, values set where the app changed them. One
    /// that no longer stands is closed. Whether any had its fields (not only values) changed.
    fn sync_forms(&mut self, native: &mut dyn Native, app: &mut A) -> Result<bool> {
        let mut reshaped = false;
        let mut ids: Vec<u32> = self.dialogs.iter().filter(|(_, d)| matches!(d, Dialog::Live(_))).map(|(&id, _)| id).collect();
        ids.sort_unstable();
        for id in ids {
            let screen = ScreenId(id);
            let Some(Dialog::Live(live)) = self.dialogs.get_mut(&id) else { continue };
            if !live.form.stands.as_ref().is_none_or(|stands| stands(app)) {
                self.take_dialog(id);
                native.pop(screen)?;
                continue;
            }
            let fields = (live.form.fields)(app);
            reshaped |= reshape(native, screen, &mut live.shown, fields)?;
        }
        Ok(reshaped)
    }

    fn apply(&mut self, native: &mut dyn Native, app: &mut A, op: Op<A>) -> Result<Option<Ctx<A>>> {
        match op {
            Op::Push(key, screen) => {
                let entry = Entry { key, screen, native: ROOT, surface: false, drawn: None, shown: None, items: Vec::new(), row_ids: HashMap::new(), next_row: 0, in_hand: None, keys: Default::default(), typed: String::new(), typed_at: None };
                let entry = self.show_native(native, app, entry)?;
                self.stack.push(entry);
            }
            Op::Insert(key, screen, above) => {
                if let Some(at) = self.stack.iter().position(|e| e.key == above) {
                    let entry = Entry { key, screen, native: ROOT, surface: false, drawn: None, shown: None, items: Vec::new(), row_ids: HashMap::new(), next_row: 0, in_hand: None, keys: Default::default(), typed: String::new(), typed_at: None };
                    self.restack(native, app, at + 1, false, Some(entry))?;
                }
            }
            Op::Replace(old, key, screen) => {
                let Some(at) = self.stack.iter().position(|e| e.key == old) else { return Ok(None) };
                let entry = Entry { key, screen, native: ROOT, surface: false, drawn: None, shown: None, items: Vec::new(), row_ids: HashMap::new(), next_row: 0, in_hand: None, keys: Default::default(), typed: String::new(), typed_at: None };
                let mut gone = if at == 0 {
                    // The bottom screen is the root: it stays, showing the new screen.
                    let base = &mut self.stack[0];
                    let keys = std::mem::take(&mut base.keys);     // what the root list holds
                    let gone = std::mem::replace(base, Entry { native: base.native, surface: base.surface, keys, ..entry });
                    if self.stack.len() == 1 { self.top_told = None; }
                    gone
                } else {
                    self.restack(native, app, at, true, Some(entry))?.expect("the replaced screen")
                };
                let mut ctx = self.ctx(Some(gone.key));
                gone.screen.closed(app, &mut ctx);
                ctx.this = None;
                return Ok(Some(ctx));
            }
            Op::Toast(notice) => native.toast(&notice)?,
            Op::System(key, kind, notice, done) => {
                let id = native.system(kind, &notice)?;
                if let Some(done) = done { self.system_ids.insert(key, id); self.system_done.insert(id, done); }
            }
            Op::CloseSystem(key) => if let Some(&id) = self.system_ids.get(&key) { native.system_close(id)?; },
            Op::Focus(activity) => { native.focus(activity)?; }
            Op::Spawn(id, done) => { self.tasks.insert(id, done); }
            Op::Close(key) => {
                let index = match key { Some(k) => self.stack.iter().position(|e| e.key == k), None => self.stack.len().checked_sub(1) };
                if let Some(i) = index { return Ok(Some(self.close_from(native, app, i)?)); }
            }
            Op::Land(key) => {
                if let Some(entry) = self.stack.last_mut() {
                    if let Some(index) = entry.shown.as_ref().and_then(|rows| rows.iter().position(|r| r.key == key)) { native.cursor(entry.native, index)?; }
                    entry.in_hand = Some(key);
                }
            }
            Op::Say(text) => { native.speak(&text)?; }
            Op::SayAfter(text) => self.after_sync.push(text),
            Op::Sound(feedback) => { native.feedback(feedback.code())?; }
            Op::Confirm(id, question, done) => { native.ask(id, &question)?; self.open_dialog(id.0, Dialog::Confirm(done)); }
            Op::Choose(id, options, selected, done) => {
                let names: Vec<&str> = options.iter().map(String::as_str).collect();
                native.ask_choice(id, &names, selected)?;
                self.open_dialog(id.0, Dialog::Choose(done));
            }
            Op::Line(id, prompt, initial, multi_line, done) => {
                if multi_line { native.editor(id, &prompt, &initial)?; } else { native.value(id, &prompt, &initial)?; }
                self.open_dialog(id.0, Dialog::Line(multi_line, done));
            }
            Op::Pick(id, picker, done) => {
                let last = self.last_pick.clone();
                let request = picker.request(last.as_ref()).map_err(Error)?;
                native.pick_file(id, &request.pick())?;
                self.open_dialog(id.0, Dialog::Pick(done, picker.changed()));
            }
            Op::Form(id, title, fields, done) => {
                native.form(id, &title)?;
                let ids = add_fields(native, id, fields)?;
                self.open_dialog(id.0, Dialog::Form(ids, done));
            }
            Op::LiveForm(key, id, form) => {
                let fields = (form.fields)(app);
                let at = form.focus.clone();
                let (shown, in_hand) = open_live(native, id, &form, fields, at.as_deref())?;
                self.open_dialog(id.0, Dialog::Live(Box::new(Live { key, form, shown, in_hand })));
                self.form_opened = true;
            }
            Op::CloseForm(key) => {
                if let Some(id) = self.live_id(key) {
                    self.take_dialog(id);
                    native.pop(ScreenId(id))?;
                }
            }
            Op::Menu(id, items, cancelled) => {
                let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
                native.ask_choice(id, &names, 0)?;
                self.open_dialog(id.0, Dialog::Menu { levels: vec![(items, 0)], cancelled });
            }
            Op::Document(id, text) => { native.document(id, &text)?; self.open_dialog(id.0, Dialog::Passive); }
            Op::Message(id, text, timeout) => { native.message(id, &text, timeout)?; self.open_dialog(id.0, Dialog::Passive); }
            Op::Wait(id, message, flags, cancelled) => { native.wait(id, &message, flags)?; self.open_dialog(id.0, Dialog::Wait(cancelled)); }
            Op::SetWait(id, message) => { if self.dialogs.contains_key(&id.0) { native.set_wait(id, &message)?; } }
            Op::Progress(id, done, total) => { if self.dialogs.contains_key(&id.0) { native.progress(id, done, total)?; } }
            Op::EndWait(id) => { if self.take_dialog(id.0).is_some() { native.pop(id)?; } }
            Op::After(delay, run) => self.timers.push((delay, run)),
            Op::Home => native.home()?,
            Op::Quit => self.quit = true,
        }
        Ok(None)
    }

    /// Make `entry`'s native screen: the root for the bottom screen (a list in an app opened with
    /// widgets, else a surface), else a pushed list or surface.
    fn show_native(&mut self, native: &mut dyn Native, app: &mut A, mut entry: Entry<A>) -> Result<Entry<A>> {
        let base = self.stack.is_empty();
        let view = entry.screen.view(app);
        entry.surface = matches!(view, View::Surface(_));
        entry.native = if base { ROOT } else { self.next_screen += 1; ScreenId(self.next_screen) };
        (entry.shown, entry.drawn) = (None, None);
        match (base, view) {
            // A full key queue drops its keys and redraws, rather than failing every later poll.
            (true, View::Surface(s)) => native.surface(entry.key.0, bread_app::SurfaceFlags { can_back: true, recover_overflow: true, ..s.flags })?,
            (false, View::Surface(s)) => native.push_surface(entry.native, bread_app::SurfaceFlags { can_back: true, recover_overflow: true, ..s.flags })?,
            (true, View::List { .. }) => native.can_back(ROOT, true)?,
            (false, View::List { .. }) => native.push(entry.native)?,
        }
        Ok(entry)
    }

    /// Take the screens from `at` up off the reader, drop the one at `at` (`remove`), put `new`
    /// there, and show the rest over it again (each rebuilt, row in hand kept, when it is on top).
    fn restack(&mut self, native: &mut dyn Native, app: &mut A, at: usize, remove: bool, new: Option<Entry<A>>) -> Result<Option<Entry<A>>> {
        if let Some(entry) = self.stack.get(at) { native.pop(entry.native)?; self.abandon_from(at); }
        let mut lifted: Vec<Entry<A>> = self.stack.drain(at.min(self.stack.len())..).collect();
        let removed = if remove && !lifted.is_empty() { Some(lifted.remove(0)) } else { None };
        for entry in new.into_iter().chain(lifted) {
            let entry = self.show_native(native, app, entry)?;
            self.stack.push(entry);
        }
        Ok(removed)
    }

    /// Close the screen at `i` and every screen over it, top first. The bottom screen stays: closing
    /// it goes to the device's home screen.
    fn close_from(&mut self, native: &mut dyn Native, app: &mut A, i: usize) -> Result<Ctx<A>> {
        let mut ctx = self.ctx(None);
        if i == 0 { native.home()?; return Ok(ctx); }
        native.pop(self.stack[i].native)?;
        self.abandon_from(i);
        while self.stack.len() > i {
            let mut entry = self.stack.pop().expect("a screen");
            ctx.this = Some(entry.key);
            entry.screen.closed(app, &mut ctx);
        }
        ctx.this = None;
        Ok(ctx)
    }

    /// Bring the screen at `i` in line with its view.
    fn show(&mut self, native: &mut dyn Native, app: &mut A, i: usize) -> Result<()> {
        let view = self.stack[i].screen.view(app);
        let loaded = self.stack[i].screen.loaded(app);
        match view {
            View::Surface(surface) => {
                let entry = &mut self.stack[i];
                let surface = entry.screen.draw(app, &mut Reader::new(native, entry.drawn)).unwrap_or(surface);
                let presented = present(native, &surface)?;
                if presented.shown {
                    entry.drawn = Some(Drawn { extent: presented.extent, occupied: presented.occupied, frame: native.frame_serial() });
                }
            }
            View::List { items, empty } => {
                let (items, empty) = if loaded { (items, empty) } else { (Vec::new(), LOADING.to_string()) };
                let details: Vec<String> = items.iter().map(|item| translate(&mut self.texts, native, &item.detail)).collect();
                let entry = &mut self.stack[i];
                let mut rows: Vec<Shown> = items.iter().zip(&details).map(|(item, detail)| {
                    let shape = match &item.kind {
                        Kind::Plain | Kind::Open(_) => Shape::Plain,
                        Kind::Status { announce } => Shape::Status(
                            if detail.is_empty() { item.text.clone() } else { format!("{}, {detail}", item.text) }, *announce),
                        Kind::Progress { done, total, step } => Shape::Progress { step_row: step.is_some(), done: *done, total: *total, step: step.clone() },
                        Kind::Check { checked, .. } => Shape::Check(*checked),
                        Kind::Field { value, .. } => Shape::Field(value.clone()),
                        Kind::Choice { options, selected, .. } => Shape::Choice(options.clone(), *selected),
                    };
                    let label = match shape {
                        Shape::Plain if !detail.is_empty() => format!("{}, {detail}", item.text),
                        Shape::Status(..) => String::new(),
                        _ => item.text.clone(),
                    };
                    Shown { id: entry.row_id(&item.key), key: item.key.clone(), label, shape }
                }).collect();
                if rows.is_empty() { rows.push(Shown { id: entry.row_id(EMPTY_KEY), key: EMPTY_KEY.into(), label: empty, shape: Shape::Plain }); }
                let flags: Vec<_> = items.iter().map(|i| match &i.kind { Kind::Field { flags, .. } => *flags, _ => Default::default() }).collect();
                sync_list(native, entry.native, entry.shown.as_deref(), &rows, &flags, entry.in_hand.as_deref())?;
                entry.shown = Some(rows);
                // Every row's keys, and the screen's: the reader takes them whichever row is in hand.
                let mut codes: Vec<u32> = items.iter().flat_map(|item| item.actions.iter())
                    .chain(entry.screen.actions(app).iter())
                    .filter_map(|a| a.key).flat_map(Key::codes).collect();
                if let Some((show, hide)) = entry.screen.fold_keys(app).filter(|_| items.iter().any(|item| item.fold.is_some())) {
                    codes.extend(show.codes()); codes.extend(hide.codes());
                }
                if entry.screen.type_ahead(app).is_some() { codes.extend((1..=255).flat_map(|dots| Key::typed_dots(dots).codes())); }
                codes.sort_unstable(); codes.dedup();
                let keys = (codes, entry.screen.other_keys(app));
                if entry.keys != keys {
                    native.keys(entry.native, &keys.0, keys.1)?;
                    entry.keys = keys;
                }
                entry.items = items;
            }
        }
        Ok(())
    }
}

/// `text` as the firmware shows it when it is a message id (`Mess_...`), else as it is.
fn translate(cache: &mut HashMap<String, String>, native: &mut dyn Native, text: &str) -> String {
    if !text.starts_with("Mess_") { return text.to_string(); }
    cache.entry(text.to_string()).or_insert_with(|| native.translate(text)).clone()
}

fn present(native: &mut dyn Native, surface: &Surface) -> Result<bread_app::Presented> {
    let frame = Frame { text: &surface.text, speech: surface.speech.as_deref(), computer: surface.computer, pan: surface.pan,
        context: 0, cursor: surface.cursor, dots: surface.dots.as_deref() };
    native.present(&frame)
}

/// Add a form's fields, numbering their widgets from 1.
fn add_fields(native: &mut dyn Native, id: ScreenId, fields: Vec<Field>) -> Result<Vec<(Field, u32)>> {
    let mut ids = Vec::new();
    for (n, field) in fields.into_iter().enumerate() {
        let row = n as u32 + 1;
        add_field(native, id, row, n, &field)?;
        ids.push((field, row));
    }
    Ok(ids)
}

/// Add `field` as widget `row`, after the `count` there are.
fn add_field(native: &mut dyn Native, id: ScreenId, row: u32, count: usize, field: &Field) -> Result<()> {
    match field {
        Field::Line { label, value, flags, .. } => native.add_text(id, row, label, value, *flags),
        Field::Choice { label, options, selected, .. } => {
            let options: Vec<&str> = options.iter().map(String::as_str).collect();
            native.add_choice(id, row, label, &options, *selected)
        }
        Field::Check { label, checked, .. } => native.add_toggle(id, row, label, *checked),
        Field::Text { value, .. } => native.add_status(id, row, value),
        Field::Button { label, .. } => native.insert_row(id, count, row, label),
    }
}

/// Change a showing form's widgets into `fields` in place: those gone removed, new
/// ones added and moved into place, values set where the app changed them. The reader keeps the
/// cursor on its field; a line being typed in keeps what was typed (the app's value is what Exit
/// puts back). Whether its fields changed, not only their values.
fn reshape(native: &mut dyn Native, screen: ScreenId, shown: &mut Vec<(Field, u32)>, fields: Vec<Field>) -> Result<bool> {
    let mut changed = false;
    for at in (0..shown.len()).rev() {
        let kept = fields.iter().any(|new| new.key() == shown[at].0.key() && same_field(&shown[at].0, new));
        if !kept {
            native.remove_row(screen, at)?;
            shown.remove(at);
            changed = true;
        }
    }
    for new in &fields {
        if !shown.iter().any(|(old, _)| old.key() == new.key()) {
            let row = shown.iter().map(|&(_, row)| row).max().unwrap_or(0) + 1;
            add_field(native, screen, row, shown.len(), new)?;
            shown.push((new.clone(), row));
            changed = true;
        }
    }
    for (to, new) in fields.iter().enumerate() {
        let Some(from) = shown.iter().position(|(old, _)| old.key() == new.key()) else { continue };
        if from != to {
            native.move_row(screen, from, to)?;
            let moved = shown.remove(from);
            shown.insert(to, moved);
            changed = true;
        }
    }
    for (at, ((old, n), new)) in shown.iter_mut().zip(fields).enumerate() {
        match (&*old, &new) {
            (Field::Line { value: a, .. }, Field::Line { value: b, .. }) if a != b => native.set_text(screen, *n, b)?,
            (Field::Choice { selected: a, .. }, Field::Choice { selected: b, .. }) if a != b => native.set_choice(screen, *n, *b)?,
            (Field::Check { checked: a, .. }, Field::Check { checked: b, .. }) if a != b => native.set_toggle(screen, *n, *b)?,
            (Field::Text { value: a, .. }, Field::Text { value: b, .. }) if a != b => native.set_status(screen, *n, b, false)?,
            (Field::Button { label: a, .. }, Field::Button { label: b, .. }) if a != b => native.label(screen, at, b)?,
            _ => {}
        }
        *old = new;
    }
    Ok(changed)
}

/// Open a live form's fields on the reader, on the field with key `at` (else the first): what it
/// shows, and the key of the field in hand.
fn open_live<A>(native: &mut dyn Native, id: ScreenId, form: &LiveForm<A>, fields: Vec<Field>, at: Option<&str>) -> Result<Opened> {
    match &form.buttons {
        Some((confirm, cancel)) => native.form_with(id, &form.title, confirm, cancel)?,
        None => native.form(id, &form.title)?,
    }
    let shown = add_fields(native, id, fields)?;
    let index = at.and_then(|key| shown.iter().position(|(field, _)| field.key() == key)).unwrap_or(0);
    if index > 0 { native.cursor(id, index)?; }
    let in_hand = shown.get(index).map(|(field, _)| field.key().to_string());
    Ok((shown, in_hand))
}

/// Whether two fields are the same widget, whatever their values.
fn same_field(old: &Field, new: &Field) -> bool {
    match (old, new) {
        (Field::Line { key: a, label: la, flags: fa, .. }, Field::Line { key: b, label: lb, flags: fb, .. }) => a == b && la == lb && fa == fb,
        (Field::Choice { key: a, label: la, options: oa, .. }, Field::Choice { key: b, label: lb, options: ob, .. }) => a == b && la == lb && oa == ob,
        (Field::Check { key: a, label: la, .. }, Field::Check { key: b, label: lb, .. }) => a == b && la == lb,
        (Field::Text { key: a, .. }, Field::Text { key: b, .. }) | (Field::Button { key: a, .. }, Field::Button { key: b, .. }) => a == b,
        _ => false,
    }
}

fn read_form(native: &dyn Native, screen: ScreenId, fields: &[(Field, u32)]) -> Result<FormValues> {
    let mut values = FormValues::default();
    for (field, id) in fields {
        let key = field.key().to_string();
        match field {
            Field::Line { .. } => { values.texts.insert(key, native.text(screen, *id)?); }
            Field::Choice { .. } => { values.choices.insert(key, native.choice(screen, *id)?); }
            Field::Check { .. } => { values.checks.insert(key, native.toggle(screen, *id)?); }
            Field::Text { .. } | Field::Button { .. } => {}
        }
    }
    Ok(values)
}

/// Bring a list's widgets from `old` to `new` with as few native calls as keep the reader's place:
/// relabel and set what changed in place; insert and remove action rows by key; rebuild only when
/// the order or the widgets change (with the row in hand put back by its key). A field's value is
/// set only when the app changed it, so typing in progress is never overwritten.
fn sync_list(native: &mut dyn Native, screen: ScreenId, old: Option<&[Shown]>, new: &[Shown],
             flags: &[bread_app::TextFlags], in_hand: Option<&str>) -> Result<()> {
    let Some(old) = old else { return rebuild(native, screen, new, flags, in_hand) };
    // The firmware relabels only action rows: a widget whose label changes is rebuilt.
    let same_shape = old.len() == new.len()
        && old.iter().zip(new).all(|(o, n)| o.key == n.key && o.same_widget(n) && (!o.widget() || o.label == n.label));
    if same_shape {
        for (index, (o, n)) in old.iter().zip(new).enumerate() {
            if o.label != n.label { native.label(screen, index, &n.label)?; }
            match (&o.shape, &n.shape) {
                (Shape::Check(a), Shape::Check(b)) if a != b => native.set_toggle(screen, n.id, *b)?,
                (Shape::Field(a), Shape::Field(b)) if a != b => native.set_text(screen, n.id, b)?,
                (Shape::Choice(_, a), Shape::Choice(_, b)) if a != b => native.set_choice(screen, n.id, *b)?,
                (Shape::Status(a, _), Shape::Status(b, announce)) if a != b => native.set_status(screen, n.id, b, *announce)?,
                (Shape::Progress { done: d, total: t, step: s, .. }, Shape::Progress { done, total, step, .. }) if (d, t, s) != (done, total, step) =>
                    native.update_progress(screen, n.id, *done, *total, if s != step { step.as_deref() } else { None })?,
                _ => {}
            }
        }
        return Ok(());
    }
    let plain = old.iter().chain(new).all(|r| !r.widget());
    let kept_old: Vec<&str> = old.iter().map(|r| r.key.as_str()).filter(|k| new.iter().any(|n| n.key == *k)).collect();
    let kept_new: Vec<&str> = new.iter().map(|r| r.key.as_str()).filter(|k| old.iter().any(|o| o.key == *k)).collect();
    // With no row staying there is no place to keep: rebuild, so the cursor starts at the top
    // (inserting into an emptied list would leave it on the last row inserted).
    if !plain || kept_old != kept_new || kept_old.is_empty() { return rebuild(native, screen, new, flags, in_hand); }
    // Same order for the rows that stay: remove the gone (from the end), insert the new (in order).
    for index in (0..old.len()).rev() {
        if !new.iter().any(|n| n.key == old[index].key) { native.remove_row(screen, index)?; }
    }
    for (index, n) in new.iter().enumerate() {
        match old.iter().find(|o| o.key == n.key) {
            None => native.insert_row(screen, index, n.id, &n.label)?,
            Some(o) if o.label != n.label => native.label(screen, index, &n.label)?,
            Some(_) => {}
        }
    }
    Ok(())
}

fn rebuild(native: &mut dyn Native, screen: ScreenId, rows: &[Shown], flags: &[bread_app::TextFlags], in_hand: Option<&str>) -> Result<()> {
    if rows.iter().all(|r| !r.widget()) {
        let labels: Vec<Row> = rows.iter().map(|r| Row::new(r.id, r.label.as_str())).collect();
        native.rows(screen, &labels)?;
    } else {
        native.rows(screen, &[])?;
        for (index, row) in rows.iter().enumerate() {
            match &row.shape {
                Shape::Plain => native.insert_row(screen, index, row.id, &row.label)?,
                Shape::Check(on) => native.add_toggle(screen, row.id, &row.label, *on)?,
                Shape::Field(value) => native.add_text(screen, row.id, &row.label, value, flags.get(index).copied().unwrap_or_default())?,
                Shape::Choice(options, selected) => {
                    let options: Vec<&str> = options.iter().map(String::as_str).collect();
                    native.add_choice(screen, row.id, &row.label, &options, *selected)?;
                }
                Shape::Status(text, _) => native.add_status(screen, row.id, text)?,
                Shape::Progress { step_row, done, total, step } => {
                    native.add_progress(screen, row.id, &row.label, *step_row)?;
                    if *done != 0 || *total != 0 || step.is_some() { native.update_progress(screen, row.id, *done, *total, step.as_deref())?; }
                }
            }
        }
    }
    if let Some(index) = in_hand.and_then(|key| rows.iter().position(|r| r.key == key)) { native.cursor(screen, index)?; }
    Ok(())
}

/// A timer's callback, as [`Ui::take_timers`] hands it out.
pub type Timer<A> = Box<dyn FnOnce(&mut A, &mut Ctx<A>)>;
