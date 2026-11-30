# bread-ui

Screens for Bread apps on HumanWare braille readers (NLS eReader 3.1.0, Braille Reader 2.6.0), in
the reader's own widgets. Built on [bread-app](https://github.com/LibreBraille/bread-app), in the
style of the Orbit and BrailleSense SDKs' `ui` layers.

An app is a stack of **screens** over its own state `A`:

- **A screen says what it shows** (`View`): a list of `Item`s, or a surface it draws itself.
  - Items are action rows, check boxes, inline text fields, choices, rows to read, status rows,
    progress rows. Any row can fold: show and hide are on the menu key and on the keys the screen
    chooses (`fold_keys`), and Enter folds too unless the row does something else on Enter.
  - Each has a key that keeps the row in hand across changes.
  - Each can have actions for the menu key.
- **After everything that happens**, meaning an event, a key or a timer, the top screen's view is
  read again and the reader's widgets are brought in line with it:
  - changed labels are relabelled in place;
  - check boxes, fields and choices are set;
  - rows come and go by key;
  - a full rebuild happens only when the order changes, and the row in hand is put back.

  A field the app didn't change is never set, so typing in progress is never overwritten.
- **A surface draws itself** (`View::Surface`, or `Screen::draw` to draw with the `Reader`):
  - its keys go to `Screen::input`, with a `Reader` that answers now: `braille` (a line in the
    display's braille, with the cell each character starts and the characters each cell belongs
    to, for a cursor and routing keys), `backtranslate_cells` (cells typed with `raw_cells`,
    translated together), `input_command` (the firmware's name for a key), and the last frame
    `drawn` (its extent, for panning);
  - a routing key pressed on an older frame than the one last drawn is dropped, a change of the
    user's braille table or grade draws it again (compare `translation_revision` with what was
    translated), and a full key queue drops its keys and redraws instead of failing;
  - the bottom screen is the app's root: a list in an app opened with `widgets`, else a surface.
