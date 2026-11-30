//! A task list in the reader's own widgets: check boxes, actions on the menu key (rename, delete),
//! and the screen's actions (add, clear done, sort with a submenu, settings in a form, a sync on a
//! thread of its own behind a wait screen, about in the document reader, export and import through
//! the file picker, a reminder toast, a reminder question from the notification centre a little
//! later, over whatever app is current; a profile in a live form, its changes applied as they are
//! made and a name refused on the form itself). Keys: Enter+N adds a task; Enter+R renames and Backspace+D
//! deletes the task in hand; letters typed quickly find a row. "deleted" is said after the row that
//! takes the deleted one's place; clearing with none done plays the error tone. The tasks load on
//! a thread (the list reads "loading" until they arrive). A summary row opens the counts on Enter
//! and folds on Enter+O and Enter+C (or the menu key) to a status row and, while syncing, a
//! progress row. The app logs coming to the foreground and leaving it. Arguments: app name,
//! activity, service (the firmware menu passes the activity); `--sdk-abi` and `--probe` check
//! without opening a UI.
use bread_app::{App, Options, WaitFlags};
use bread_ui::{run, Ctx, Feedback, Field, FormChange, Item, Key, ListScreen, LiveForm, MenuItem, Notice, Picker};
use std::time::Duration;

struct Task { id: u32, name: String, done: bool }
struct Tasks {
    tasks: Vec<Task>, next: u32, by_name: bool, owner: String, about: String,
    loading: bool, loaded: bool, summary: bool, syncing: Option<(u32, u32)>,
    /// The profile form's refusal, while it has one.
    refusal: Option<String>,
}

fn log(what: impl AsRef<str>) { eprintln!("tasks: {}", what.as_ref()); }

impl Tasks {
    fn add(&mut self, ui: &mut Ctx<Tasks>, name: String) {
        self.next += 1;
        self.tasks.push(Task { id: self.next, name: name.clone(), done: false });
        ui.land(self.next.to_string());
        log(format!("added {name}"));
    }
    fn sorted(&self) -> Vec<&Task> {
        let mut tasks: Vec<&Task> = self.tasks.iter().collect();
        if self.by_name { tasks.sort_by_key(|t| t.name.to_lowercase()); }
        tasks
    }
}

fn add_task(_: &mut Tasks, ui: &mut Ctx<Tasks>) {
    ui.ask_line("task", "", false, |t: &mut Tasks, ui, name| if let Some(name) = name.filter(|n| !n.is_empty()) { t.add(ui, name) });
}

