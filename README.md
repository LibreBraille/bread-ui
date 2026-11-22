# bread-ui

Screens for Bread apps on HumanWare braille readers (NLS eReader 3.1.0, Braille Reader 2.6.0), in
the reader's own widgets. Built on [bread-app](https://github.com/LibreBraille/bread-app), in the
style of the Orbit and BrailleSense SDKs' `ui` layers.

An app is a stack of **screens** over its own state `A`:

- **A screen says what it shows** (`View`): a list of `Item`s, or a surface it draws itself.
  - Items are action rows, check boxes, inline text fields, choices, or rows to read.
  - Each has a key that keeps the row in hand across changes.
  - Each can have actions for the menu key.
- **After everything that happens**, meaning an event, a key or a timer, the top screen's view is
  read again and the reader's widgets are brought in line with it:
  - changed labels are relabelled in place;
  - check boxes, fields and choices are set;
  - rows come and go by key;
  - a full rebuild happens only when the order changes, and the row in hand is put back.

  A field the app didn't change is never set, so typing in progress is never overwritten.
- **Callbacks act through `Ctx`:**
  - `push`, `close`, `land` (the row in hand), `say`;
  - the firmware's dialogs: `confirm`, `choose`, `ask_line` (or its editor), `form` (read back as
    `FormValues`), `menu` with submenus (Exit goes up a level), `document`, `message`, and `wait`
    with progress;
  - timers with `after`, and `home` and `quit`.
- **`pick`** opens the file picker (`Picker::file`, `folder` or `save`), described below.
- **The menu key** offers the row in hand's actions, then the screen's.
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

### The file picker

The firmware has no file picker widget: its own apps build one from lists, and so does this.

```rust
ui.pick(Picker::save("notes").extensions(&["txt"]), |n: &mut Notes, _, path| {
    if let Some(path) = path { /* write it */ }
});
```

- **Storages:** internal memory (`/mnt/user/userdata`), then whichever of the SD card, USB and
  cartridge are mounted (`/proc/mounts`). These are the firmware's mount points
  (`Capabilities::getSupportedMountPath`).
  - The storages list is the picker's bottom screen. By default it opens in internal memory, or
    in `start`'s folder with each parent under it.
  - Exit goes up a level; Exit on the storages cancels.
- **What it lists:** folders first, then files filtered by extension. Names starting with `.` or
  `~` are left out, as the firmware's `fileUtil::isIgnoredPath` does.
  - A folder that goes away, such as a removed card, closes.
- **The three pickers:**
  - `file`: Enter on a file picks it.
  - `folder`: lists only folders; the first row selects the folder it's in.
  - `save`: the first row is the name, and the first extension is added to a name without one.
    Enter on an existing file takes its name and asks before overwriting.
  - `folder` and `save` also offer "new folder" on the menu key.
- **Labels** are firmware message ids (`Mess_InternalMemory`, `Mess_Folder` and so on), so the
  picker reads in the device's language. A row's `detail` may be a message id for the same
  reason.

`examples/tasks.rs` is a task list using all of it, including export and import through the
picker.

## Building

As for bread-app: `rustup target add armv7-unknown-linux-gnueabihf`, Zig on `PATH`,
`cargo install --locked cargo-zigbuild`, then

```sh
cargo zigbuild --release --target armv7-unknown-linux-gnueabihf.2.26 --example tasks
```

bread-app and bread-sys are private LibreBraille repositories fetched over SSH. An app also needs
the run path `/opt/lib/bread-app-runtime` and an install script that registers it with the
firmware (see bread-sys's README).

## Testing

- **`cargo test`** drives the screen layer against a recording fake of the reader (`Native`). It
  covers the sync rules, event routing, the menu key, dialogs, form values, nested menus, closing
  screens that no longer stand, surfaces, timers and landing. The picker is tested over
  temporary folders.
- **Simulator:** [bread-uitest](https://github.com/LibreBraille/bread-uitest)'s `rust-tasks`
  scenario runs `examples/tasks.rs` against the real 2.6.0 and 3.1.0 firmware.

On a 20-cell display, a check box's label and state together must fit the line, or the state moves
to the next panning segment, as the firmware's own toggles do.