- **Callbacks act through `Ctx`:**
  - `push`, `insert` (under another screen), `replace`, `close`, `land` (the row in hand);
  - `say` (interrupting), `say_after` (after what the screens say once brought up to date, such as
    the row now in hand), and `sound` (a firmware tone, such as the error tone);
  - `toast` (the firmware's notification, also from the background: text or a `Notice` with a
    sound, `log` or `flush`; it shows for the user's toast display time setting), the
    notification centre's dialogs (`system_question` and the like, below), `focus`
    (another app's activity), and `foreground` (whether the app is in it);
  - the firmware's dialogs: `confirm`, `choose`, `ask_line` (or its editor), `form` (read back as
    `FormValues`), `menu` with submenus (Exit goes up a level), `document`, `message`, and `wait`
    with progress. Each is answered once: a dialog that goes with the screen under it (closed or
    replaced) is answered as cancelled (`false`, `None`, or its `cancelled`);
  - `live_form`: the firmware's form, its fields the app's while it is open (`LiveForm`). Each
    change is told as it is made (`FormChange`: a line confirmed, an option chosen, a check
    flipped, the field in hand moved), and the fields are read again after it and the form changed
    in place: values set (a line being typed in keeps what was typed), a value the app does not
    take put back, and fields removed, added and moved, the cursor staying on its field. The
    confirm and cancel rows close it; a field's actions are on the menu key. A `Field::button`
    is an action row: Enter on it is `FormChange::Pressed` and the form stays open, so the app
    can open something over it, such as the full-screen editor for a long field, and come back
    to the form as the person left it (bread-app-runtime 0.4-6);
  - timers with `after`, and `home` and `quit`.
- **Other threads** reach the screens: `spawn` runs work on a thread and its callback on the app's
  thread; a `Sender` sends anything else back (progress, say). Either wakes the loop at once. A
  screen that is not `loaded` yet reads "loading" rather than that it is empty.
- **A screen may have its own menu tree** (`Screen::menu`, given the row in hand's key) for the
  menu key, with submenus.
- **A screen hears the row in hand move** (`Screen::moved`, or `ListScreen::on_move`): when the
  person moves, type-ahead finds a row, or a rebuild moves it, but not when the app's own `land`
  put it there.
- **Every screen is told** when the app comes to the foreground or leaves it.
- **`pick`** opens the file picker (`Picker::file`, `folder` or `save`), described below.
- **The menu key** offers the row in hand's actions, then the screen's.
- **Hot keys** run actions too, and letters typed quickly find a row (below).
- **The bottom screen** is the root list: Exit on it goes to the device's home screen and the app
  keeps running.

```rust
struct Notes { notes: Vec<String> }
let screen = ListScreen::new("no notes", |n: &Notes| {
    n.notes.iter().enumerate().map(|(i, text)| Item::new(i.to_string(), text.as_str())
        .action("delete", move |n: &mut Notes, _| { n.notes.remove(i); })).collect()
}).action("new note", |_, ui| ui.ask_line("note", "", false, |n: &mut Notes, _, text| {
    if let Some(text) = text { n.notes.push(text); }
}));
bread_ui::run(app, Notes { notes: Vec::new() }, screen)
```

### What the firmware does not have

Some things the Orbit and BrailleSense SDKs do have no place here:
- **Access letters:** the firmware's rows carry no access key; letters find rows by their start
  instead (type-ahead, below).
- **A spoken screen title:** the firmware shows and speaks rows, never a container's title.
- **A dialog's default answer, a choice's title, a line's hint:** a question starts on its text
  (so it is read), and the choice and line dialogs have nowhere for a title or hint.
- **The firmware's own words for a folded row:** there are none, so a folding row says its state
  in its detail where the rows under it do not.

The NLS eReader's firmware plays no tones (`sound`, or a toast's) and, without Cellshock's
nls-speech, says nothing.

### System dialogs

The firmware's notification centre shows these over whatever is current, this app's screens or
another app's, so an app can ask while it is in the background:

```rust
ui.system_question(Notice::new("Clear the done tasks?").answers("clear", "later"), |app, ui, yes| ..);
```

- `system_message`: a message that, unlike a toast, takes the user's keys until they dismiss it
  (a routing key); no answer.
- `system_question`: the firmware's two answers or the notice's own (`answers`); true for the
  first, false for the second, `None` if the centre refused it. `details(title, text)` adds a row
  named `title` that opens `text` to read.
- `Notice` also takes a sound, `log` and `flush` (drops the app's dialogs and toasts still
  waiting). For a reminder, `Feedback::Alert` is the centre's long beep and long vibration
  (FeedbackType 16), which the NLS eReader plays from the centre's own buzzer and vibrator although
  its firmware plays no tones; `Feedback::Code(n)` is any other FeedbackType. A system message or question goes ahead of toasts still waiting, as the firmware's
  apps' do. Each call returns a key; `close_system` closes the
  dialog if it is showing (a question then answers false).

The centre shows them one at a time, in the order asked, and its answers name the app but not the
dialog, so they are matched in that order.

### Hot keys

A row's or a screen's action can also be on a key, and a key can run something with no place on
the menu:

```rust
Item::new(id, name).action_on(Key::backspace('d'), "delete", delete)   // while the row is in hand
ListScreen::new(..).action_on(Key::enter('n'), "add task", add)        // anywhere on the screen
    .hotkey(Key::space('s'), sync)                                     // not on the menu
    .on_key(|app, ui, key| false)                                      // keys the firmware leaves
```

- **Keys** are braille chords with Space: `Key::space('r')`, `Key::enter('t')`,
  `Key::backspace('d')`, `.with_enter()` and `.with_backspace()` (Backspace and Enter together),
  `Key::chord(dots)` for any dots; also `Key::typed('r')` (a letter alone, which a list otherwise
  uses to find rows) and the thumb keys (`Key::NEXT` ...). `Display` names them ("Enter+T").
- **Space:** in computer braille, Enter or Backspace with a letter needs Space or it is typed; in
  contracted braille it may be left out. Either way it is the same key here.
- **The keys are the app's** before the firmware sees them, so they can be ones the firmware uses
  (Enter+T shows the time on its own); the screen's keys are taken whichever row is in hand, and
  one the row in hand lacks gets the firmware's invalid-key sound. The firmware keeps them while a
  text field is being edited.
- **`on_key`** gets the keys nothing in the firmware handles (no list command, not Exit, none of the
  device's global commands), in place of the invalid-key sound when it returns true.

On the NLS eReader, these chords already mean something on a list: Space with A, E, G, H, L or M;
Enter alone, or with D, E, L, P or T, and Enter with some dots (speech speed). Other models are
alike (Space+O on Brailliants; Space+M is the menu key there and Space+H the global shortcuts).

### Type-ahead

Letters typed within a second of each other find the next row starting with them: "bl" goes to
"Blueberry", and one letter again and again goes through the rows starting with it. No row starting
so plays the invalid-key sound and forgets that letter. Each cell is read with the computer braille
table of the device's language, never a contracted one, so the z cell is "z" (not "as") for someone
who reads contracted braille. Letters are matched against each row's text, ignoring case.
`ListScreen::type_ahead` changes the wait, or with `None` leaves letters to the firmware, which goes
by the first letter alone. While a text field is being edited, letters are typing.

### The file picker

`pick` opens the stock text and braille editors' own file screens, from the runtime
(bread-app-runtime 0.4-2, through bread-app's `App::pick_file`). They are built from the reader's
rows, dialogs and messages, so they look, sound and navigate like the stock editors'.

```rust
ui.pick(Picker::save("notes").extensions(&["txt"]), |n: &mut Notes, _, picked| {
    if let Some(path) = picked.path { /* write it */ }
});
```

- **Storages:** internal storage, then each USB stick or SD card, followed as they come and go.
  Exit goes up a level, and from a medium's root to the storage list, where Exit cancels.
- **What it lists:** folders first, then files in the user's file manager sort order. Names
  starting with `.` or `~` are left out, as the firmware does.
- **The three pickers:**
  - `file`: Enter on a file picks it. `extensions` filters the files, and hides names without an
    extension.
  - `folder`: lists only folders; "select folder" picks the one shown.
  - `save`: the stock Save As form, with the name being edited, "save", "cancel", "change path"
    and the destination. The extension is the first of `extensions`, or else the name's own, and
    one is needed. The picker refuses names the firmware does not allow, asks before overwriting,
    and only answers with a path on writable storage.
- **Where it opens:** where the last picker in the app was left, with the cursor on the name chosen
  there, as the stock editors do; the first time, the documents folder. `start` and `select` say
  otherwise. Saving uses it as the destination.
- **Its menu:** `manage` gives the browser the stock menu (info, rename, sort, where am I, select
  drive, delete) and its shortcut keys; `on_change` also tells the app of each rename and delete
  as it happens. `encoding` adds "select encoding", from the firmware's own list; the choice is
  in the answer, also when the picker is cancelled.
- **The answer** is bread-app's `Picked`: `path` (None when cancelled), the folder it was left in,
  the name, the encoding, and whether the file exists, was confirmed for overwriting, or is on
  removable or read-only storage. The app reads and writes the file, and shows "saved" itself.

`examples/tasks.rs` is a task list using all of it, including export and import through the
picker.

## Building

The tasks example's package is a breadpkg recipe, `pkg/bread-ui-tasks/package.yaml`:

```sh
cd pkg/bread-ui-tasks && breadpkg build
```

Its pipeline runs bread-app's `cargo bread build --example tasks`, which builds std again on
nightly for the readers' FPU, which has no NEON and no d16-d31 (Rust's prebuilt std uses them,
and they stop a program with SIGILL there), and refuses a program that still uses them. Its
`menu` and `boot` steps give it its menu row and start it at boot. To build without packaging,
see bread-sys's README.

bread-app and bread-sys are private LibreBraille repositories fetched over SSH.

## Testing

- **`cargo test`** drives the screen layer against a recording fake of the reader (`Native`). It
  covers the sync rules, event routing, the menu key, dialogs, form values, live forms, nested menus, closing
  screens that no longer stand, surfaces, timers and landing, and the requests the picker makes of
  the runtime.
- **Simulator:** [bread-uitest](https://github.com/LibreBraille/bread-uitest)'s `rust-tasks`
  scenario runs `examples/tasks.rs` against the real 2.6.0 and 3.1.0 firmware, and
  `rust-live-form` its profile, a live form. Speech the app gives `say_after` as a live form opens
  or changes shape waits until the reader has applied it, so the field's own speech doesn't cut
  it off.

On a 20-cell display, a check box's label and state together must fit the line, or the state moves
to the next panning segment, as the firmware's own toggles do.
