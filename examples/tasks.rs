//! A task list in the reader's own widgets: check boxes, actions on the menu key (rename, delete),
//! and the screen's actions (add, clear done, sort with a submenu, settings in a form, a sync with
//! a wait screen, about in the document reader, export and import through the file picker). Arguments: app name, activity, service (the
//! firmware menu passes the activity); `--sdk-abi` and `--probe` check without opening a UI.
use bread_app::{App, Options, WaitFlags};
use bread_ui::{run, Ctx, Field, Item, ListScreen, MenuItem, Picker};
use std::time::Duration;

struct Task { id: u32, name: String, done: bool }
struct Tasks { tasks: Vec<Task>, next: u32, by_name: bool, owner: String }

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
    let arg = |i: usize, default: &str| args.get(i).cloned().unwrap_or_else(|| default.into());
    let app = App::open(&Options { name: arg(1, "com.humanware.app.terminal"), activity: arg(2, "1").parse().unwrap_or(1),
        service: arg(3, "com.humanware.app.terminal"), width: App::cells().or(Some(20)), widgets: true })?;
    let state = Tasks { tasks: vec![Task { id: 1, name: "water plants".into(), done: false }], next: 1, by_name: false, owner: String::new() };

    let screen = ListScreen::new("no tasks", |t: &Tasks| {
        let mut items = vec![Item::new("add", "add task").open(add_task)];
        for task in t.sorted() {
            let id = task.id;
            items.push(Item::new(id.to_string(), task.name.as_str())
                .check(task.done, move |t: &mut Tasks, _, done| {
                    if let Some(task) = t.tasks.iter_mut().find(|x| x.id == id) { task.done = done; log(format!("{} done {done}", task.name)); }
                })
                .action("rename", move |t: &mut Tasks, ui| {
                    let name = t.tasks.iter().find(|x| x.id == id).map(|x| x.name.clone()).unwrap_or_default();
                    ui.ask_line("task", name, false, move |t: &mut Tasks, _, new| {
                        if let (Some(new), Some(task)) = (new, t.tasks.iter_mut().find(|x| x.id == id)) { log(format!("renamed to {new}")); task.name = new; }
                    });
                })
                .action("delete", move |_, ui| ui.confirm("delete this task?", move |t: &mut Tasks, ui, yes| {
                    if yes { t.tasks.retain(|x| x.id != id); log("deleted"); ui.say("deleted"); }
                })));
        }
        items
    })
    .action("add task", add_task)
    .action("clear done", |_, ui| ui.confirm("clear done tasks?", |t: &mut Tasks, _, yes| if yes { t.tasks.retain(|x| !x.done); log("cleared"); }))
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
    .action("sync", |_, ui| {
        let wait = ui.wait("syncing", WaitFlags { percent: true, step: false }, None);
        for step in 1..=3u32 {
            ui.after(Duration::from_millis(400 * step as u64), move |_, ui| {
                ui.progress(wait, step, 3);
                if step == 3 { ui.end_wait(wait); ui.say("synced"); log("synced"); }
            });
        }
    })
    .action("about", |_, ui| ui.document("Tasks is a sample app for bread-ui. Each task is a check box; the menu key renames or deletes the task in hand."))
    .action("export", |_, ui| ui.pick(Picker::save("tasks").extensions(&["txt"]), |t: &mut Tasks, ui, path| {
        let Some(path) = path else { return };
        let text: String = t.tasks.iter().map(|x| format!("[{}] {}\n", if x.done { 'x' } else { ' ' }, x.name)).collect();
        match std::fs::write(&path, text) {
            Ok(()) => { log(format!("exported {}", path.display())); ui.say("exported"); }
            Err(e) => { log(format!("export failed: {e}")); ui.message("Mess_Failed", None); }
        }
    }))
    .action("import", |_, ui| ui.pick(Picker::file().extensions(&["txt"]), |t: &mut Tasks, ui, path| {
        let Some(text) = path.and_then(|p| std::fs::read_to_string(p).ok()) else { return };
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
    }));

    log("ready");
    run(app, state, screen)
}