fn main() -> bread_app::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--sdk-abi") => { println!("{}", App::sdk_abi()); return Ok(()); }
        Some("--probe") => std::process::exit(if App::probe() { 0 } else { 3 }),
        _ => {}
    }
    // From its menu row (bread-menu's launcher passes its name and D-Bus name), or NAME ACTIVITY SERVICE.
    let arg = |i: usize, default: &str| args.get(i).cloned().unwrap_or_else(|| default.into());
    let options = Options::from_env().unwrap_or_else(|| Options { name: arg(1, "com.humanware.app.terminal"),
        activity: arg(2, "1").parse().unwrap_or(1), service: arg(3, "com.humanware.app.terminal"), width: None, widgets: false });
    let app = App::open(&Options { width: App::cells().or(Some(20)), widgets: true, ..options })?;
    let state = Tasks { tasks: Vec::new(), next: 0, by_name: false, owner: String::new(), about: String::new(),
        loading: false, loaded: false, summary: false, syncing: None, refusal: None };

    let screen = ListScreen::new("no tasks", |t: &Tasks| {
        let mut items = vec![Item::new("add", "add task").open(add_task)];
        for task in t.sorted() {
            let id = task.id;
            items.push(Item::new(id.to_string(), task.name.as_str())
                .check(task.done, move |t: &mut Tasks, _, done| {
                    if let Some(task) = t.tasks.iter_mut().find(|x| x.id == id) { task.done = done; log(format!("{} done {done}", task.name)); }
                })
                .action_on(Key::enter('r'), "rename", move |t: &mut Tasks, ui| {
                    let name = t.tasks.iter().find(|x| x.id == id).map(|x| x.name.clone()).unwrap_or_default();
                    ui.ask_line("task", name, false, move |t: &mut Tasks, _, new| {
                        if let (Some(new), Some(task)) = (new, t.tasks.iter_mut().find(|x| x.id == id)) { log(format!("renamed to {new}")); task.name = new; }
                    });
                })
                .action_on(Key::backspace('d'), "delete", move |_, ui| ui.confirm("delete this task?", move |t: &mut Tasks, ui, yes| {
                    if yes { t.tasks.retain(|x| x.id != id); log("deleted"); ui.say_after("deleted"); }
                })));
        }
        let done = t.tasks.iter().filter(|x| x.done).count();
        let counts = format!("{} tasks, {done} done", t.tasks.len());
        items.push(Item::new("summary", "summary").open(move |_, ui| ui.document(counts.clone()))
            .fold(t.summary, |t: &mut Tasks, _, open| { t.summary = open; log(format!("summary {open}")); }));
        if t.summary {
            items.push(Item::new("count", format!("{done} of {} done", t.tasks.len())).status(true));
            if let Some((step, total)) = t.syncing { items.push(Item::new("sync", "sync").progress(step, total)); }
        }
        items
    })
    .loaded(|t: &Tasks| t.loaded)
    .fold_keys(Key::enter('o'), Key::enter('c'))
    // Load the tasks on a thread (here a pause standing in for reading them), the first time.
    .on_top(|t: &mut Tasks, ui| if !t.loading {
        t.loading = true;
        ui.spawn(|| { std::thread::sleep(Duration::from_millis(300)); vec!["water plants".to_string()] }, |t: &mut Tasks, _, names| {
            for name in names { t.next += 1; t.tasks.push(Task { id: t.next, name, done: false }); }
            t.loaded = true;
            log("loaded");
        });
    })
    .foreground(|_, _, on| log(format!("foreground {on}")))
    .action_on(Key::enter('n'), "add task", add_task)
    .action("clear done", |t: &mut Tasks, ui| if t.tasks.iter().any(|x| x.done) {
        ui.confirm("clear done tasks?", |t: &mut Tasks, _, yes| if yes { t.tasks.retain(|x| !x.done); log("cleared"); });
    } else { ui.sound(Feedback::Error); ui.say("no tasks done"); log("nothing to clear"); })
    .action("sort", |_, ui| ui.menu(vec![MenuItem::submenu("by", vec![
        MenuItem::new("order added", |t: &mut Tasks, _| { t.by_name = false; log("sorted by order"); }),
        MenuItem::new("name", |t: &mut Tasks, _| { t.by_name = true; log("sorted by name"); }),
    ])], None))
    .action("settings", |t: &mut Tasks, ui| ui.form("settings", vec![
        Field::line("owner", "owner", &t.owner), Field::check("names", "sort by name", t.by_name),
    ], |t: &mut Tasks, _, values| if let Some(v) = values {
        t.owner = v.text("owner").to_string(); t.by_name = v.checked("names");
        log(format!("settings {} {}", t.owner, t.by_name));
    }))
    // The work runs on a thread of its own and sends its progress back.
    .action("sync", |_, ui| {
        let wait = ui.wait("syncing", WaitFlags { percent: true, step: false }, None);
        let sender = ui.sender();
        ui.spawn(move || for step in 1..=3u32 {
            std::thread::sleep(Duration::from_millis(400));
            sender.send(move |t: &mut Tasks, ui| { t.syncing = Some((step, 3)); ui.progress(wait, step, 3); });
        }, move |t: &mut Tasks, ui, ()| { t.syncing = None; ui.end_wait(wait); ui.say("synced"); log("synced"); });
    })
    .action("about", |_, ui| ui.document("Tasks is a sample app for bread-ui. Each task is a check box; the menu key renames or deletes the task in hand."))
    .action("export", |_, ui| ui.pick(Picker::save("tasks").extensions(&["txt"]), |t: &mut Tasks, ui, picked| {
        let Some(path) = picked.path else { return };
        let text: String = t.tasks.iter().map(|x| format!("[{}] {}\n", if x.done { 'x' } else { ' ' }, x.name)).collect();
        match std::fs::write(&path, text) {
            Ok(()) => { log(format!("exported {}", path.display())); ui.say("exported"); }
            Err(e) => { log(format!("export failed: {e}")); ui.message("Mess_Failed", None); }
        }
    }))
    .action("import", |_, ui| ui.pick(Picker::file().extensions(&["txt"]).manage(), |t: &mut Tasks, ui, picked| {
        let Some(text) = picked.path.and_then(|p| std::fs::read_to_string(p).ok()) else { return };
        let mut count = 0;
        for line in text.lines() {
            let (done, name) = match line.get(..4) { Some("[x] ") => (true, &line[4..]), Some("[ ] ") => (false, &line[4..]), _ => (false, line) };
            if name.trim().is_empty() { continue; }
            t.next += 1;
            t.tasks.push(Task { id: t.next, name: name.trim().to_string(), done });
            count += 1;
        }
        log(format!("imported {count}"));
        ui.say(format!("imported {count}"));
    }))
    .action("remind", |t: &mut Tasks, ui| {
        let left = t.tasks.iter().filter(|x| !x.done).count();
        ui.toast(Notice::new(format!("{left} tasks left")).sound(Feedback::Default));
        log(format!("reminded {left}"));
    })
    // A question from the notification centre a little later, over whatever app is current then;
    // closed if nobody answers it in 20 seconds.
    .action("remind later", |_, ui| ui.after(Duration::from_secs(3), |t: &mut Tasks, ui| {
        let left = t.tasks.iter().filter(|x| !x.done).count();
        // It replaces the app's toasts still waiting there (flush).
        let key = ui.system_question(Notice::new(format!("{left} tasks left. Clear the done ones?")).answers("clear", "later").flush(),
            |t: &mut Tasks, _, clear| {
                if clear == Some(true) { t.tasks.retain(|x| !x.done); }
                log(format!("reminder answered {clear:?}"));
            });
        log("reminder asked");
        ui.after(Duration::from_secs(20), move |_, ui| { ui.close_system(key); log("reminder closed"); });
    }))
    // A live form: each change is applied as it is made. "nobody" is refused: the name is put back
    // and the refusal stays on the form, above its fields, until a name is taken.
    .action("profile", |t: &mut Tasks, ui| {
        t.refusal = None;
        ui.live_form(LiveForm::new("profile", |t: &Tasks| {
            let mut fields = Vec::new();
            if let Some(refusal) = &t.refusal { fields.push(Field::text("refusal", refusal)); }
            fields.push(Field::line("owner", "owner", &t.owner));
            fields.push(Field::check("names", "sort by name", t.by_name));
            // An action row: Enter opens the full-screen editor over the form, which stays.
            fields.push(Field::button("about", &if t.about.is_empty() { "about".to_string() } else { format!("about: {}", t.about.replace('\n', " / ")) }));
            fields
        })
        .buttons("done", "close")
        .on_change(|t: &mut Tasks, ui, change| {
            log(format!("profile {change:?}"));
            match change {
                // Said after the field the form is on.
                FormChange::Line { value, .. } if value == "nobody" => {
                    t.refusal = Some("nobody is not a name".into());
                    ui.say_after("nobody is not a name");
                }
                FormChange::Line { value, .. } => { t.owner = value; t.refusal = None; }
                FormChange::Check { checked, .. } => t.by_name = checked,
                FormChange::Pressed { .. } => ui.ask_line("about", t.about.clone(), true, |t: &mut Tasks, _, text| {
                    if let Some(text) = text { log(format!("profile about {text:?}")); t.about = text; }
                }),
                _ => {}
            }
        })
        // On the menu key, on a reader whose runtime reports it on forms.
        .actions(|_: &Tasks, key| if key == "owner" {
            vec![bread_ui::Action::new("clear owner", |t: &mut Tasks, _| { t.owner.clear(); log("profile owner cleared"); })]
        } else { Vec::new() })
        .on_confirm(|t: &mut Tasks, _| log(format!("profile done {} {}", t.owner, t.by_name)))
        .on_cancel(|_, _| log("profile closed")));
    });

    log("ready");
    run(app, state, screen)
}
