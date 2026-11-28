//! The screen layer against a fake reader that records what it is asked.
use crate::*;
use bread_app::{Event, Frame, Input, Presented, Result, Row, ScreenId, SurfaceFlags, SystemKind, TextFlags, WaitFlags, ROOT};
use std::collections::HashMap;
use std::time::Duration;

#[derive(Default)]
struct Fake {
    calls: Vec<String>,
    toggles: HashMap<u32, bool>,
    texts: HashMap<u32, String>,
    choices: HashMap<u32, usize>,
    value_text: String,
    foreground: bool,
    system_next: u32,
    /// The display's frame serial, and the frame the last input was pressed on.
    frame: u64,
    pressed: u64,
    revision: u32,
    extent: usize,
}
impl Fake {
    fn take(&mut self) -> Vec<String> { std::mem::take(&mut self.calls) }
    fn log(&mut self, call: String) -> Result<()> { self.calls.push(call); Ok(()) }
}
impl Native for Fake {
    fn width(&self) -> usize { 20 }
    fn rows(&mut self, s: ScreenId, rows: &[Row]) -> Result<()> {
        let labels: Vec<String> = rows.iter().map(|r| match r.label { bread_app::Text::Str(s) => s.to_string(), bread_app::Text::Id(c) => format!("{c:?}") }).collect();
        self.log(format!("rows {} {}", s.0, labels.join("|")))
    }
    fn label(&mut self, s: ScreenId, i: usize, t: &str) -> Result<()> { self.log(format!("label {} {i} {t}", s.0)) }
    fn insert_row(&mut self, s: ScreenId, i: usize, _id: u32, l: &str) -> Result<()> { self.log(format!("insert {} {i} {l}", s.0)) }
    fn remove_row(&mut self, s: ScreenId, i: usize) -> Result<()> { self.log(format!("remove {} {i}", s.0)) }
    fn move_row(&mut self, s: ScreenId, from: usize, to: usize) -> Result<()> { self.log(format!("move {} {from} {to}", s.0)) }
    fn cursor(&mut self, s: ScreenId, i: usize) -> Result<()> { self.log(format!("cursor {} {i}", s.0)) }
    fn can_back(&mut self, s: ScreenId, c: bool) -> Result<()> { self.log(format!("canback {} {c}", s.0)) }
    fn add_toggle(&mut self, s: ScreenId, _id: u32, l: &str, on: bool) -> Result<()> { self.log(format!("toggle {} {l} {on}", s.0)) }
    fn set_toggle(&mut self, s: ScreenId, _id: u32, on: bool) -> Result<()> { self.log(format!("settoggle {} {on}", s.0)) }
    fn toggle(&self, _s: ScreenId, id: u32) -> Result<bool> { Ok(self.toggles.get(&id).copied().unwrap_or(false)) }
    fn add_text(&mut self, s: ScreenId, _id: u32, l: &str, v: &str, _f: TextFlags) -> Result<()> { self.log(format!("text {} {l}={v}", s.0)) }
    fn set_text(&mut self, s: ScreenId, _id: u32, v: &str) -> Result<()> { self.log(format!("settext {} {v}", s.0)) }
    fn text(&self, _s: ScreenId, id: u32) -> Result<String> { Ok(self.texts.get(&id).cloned().unwrap_or_default()) }
    fn add_choice(&mut self, s: ScreenId, _id: u32, l: &str, o: &[&str], sel: usize) -> Result<()> { self.log(format!("choice {} {l} {} {sel}", s.0, o.join("/"))) }
    fn set_choice(&mut self, s: ScreenId, _id: u32, i: usize) -> Result<()> { self.log(format!("setchoice {} {i}", s.0)) }
    fn choice(&self, _s: ScreenId, id: u32) -> Result<usize> { Ok(self.choices.get(&id).copied().unwrap_or(0)) }
    fn add_status(&mut self, s: ScreenId, _id: u32, t: &str) -> Result<()> { self.log(format!("status {} {t}", s.0)) }
    fn set_status(&mut self, s: ScreenId, _id: u32, t: &str, a: bool) -> Result<()> { self.log(format!("setstatus {} {t} {a}", s.0)) }
    fn add_progress(&mut self, s: ScreenId, _id: u32, l: &str, step: bool) -> Result<()> { self.log(format!("progressrow {} {l} {step}", s.0)) }
    fn update_progress(&mut self, s: ScreenId, _id: u32, d: u32, t: u32, step: Option<&str>) -> Result<()> {
        self.log(format!("updateprogress {} {d}/{t} {step:?}", s.0))
    }
    fn push(&mut self, s: ScreenId) -> Result<()> { self.log(format!("push {}", s.0)) }
    fn push_surface(&mut self, s: ScreenId, f: SurfaceFlags) -> Result<()> { self.log(format!("surface {} back={} recover={}", s.0, f.can_back, f.recover_overflow)) }
    fn pop(&mut self, s: ScreenId) -> Result<()> { self.log(format!("pop {}", s.0)) }
    fn present(&mut self, f: &Frame) -> Result<Presented> {
        match f.dots { Some(dots) => self.log(format!("present {} dots {dots:?}", f.text))?, None => self.log(format!("present {}", f.text))? }
        self.frame += 1;
        Ok(Presented { shown: true, extent: self.extent, occupied: self.extent.min(20) })
    }
    fn ask(&mut self, s: ScreenId, q: &str) -> Result<()> { self.log(format!("ask {} {q}", s.0)) }
    fn ask_choice(&mut self, s: ScreenId, o: &[&str], i: usize) -> Result<()> { self.log(format!("askchoice {} {} {i}", s.0, o.join("/"))) }
    fn value(&mut self, s: ScreenId, l: &str, i: &str) -> Result<()> { self.log(format!("value {} {l}={i}", s.0)) }
    fn value_text(&self, _s: ScreenId) -> Result<String> { Ok(self.value_text.clone()) }
    fn editor(&mut self, s: ScreenId, l: &str, i: &str) -> Result<()> { self.log(format!("editor {} {l}={i}", s.0)) }
    fn editor_text(&self, _s: ScreenId) -> Result<String> { Ok(self.value_text.clone()) }
    fn form(&mut self, s: ScreenId, t: &str) -> Result<()> { self.log(format!("form {} {t}", s.0)) }
    fn document(&mut self, s: ScreenId, t: &str) -> Result<()> { self.log(format!("document {} {t}", s.0)) }
    fn message(&mut self, s: ScreenId, t: &str, _d: Option<Duration>) -> Result<()> { self.log(format!("message {} {t}", s.0)) }
    fn wait(&mut self, s: ScreenId, m: &str, _f: WaitFlags) -> Result<()> { self.log(format!("wait {} {m}", s.0)) }
    fn set_wait(&mut self, s: ScreenId, m: &str) -> Result<()> { self.log(format!("setwait {} {m}", s.0)) }
    fn progress(&mut self, s: ScreenId, d: u32, t: u32) -> Result<()> { self.log(format!("progress {} {d}/{t}", s.0)) }
    fn speak(&mut self, t: &str) -> Result<bool> { self.log(format!("say {t}")).map(|_| true) }
    fn speak_after(&mut self, t: &str) -> Result<bool> { self.log(format!("sayafter {t}")).map(|_| true) }
    fn feedback(&mut self, f: i32) -> Result<bool> { self.log(format!("sound {f}")).map(|_| true) }
    fn system(&mut self, kind: SystemKind, n: &Notice) -> Result<u32> {
        self.system_next += 1;
        self.log(format!("system {kind:?} {} {:?} {:?} {} {}", n.text, n.answers, n.details, n.sound.code(), n.flush))?;
        Ok(self.system_next)
    }
    fn system_close(&mut self, id: u32) -> Result<()> { self.log(format!("systemclose {id}")) }
    fn backtranslate(&mut self, dots: u8) -> String {
        ('a'..='z').find(|&c| Key::typed(c).dots() == Some(dots)).map(String::from).unwrap_or_default()
    }
    fn keys(&mut self, s: ScreenId, codes: &[u32], unhandled: bool) -> Result<()> {
        // Typed letters (type-ahead, on every list) are left out of the log, and a list taking only them.
        let codes: Vec<String> = codes.iter().filter(|&&c| c & !0x100ff != 0x2800).map(|c| format!("{c:#x}")).collect();
        if codes.is_empty() && !unhandled { return Ok(()); }
        self.log(format!("keys {} [{}] {unhandled}", s.0, codes.join(" ")))
    }
    fn home(&mut self) -> Result<()> { self.log("home".into()) }
    fn toast(&mut self, n: &Notice) -> Result<()> { self.log(format!("toast {} {} {} {}", n.text, n.sound.code(), n.flush, n.log)) }
    fn focus(&mut self, a: i32) -> Result<bool> { self.log(format!("focus {a}")).map(|_| true) }
    fn foreground(&self) -> bool { self.foreground }
    fn translate(&mut self, id: &str) -> String { if id == "Mess_Folder" { "folder".into() } else { id.into() } }
    fn surface(&mut self, view: u64, f: SurfaceFlags) -> Result<()> { self.log(format!("rootsurface {view} back={} recover={}", f.can_back, f.recover_overflow)) }
    fn frame_serial(&self) -> u64 { self.frame }
    fn input_frame(&self) -> u64 { self.pressed }
    fn translation_revision(&mut self) -> Result<u32> { Ok(self.revision) }
    fn lost(&mut self) -> u64 { 0 }
    fn braille(&mut self, text: &str, _computer: bool, cursor: usize) -> Result<Box<dyn Positions>> {
        Ok(Box::new(FakeBraille { cells: text.chars().map(|c| Key::typed(c).dots().unwrap_or(0)).collect(), cursor, revision: self.revision }))
    }
    fn backtranslate_cells(&self, cells: &[u8], _computer: bool) -> Result<String> {
        Ok(cells.iter().map(|&d| ('a'..='z').find(|&c| Key::typed(c).dots() == Some(d)).unwrap_or('?')).collect())
    }
    fn input_command(&mut self, context: &str) -> Result<Option<String>> { Ok(Some(format!("{context}:word"))) }
}

/// Computer braille, one cell a letter.
struct FakeBraille { cells: Vec<u8>, cursor: usize, revision: u32 }
impl Positions for FakeBraille {
    fn cells(&self) -> &[u8] { &self.cells }
    fn len(&self) -> usize { self.cells.len() }
    fn cursor_cell(&self) -> usize { self.cursor.min(self.cells.len()) }
    fn revision(&self) -> u32 { self.revision }
    fn cell_of(&mut self, index: usize) -> Result<usize> { Ok(index.min(self.cells.len())) }
    fn text_of(&mut self, cell: usize) -> Result<bread_app::TextAt> { Ok(bread_app::TextAt { index: cell, first: cell, last: cell }) }
}

/// The app state the tests drive: rows by key and label, and what callbacks did.
#[derive(Default)]
struct State { rows: Vec<(String, String)>, log: Vec<String>, check: bool, field: String, standing: bool }

fn rows_screen() -> ListScreen<State> {
    ListScreen::new("nothing", |s: &State| s.rows.iter().map(|(k, l)| Item::new(k.as_str(), l.as_str())
        .open({ let k = k.clone(); move |s: &mut State, _| s.log.push(format!("open {k}")) })).collect())
}
fn rows(keys: &[(&str, &str)]) -> Vec<(String, String)> { keys.iter().map(|(k, l)| (k.to_string(), l.to_string())).collect() }
fn started(state: &mut State, fake: &mut Fake, screen: impl Screen<State> + 'static) -> Ui<State> {
    let mut ui = Ui::new();
    ui.start(fake, state, screen).unwrap();
    ui
}
fn id_of(fake_calls: &[String], prefix: &str) -> u32 {
    fake_calls.iter().find_map(|c| c.strip_prefix(prefix)).and_then(|r| r.split(' ').next()).and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no {prefix:?} in {fake_calls:?}"))
}

#[test]
fn a_list_is_built_once_then_relabelled_in_place() {
    let (mut s, mut f) = (State { rows: rows(&[("a", "apple"), ("b", "banana")]), ..Default::default() }, Fake::default());
    let mut ui = started(&mut s, &mut f, rows_screen());
    assert_eq!(f.take(), ["canback 0 true", "rows 0 apple|banana"]);
    s.rows[1].1 = "blueberry".into();
    ui.refresh(&mut f, &mut s).unwrap();
    assert_eq!(f.take(), ["label 0 1 blueberry"]);
    ui.refresh(&mut f, &mut s).unwrap();
    assert!(f.take().is_empty(), "nothing changed, nothing done");
}

#[test]
fn rows_come_and_go_by_key_without_a_rebuild() {
    let (mut s, mut f) = (State { rows: rows(&[("a", "A"), ("b", "B"), ("c", "C")]), ..Default::default() }, Fake::default());
    let mut ui = started(&mut s, &mut f, rows_screen());
    f.take();
    s.rows = rows(&[("a", "A"), ("x", "X"), ("c", "C2")]);
    ui.refresh(&mut f, &mut s).unwrap();
    assert_eq!(f.take(), ["remove 0 1", "insert 0 1 X", "label 0 2 C2"]);
}

#[test]
fn a_reorder_rebuilds_and_keeps_the_row_in_hand() {
    let (mut s, mut f) = (State { rows: rows(&[("a", "A"), ("b", "B")]), ..Default::default() }, Fake::default());
    let mut ui = started(&mut s, &mut f, rows_screen());
    f.take();
    ui.event(&mut f, &mut s, Event::Focused { screen: ROOT, id: 2, index: Some(1) }).unwrap();   // on b
    s.rows = rows(&[("b", "B"), ("a", "A")]);
    ui.refresh(&mut f, &mut s).unwrap();
    assert_eq!(f.take(), ["rows 0 B|A", "cursor 0 0"]);
}

#[test]
fn an_empty_list_reads_its_empty_row_and_then_its_rows() {
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, rows_screen());
    assert_eq!(f.take(), ["canback 0 true", "rows 0 nothing"]);
    s.rows = rows(&[("a", "A")]);
    ui.refresh(&mut f, &mut s).unwrap();
    assert_eq!(f.take(), ["rows 0 A"], "no row stays: rebuilt, so the cursor starts at the top");
}

#[test]
fn widgets_are_built_in_order_and_fields_are_set_only_by_the_app() {
    let screen = ListScreen::new("", |s: &State| vec![
        Item::new("go", "go").open(|_, _| {}),
        Item::new("on", "sound").check(s.check, |s: &mut State, _, on| s.check = on),
        Item::new("name", "name").field(s.field.clone(), TextFlags::default(), |s: &mut State, _, v| s.field = v),
        Item::new("size", "size").choice(vec!["small".into(), "large".into()], 1, |_, _, _| {}),
    ]);
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, screen);
    assert_eq!(f.take(), ["canback 0 true", "rows 0 ", "insert 0 0 go", "toggle 0 sound false", "text 0 name=", "choice 0 size small/large 1"]);
    // The reader flips the check and commits a name: the app is told, and nothing is set back.
    f.toggles.insert(2, true);
    ui.event(&mut f, &mut s, Event::Activated { screen: ROOT, id: 2 }).unwrap();
    f.texts.insert(3, "Robin".into());
    ui.event(&mut f, &mut s, Event::Activated { screen: ROOT, id: 3 }).unwrap();
    assert!(s.check && s.field == "Robin");
    assert_eq!(f.take(), ["settoggle 0 true", "settext 0 Robin"], "only the shown state catches up");
    ui.refresh(&mut f, &mut s).unwrap();
    assert!(f.take().is_empty());
}

struct Pushed;
impl Screen<State> for Pushed {
    fn view(&mut self, _: &State) -> View<State> { View::List { items: vec![Item::new("x", "inner")], empty: String::new() } }
    fn closed(&mut self, s: &mut State, _: &mut Ctx<State>) { s.log.push("closed".into()); }
}

#[test]
fn opening_pushes_and_back_closes_to_the_list_under_it() {
    let screen = ListScreen::new("", |_: &State| vec![Item::new("a", "A").open(|_, ui| { ui.push(Pushed); })]);
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, screen);
    f.take();
    ui.event(&mut f, &mut s, Event::Activated { screen: ROOT, id: 1 }).unwrap();
    let calls = f.take();
    let pushed = id_of(&calls, "push ");
    assert_eq!(calls, [format!("push {pushed}"), format!("rows {pushed} inner")]);
    ui.event(&mut f, &mut s, Event::Back { screen: ScreenId(pushed) }).unwrap();
    assert_eq!(f.take(), [format!("pop {pushed}")]);
    assert_eq!(s.log, ["closed"]);
}

#[test]
fn back_on_the_bottom_screen_goes_home() {
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, rows_screen());
    f.take();
    ui.event(&mut f, &mut s, Event::Back { screen: ROOT }).unwrap();
    assert_eq!(f.take(), ["home"]);
}

#[test]
fn the_menu_key_offers_the_row_in_hand_then_the_screen() {
    let screen = ListScreen::new("", |_: &State| vec![Item::new("a", "A").action("rename", |s: &mut State, _| s.log.push("rename".into()))])
        .action("sort", |s: &mut State, _| s.log.push("sort".into()));
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, screen);
    f.take();
    ui.event(&mut f, &mut s, Event::Focused { screen: ROOT, id: 1, index: Some(0) }).unwrap();
    ui.event(&mut f, &mut s, Event::Menu { screen: ROOT, id: 1, index: Some(0) }).unwrap();
    let calls = f.take();
    let menu = id_of(&calls, "askchoice ");
    assert_eq!(calls, [format!("askchoice {menu} rename/sort 0")]);
    ui.event(&mut f, &mut s, Event::Answered { screen: ScreenId(menu), id: 1, value: 1 }).unwrap();
    assert_eq!(s.log, ["sort"]);
}

#[test]
fn a_question_and_a_form_answer_their_callbacks() {
    let screen = ListScreen::new("", |_: &State| vec![
        Item::new("q", "q").open(|_, ui| ui.confirm("sure?", |s: &mut State, _, yes| s.log.push(format!("sure {yes}")))),
        Item::new("f", "f").open(|_, ui| ui.form("settings", vec![
            Field::line("name", "name", "Ann"), Field::choice("size", "size", &["s", "l"], 0),
            Field::check("dark", "dark", false), Field::text("note", "a note"),
        ], |s: &mut State, _, values| {
            let v = values.expect("confirmed");
            s.log.push(format!("{} {} {}", v.text("name"), v.choice("size"), v.checked("dark")));
        })),
    ]);
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, screen);
    f.take();
    ui.event(&mut f, &mut s, Event::Activated { screen: ROOT, id: 1 }).unwrap();
    let ask = id_of(&f.take(), "ask ");
    ui.event(&mut f, &mut s, Event::Answered { screen: ScreenId(ask), id: 0, value: 1 }).unwrap();
    ui.event(&mut f, &mut s, Event::Activated { screen: ROOT, id: 2 }).unwrap();
    let calls = f.take();
    let form = id_of(&calls, "form ");
    assert_eq!(&calls[1..], [format!("text {form} name=Ann"), format!("choice {form} size s/l 0"), format!("toggle {form} dark false"), format!("status {form} a note")]);
    f.texts.insert(1, "Bo".into());
    f.choices.insert(2, 1);
    f.toggles.insert(3, true);
    ui.event(&mut f, &mut s, Event::Answered { screen: ScreenId(form), id: 0, value: 1 }).unwrap();
    assert_eq!(s.log, ["sure true", "Bo 1 true"]);
}

#[test]
fn a_menu_opens_submenus_and_exit_goes_up_a_level() {
    let screen = ListScreen::new("", |_: &State| vec![Item::new("m", "m").open(|_, ui| ui.menu(vec![
        MenuItem::new("new", |s: &mut State, _| s.log.push("new".into())),
        MenuItem::submenu("view", vec![MenuItem::new("zoom", |s: &mut State, _| s.log.push("zoom".into()))]),
    ], Some(Box::new(|s: &mut State, _, ()| s.log.push("cancelled".into())))))]);
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, screen);
    f.take();
    ui.event(&mut f, &mut s, Event::Activated { screen: ROOT, id: 1 }).unwrap();
    let first = id_of(&f.take(), "askchoice ");
    ui.event(&mut f, &mut s, Event::Answered { screen: ScreenId(first), id: 1, value: 1 }).unwrap();   // view
    let calls = f.take();
    let second = id_of(&calls, "askchoice ");
    assert_eq!(calls, [format!("askchoice {second} zoom 0")]);
    ui.event(&mut f, &mut s, Event::Closed { screen: ScreenId(second), timed_out: false }).unwrap();    // Exit: up
    let calls = f.take();
    let again = id_of(&calls, "askchoice ");
    assert_eq!(calls, [format!("askchoice {again} new/view 1")], "back on view");
    ui.event(&mut f, &mut s, Event::Closed { screen: ScreenId(again), timed_out: false }).unwrap();
    assert_eq!(s.log, ["cancelled"]);
}

struct Fragile;
impl Screen<State> for Fragile {
    fn view(&mut self, _: &State) -> View<State> { View::List { items: vec![], empty: "fragile".into() } }
    fn stands(&self, s: &State) -> bool { s.standing }
}

#[test]
fn a_screen_that_no_longer_stands_is_closed() {
    let screen = ListScreen::new("", |_: &State| vec![Item::new("a", "A").open(|s: &mut State, ui| { s.standing = true; ui.push(Fragile); })]);
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, screen);
    ui.event(&mut f, &mut s, Event::Activated { screen: ROOT, id: 1 }).unwrap();
    let pushed = id_of(&f.take(), "push ");
    s.standing = false;
    ui.refresh(&mut f, &mut s).unwrap();
    assert_eq!(f.take(), [format!("pop {pushed}")]);
}

struct Canvas;
impl Screen<State> for Canvas {
    fn view(&mut self, s: &State) -> View<State> { View::Surface(Surface { text: format!("at {}", s.log.len()), ..Surface::default() }) }
    fn input(&mut self, s: &mut State, _: &mut Ctx<State>, _: &mut Reader, input: Input) { s.log.push(format!("{input:?}")); }
}

#[test]
fn a_surface_is_drawn_and_takes_keys_and_exit_closes_it() {
    let screen = ListScreen::new("", |_: &State| vec![Item::new("c", "c").open(|_, ui| { ui.push(Canvas); })]);
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, screen);
    f.take();
    ui.event(&mut f, &mut s, Event::Activated { screen: ROOT, id: 1 }).unwrap();
    let calls = f.take();
    let canvas = id_of(&calls, "surface ");
    assert_eq!(calls, [format!("surface {canvas} back=true recover=true"), "present at 0".to_string()]);
    ui.input(&mut f, &mut s, Input::Command(bread_app::Command::Next)).unwrap();
    assert_eq!(f.take(), ["present at 1"], "drawn again with the new state");
    ui.input(&mut f, &mut s, Input::Command(bread_app::Command::Back)).unwrap();
    assert_eq!(f.take()[0], format!("pop {canvas}"));
}

/// A one-line editor on a surface: drawn from its braille with the reader, its cursor following
/// routing keys and its typed cells back-translated together.
#[derive(Default)]
struct Line { text: String, cursor: usize, braille: Option<Box<dyn Positions>> }
impl Screen<State> for Line {
    fn view(&mut self, _: &State) -> View<State> { View::Surface(Surface::default()) }
    fn draw(&mut self, _: &State, reader: &mut Reader) -> Option<Surface> {
        let revision = reader.translation_revision().ok();
        if self.braille.as_ref().map(|b| b.revision()) != revision { self.braille = None; }
        let braille = match &mut self.braille { Some(b) => b, None => self.braille.insert(reader.braille(&self.text, false, self.cursor).ok()?) };
        let mut dots = braille.cells().to_vec();
        dots.resize(reader.width(), 0);
        Some(Surface { cursor: braille.cell_of(self.cursor).ok(), dots: Some(dots), ..Surface::default() })
    }
    fn input(&mut self, s: &mut State, _: &mut Ctx<State>, reader: &mut Reader, input: Input) {
        match input {
            Input::Route(cell) => { if let Some(b) = &mut self.braille { self.cursor = b.text_of(cell).map(|at| at.first).unwrap_or(self.cursor); } }
            Input::Text(c) if ('\u{2800}'..='\u{28ff}').contains(&c) => {
                let typed = reader.backtranslate_cells(&[(c as u32 - 0x2800) as u8], false).unwrap_or_default();
                self.text.insert_str(self.cursor, &typed);
                self.cursor += typed.len();
                self.braille = None;
            }
            Input::Raw { .. } => s.log.push(reader.input_command("EditPrompt").unwrap_or_default().unwrap_or_default()),
            _ => {}
        }
        s.log.push(format!("cursor {} drawn {:?}", self.cursor, reader.drawn().map(|d| d.extent)));
    }
}

#[test]
fn a_surface_draws_with_the_reader_and_routing_keys_of_an_old_frame_are_dropped() {
    let screen = ListScreen::new("", |_: &State| vec![Item::new("l", "l").open(|_, ui| { ui.push(Line { text: "ab".into(), ..Line::default() }); })]);
    let (mut s, mut f) = (State::default(), Fake { extent: 2, ..Fake::default() });
    let mut ui = started(&mut s, &mut f, screen);
    f.take();
    ui.event(&mut f, &mut s, Event::Activated { screen: ROOT, id: 1 }).unwrap();
    let a = Key::typed('a').dots().unwrap();
    let b = Key::typed('b').dots().unwrap();
    let blank = |n: usize| std::iter::repeat_n(0u8, n);
    let line: Vec<u8> = [a, b].into_iter().chain(blank(18)).collect();
    assert_eq!(f.take()[1], format!("present  dots {line:?}"));
    // A routing key on the frame shown moves the cursor; one pressed on an older frame is dropped.
    f.pressed = f.frame;
    ui.input(&mut f, &mut s, Input::Route(1)).unwrap();
    assert_eq!(s.log, ["cursor 1 drawn Some(2)"]);
    f.pressed = f.frame - 1;
    ui.input(&mut f, &mut s, Input::Route(0)).unwrap();
    assert_eq!(s.log.len(), 1, "the old frame's routing key never arrives");
    // A typed cell goes in at the cursor, translated with the reader.
    f.pressed = f.frame;
    ui.input(&mut f, &mut s, Input::Text(char::from_u32(0x2800 + u32::from(Key::typed('x').dots().unwrap())).unwrap())).unwrap();
    assert_eq!(s.log[1], "cursor 2 drawn Some(2)");
    let x = Key::typed('x').dots().unwrap();
    let line: Vec<u8> = [a, x, b].into_iter().chain(blank(17)).collect();
    assert_eq!(f.take().last().unwrap(), &format!("present  dots {line:?}"));
    // A key named with the reader's keymap lookup.
    ui.input(&mut f, &mut s, Input::Raw { key_type: 1, state: 1, aux: 0, source: 0, value: 0 }).unwrap();
    assert_eq!(s.log[2], "EditPrompt:word");
    // A translation change (a state change) draws it again, translated again.
    f.revision += 1;
    ui.input(&mut f, &mut s, Input::State).unwrap();
    assert!(f.take().last().unwrap().starts_with("present  dots"));
}

#[test]
fn a_bottom_surface_is_the_root() {
    let (mut s, mut f) = (State::default(), Fake::default());
    let _ui = started(&mut s, &mut f, Canvas);
    let calls = f.take();
    assert!(calls[0].starts_with("rootsurface ") && calls[0].ends_with(" back=true recover=true"), "{calls:?}");
    assert_eq!(calls[1], "present at 0");
}

#[test]
fn timers_run_their_callbacks_and_land_puts_the_row_in_hand() {
    let (mut s, mut f) = (State { rows: rows(&[("a", "A"), ("b", "B")]), ..Default::default() }, Fake::default());
    let mut ui = started(&mut s, &mut f, rows_screen());
    f.take();
    ui.timer(&mut f, &mut s, Box::new(|s: &mut State, ui: &mut Ctx<State>| { s.rows[0].1 = "A2".into(); ui.land("b"); ui.say("moved"); })).unwrap();
    assert_eq!(f.take(), ["cursor 0 1", "say moved", "label 0 0 A2"]);
    ui.event(&mut f, &mut s, Event::Activated { screen: ROOT, id: 2 }).unwrap();
    assert_eq!(s.log, ["open b"]);
}

/// A folder of files for the picker, removed when dropped.
struct Tree(std::path::PathBuf);
impl Tree {
    fn new(name: &str, files: &[&str]) -> Tree {
        let root = std::env::temp_dir().join(format!("bread-ui-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for file in files {
            let path = root.join(file);
            if file.ends_with('/') { std::fs::create_dir_all(&path).unwrap(); }
            else { std::fs::create_dir_all(path.parent().unwrap()).unwrap(); std::fs::write(&path, "").unwrap(); }
        }
        Tree(root)
    }
    fn picker(&self, picker: Picker) -> Picker { picker.roots(vec![Root::new(&self.0, "Mess_InternalMemory")]) }
}
impl Drop for Tree { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

/// A bottom screen whose one row opens `picker`; what it picks goes to the log.
fn picking(picker: Picker) -> ListScreen<State> {
    ListScreen::new("", move |_: &State| {
        let picker = picker.clone();
        vec![Item::new("p", "pick").open(move |_, ui| ui.pick(picker.clone(), |s: &mut State, _, path| {
            s.log.push(path.map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).unwrap_or_else(|| "none".into()));
        }))]
    })
}
/// Open the picker: the screen ids of its storages and its first folder.
fn open_picker(ui: &mut Ui<State>, s: &mut State, f: &mut Fake) -> (Vec<String>, u32, u32) {
    f.take();
    ui.event(f, s, Event::Activated { screen: ROOT, id: 1 }).unwrap();
    let calls = f.take();
    let pushes: Vec<u32> = calls.iter().filter_map(|c| c.strip_prefix("push ")).map(|n| n.parse().unwrap()).collect();
    (calls, pushes[0], *pushes.last().unwrap())
}

#[test]
fn the_picker_opens_in_internal_memory_with_folders_first_and_picks_a_file() {
    let tree = Tree::new("file", &["b.txt", "A.TXT", "c.pdf", ".hidden.txt", "~lock.txt", "notes/", ".git/"]);
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, picking(tree.picker(Picker::file().extensions(&["txt"]))));
    let (calls, storages, folder) = open_picker(&mut ui, &mut s, &mut f);
    assert_eq!(calls, [format!("push {storages}"), format!("push {folder}"), format!("rows {folder} notes, folder|A.TXT|b.txt")],
        "ignored names and other extensions are left out; the storages are under the folder");
    ui.event(&mut f, &mut s, Event::Activated { screen: ScreenId(folder), id: 3 }).unwrap();
    assert_eq!(f.take(), [format!("pop {storages}")], "the whole picker closes, and the list under it is as it was");
    assert_eq!(s.log, ["b.txt"]);
}

#[test]
fn exit_goes_up_to_the_storages_and_exit_there_cancels() {
    let tree = Tree::new("exit", &["sub/inner.txt"]);
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, picking(tree.picker(Picker::file())));
    let (_, storages, folder) = open_picker(&mut ui, &mut s, &mut f);
    ui.event(&mut f, &mut s, Event::Activated { screen: ScreenId(folder), id: 1 }).unwrap();     // into sub
    let sub = id_of(&f.take(), "push ");
    ui.event(&mut f, &mut s, Event::Back { screen: ScreenId(sub) }).unwrap();
    ui.event(&mut f, &mut s, Event::Back { screen: ScreenId(folder) }).unwrap();
    let calls = f.take();
    assert_eq!(calls[..2], [format!("pop {sub}"), format!("pop {folder}")]);
    assert_eq!(calls[2], format!("rows {storages} Mess_InternalMemory"), "the storages read, by message id");
    assert!(s.log.is_empty());
    ui.event(&mut f, &mut s, Event::Back { screen: ScreenId(storages) }).unwrap();
    assert_eq!(s.log, ["none"]);
}

#[test]
fn saving_names_the_file_adds_the_extension_and_asks_before_overwriting() {
    let tree = Tree::new("save", &["old.txt"]);
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, picking(tree.picker(Picker::save("new").extensions(&["txt"]))));
    let (calls, _, folder) = open_picker(&mut ui, &mut s, &mut f);
    assert!(calls.contains(&format!("text {folder} Mess_Filename=new")), "{calls:?}");
    // Enter on old.txt takes its name: it exists, so the picker asks.
    ui.event(&mut f, &mut s, Event::Activated { screen: ScreenId(folder), id: 2 }).unwrap();
    let calls = f.take();
    let ask = id_of(&calls, "ask ");
    assert!(calls.contains(&format!("settext {folder} old.txt")), "the name row shows it: {calls:?}");
    ui.event(&mut f, &mut s, Event::Answered { screen: ScreenId(ask), id: 0, value: 0 }).unwrap();
    assert!(s.log.is_empty(), "no: still picking");
    // A new name, without its extension.
    f.texts.insert(1, "fresh".into());
    ui.event(&mut f, &mut s, Event::Activated { screen: ScreenId(folder), id: 1 }).unwrap();
    assert_eq!(s.log, ["fresh.txt"]);
}

#[test]
fn a_folder_picker_shows_only_folders_and_selects_the_one_it_is_in() {
    let tree = Tree::new("folder", &["a.txt", "music/", "books/"]);
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, picking(tree.picker(Picker::folder())));
    let (calls, _, folder) = open_picker(&mut ui, &mut s, &mut f);
    assert_eq!(calls.last().unwrap(), &format!("rows {folder} Mess_SelectFolder|books, folder|music, folder"));
    ui.event(&mut f, &mut s, Event::Activated { screen: ScreenId(folder), id: 3 }).unwrap();     // into music
    let music = id_of(&f.take(), "push ");
    ui.event(&mut f, &mut s, Event::Activated { screen: ScreenId(music), id: 1 }).unwrap();
    assert_eq!(s.log, ["music"]);
}

#[test]
fn the_picker_starts_deep_with_each_parent_in_hand_on_the_way_down() {
    let tree = Tree::new("start", &["a/", "b/c/d.txt", "b/x.txt"]);
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, picking(tree.picker(Picker::file().start(tree.0.join("b/c")))));
    let (calls, _, c) = open_picker(&mut ui, &mut s, &mut f);
    assert_eq!(calls.iter().filter(|c| c.starts_with("push ")).count(), 4, "storages, root, b, c: {calls:?}");
    assert_eq!(calls.last().unwrap(), &format!("rows {c} d.txt"));
    ui.event(&mut f, &mut s, Event::Back { screen: ScreenId(c) }).unwrap();
    let calls = f.take();
    let b_rows = calls.iter().find(|c| c.starts_with("rows ")).unwrap();
    assert!(b_rows.ends_with("c, folder|x.txt"), "{calls:?}");
    assert!(calls.last().unwrap().starts_with("cursor ") && calls.last().unwrap().ends_with(" 0"), "on c: {calls:?}");
}

#[test]
fn a_folder_that_goes_away_closes_like_removed_media() {
    let tree = Tree::new("gone", &["card/song.mp3"]);
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, picking(tree.picker(Picker::file())));
    let (_, _, folder) = open_picker(&mut ui, &mut s, &mut f);
    ui.event(&mut f, &mut s, Event::Activated { screen: ScreenId(folder), id: 1 }).unwrap();
    let card = id_of(&f.take(), "push ");
    std::fs::remove_dir_all(tree.0.join("card")).unwrap();
    ui.refresh(&mut f, &mut s).unwrap();
    let calls = f.take();
    assert_eq!(calls[0], format!("pop {card}"));
    assert!(calls[1..].iter().any(|c| c == &format!("rows {folder} Mess_Empty") || c == &format!("remove {folder} 0")), "{calls:?}");
}

#[test]
fn ignored_names_follow_the_firmware() {
    assert!(ignored(".config") && ignored("~$draft.docx"));
    assert!(!ignored("notes.txt") && !ignored("a.b~"));
}

#[test]
fn status_and_progress_rows_are_built_then_updated_in_place() {
    let screen = ListScreen::new("", |s: &State| vec![
        Item::new("s", "battery").detail(s.field.as_str()).status(true),
        Item::new("p", "download").progress(s.log.len() as u32, 4).step(format!("file {}", s.log.len())),
    ]);
    let (mut s, mut f) = (State { field: "full".into(), ..Default::default() }, Fake::default());
    let mut ui = started(&mut s, &mut f, screen);
    assert_eq!(f.take(), ["canback 0 true", "rows 0 ", "status 0 battery, full", "progressrow 0 download true",
        "updateprogress 0 0/4 Some(\"file 0\")"]);
    s.field = "low".into();
    s.log.push("x".into());
    ui.refresh(&mut f, &mut s).unwrap();
    assert_eq!(f.take(), ["setstatus 0 battery, low true", "updateprogress 0 1/4 Some(\"file 1\")"], "no rebuild");
}

#[test]
fn a_folding_row_toggles_on_enter_and_offers_show_or_hide() {
    let screen = ListScreen::new("", |s: &State| {
        let mut rows = vec![Item::new("f", "fruit").fold(s.check, |s: &mut State, _, open| s.check = open)];
        if s.check { rows.push(Item::new("a", "apple")); }
        rows
    });
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, screen);
    f.take();
    ui.event(&mut f, &mut s, Event::Activated { screen: ROOT, id: 1 }).unwrap();
    assert!(s.check);
    assert_eq!(f.take(), ["insert 0 1 apple"]);
    ui.event(&mut f, &mut s, Event::Focused { screen: ROOT, id: 1, index: Some(0) }).unwrap();
    ui.event(&mut f, &mut s, Event::Menu { screen: ROOT, id: 1, index: Some(0) }).unwrap();
    let calls = f.take();
    let menu = id_of(&calls, "askchoice ");
    assert_eq!(calls, [format!("askchoice {menu} Mess_Hide 0")]);
    ui.event(&mut f, &mut s, Event::Answered { screen: ScreenId(menu), id: 1, value: 0 }).unwrap();
    assert!(!s.check);
    assert_eq!(f.take(), ["remove 0 1"]);
}

struct Slow;
impl Screen<State> for Slow {
    fn view(&mut self, s: &State) -> View<State> { View::List { items: s.rows.iter().map(|(k, l)| Item::new(k.as_str(), l.as_str())).collect(), empty: "none".into() } }
    fn loaded(&self, s: &State) -> bool { s.standing }
    fn menu(&self, _: &State, _: Option<&str>) -> Option<Vec<MenuItem<State>>> {
        Some(vec![MenuItem::submenu("file", vec![MenuItem::new("save", |s: &mut State, _| s.log.push("save".into()))])])
    }
}

#[test]
fn a_list_reads_loading_until_it_is_loaded_and_a_screen_menu_replaces_actions() {
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, Slow);
    assert_eq!(f.take(), ["canback 0 true", "rows 0 Mess_Loading"], "not that it is empty");
    s.standing = true;
    ui.refresh(&mut f, &mut s).unwrap();
    assert_eq!(f.take(), ["label 0 0 none"], "the loading row becomes the empty one");
    ui.event(&mut f, &mut s, Event::Menu { screen: ROOT, id: 1, index: Some(0) }).unwrap();
    let first = id_of(&f.take(), "askchoice ");
    ui.event(&mut f, &mut s, Event::Answered { screen: ScreenId(first), id: 1, value: 0 }).unwrap();
    let second = id_of(&f.take(), "askchoice ");
    ui.event(&mut f, &mut s, Event::Answered { screen: ScreenId(second), id: 1, value: 0 }).unwrap();
    assert_eq!(s.log, ["save"]);
}

struct Named(&'static str);
impl Screen<State> for Named {
    fn view(&mut self, _: &State) -> View<State> { View::List { items: vec![Item::new("x", self.0)], empty: String::new() } }
    fn closed(&mut self, s: &mut State, _: &mut Ctx<State>) { s.log.push(format!("closed {}", self.0)); }
    fn foreground(&mut self, s: &mut State, _: &mut Ctx<State>, on: bool) { s.log.push(format!("{} {on}", self.0)); }
}

#[test]
fn insert_goes_under_the_top_and_replace_swaps_a_screen_in_place() {
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, Named("base"));
    let keys = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let k = keys.clone();
    ui.timer(&mut f, &mut s, Box::new(move |_: &mut State, ui: &mut Ctx<State>| {
        k.borrow_mut().push(ui.push(Named("a")));
        k.borrow_mut().push(ui.push(Named("b")));
    })).unwrap();
    let calls = f.take();
    let b: u32 = calls.iter().filter_map(|c| c.strip_prefix("push ")).next_back().unwrap().parse().unwrap();
    let (a_key, b_key) = (keys.borrow()[0], keys.borrow()[1]);
    // Under b, over a: b comes off the reader and goes back over the new screen.
    let k = keys.clone();
    ui.timer(&mut f, &mut s, Box::new(move |_: &mut State, ui: &mut Ctx<State>| { k.borrow_mut().push(ui.insert(Named("m"), a_key)); })).unwrap();
    let m_key = keys.borrow()[2];
    let calls = f.take();
    let (m, b2) = (b + 1, b + 2);
    assert_eq!(calls, [format!("pop {b}"), format!("push {m}"), format!("push {b2}"), format!("rows {b2} b")]);
    assert!(s.log.is_empty(), "nothing closed: {:?}", s.log);
    // Exit from b goes to m now.
    ui.event(&mut f, &mut s, Event::Back { screen: ScreenId(b2) }).unwrap();
    assert_eq!(f.take(), [format!("pop {b2}"), format!("rows {m} m")]);
    assert_eq!(s.log, ["closed b"]);
    // Replace m (on top) with n: m is closed, n shows where it was, over a.
    ui.timer(&mut f, &mut s, Box::new(move |_: &mut State, ui: &mut Ctx<State>| { ui.replace(m_key, Named("n")); })).unwrap();
    let n = b2 + 1;
    assert_eq!(f.take(), [format!("pop {m}"), format!("push {n}"), format!("rows {n} n")]);
    assert_eq!(s.log, ["closed b", "closed m"]);
    let _ = b_key;
    // Replacing the bottom screen keeps the root.
    let base = ScreenKey::first();                // the bottom screen: the first pushed
    ui.timer(&mut f, &mut s, Box::new(move |_: &mut State, ui: &mut Ctx<State>| { ui.replace(base, Named("root2")); })).unwrap();
    assert!(s.log.contains(&"closed base".to_string()));
}

#[test]
fn toasts_focus_and_the_foreground_reach_the_reader_and_every_screen() {
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, Named("base"));
    ui.timer(&mut f, &mut s, Box::new(|_: &mut State, ui: &mut Ctx<State>| { ui.push(Named("top")); ui.toast(Notice::new("hi").sound(Feedback::Boundary).flush()); ui.focus(1004); })).unwrap();
    let calls = f.take();
    assert!(calls.contains(&"toast hi 21 true false".to_string()) && calls.contains(&"focus 1004".to_string()), "{calls:?}");
    f.foreground = true;
    ui.input(&mut f, &mut s, Input::State).unwrap();
    assert_eq!(s.log, ["base true", "top true"], "bottom first");
    ui.input(&mut f, &mut s, Input::State).unwrap();
    assert_eq!(s.log.len(), 2, "told only on a change");
}

#[test]
fn speech_after_waits_for_the_screens_and_sounds_play_at_once() {
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, Named("base"));
    f.take();
    ui.timer(&mut f, &mut s, Box::new(|_: &mut State, ui: &mut Ctx<State>| {
        ui.say_after("pushed"); ui.push(Named("top")); ui.sound(Feedback::Error); ui.say("now");
    })).unwrap();
    let calls = f.take();
    let at = |what: &str| calls.iter().position(|c| c.starts_with(what)).unwrap_or_else(|| panic!("{what}: {calls:?}"));
    assert!(at("sound 6") < at("say now"), "{calls:?}");
    assert_eq!(calls.last().map(String::as_str), Some("sayafter pushed"), "after the top screen is shown: {calls:?}");
    assert!(at("rows") < at("sayafter pushed"));
}

#[test]
fn keys_are_named_as_the_firmware_gives_them() {
    assert_eq!(Key::space('r').code(), 0xf817);
    assert_eq!(Key::enter('t').code(), 0xf89e);
    assert_eq!(Key::backspace('d').with_enter().code(), 0xf8d9);
    assert_eq!(Key::chord(0xc0).to_string(), "Backspace+Enter");
    assert_eq!(Key::enter('t').to_string(), "Enter+T");
    assert_eq!(Key::space('r').to_string(), "Space+R");
    assert_eq!(Key::typed('r').code(), 0x2817);
    assert_eq!(Key::from_code(0x200_f89e), Key::enter('t'), "without Space, on the NLS eReader");
    assert_eq!(Key::from_code(0x1_2817), Key::typed('r'));
    assert_eq!(Key::enter('t').codes(), [0xf89e, 0x200_f89e]);
    assert_eq!(Key::space('r').codes(), [0xf817], "Space+letter always has Space");
    assert_eq!(Key::NEXT.to_string(), "Next");
}

#[test]
fn a_key_runs_the_row_in_hand_s_action_then_the_screen_s_then_the_catch_all() {
    let (mut s, mut f) = (State::default(), Fake::default());
    s.rows = rows(&[("a", "apple"), ("b", "banana")]);
    let screen = ListScreen::new("nothing", |s: &State| s.rows.iter().map(|(k, l)| {
        let item = Item::new(k.as_str(), l.as_str());
        if k == "a" { item.action_on(Key::backspace('d'), "delete", |s: &mut State, _| s.log.push("delete a".into())) } else { item }
    }).collect())
        .action_on(Key::enter('n'), "new", |s: &mut State, _| s.log.push("new".into()))
        .hotkey(Key::space('s'), |s: &mut State, _| s.log.push("sync".into()))
        .on_key(|s: &mut State, _, key| { s.log.push(format!("other {key}")); key == Key::typed('x') });
    let mut ui = started(&mut s, &mut f, screen);
    let calls = f.take();
    assert!(calls.contains(&"keys 0 [0xf80e 0xf859 0xf89d 0x200f859 0x200f89d] true".to_string()), "{calls:?}");
    let key = |ui: &mut Ui<State>, f: &mut Fake, s: &mut State, id: u32, code: u32| ui.event(f, s, Event::Key { screen: ROOT, id, code }).unwrap();
    key(&mut ui, &mut f, &mut s, 1, 0x200_f859);                  // Backspace+D on apple, without Space
    key(&mut ui, &mut f, &mut s, 2, 0xf859);                      // on banana: not its key
    key(&mut ui, &mut f, &mut s, 2, 0xf89d);                      // Enter+N: the screen's
    key(&mut ui, &mut f, &mut s, 1, 0xf80e);                      // Space+S: the screen's hot key
    key(&mut ui, &mut f, &mut s, 1, 0x282d);                      // a typed x: the catch-all uses it
    assert_eq!(s.log, ["delete a", "other Backspace+D", "new", "sync", "other x"]);
    assert_eq!(f.take().iter().filter(|c| c.starts_with("sound")).collect::<Vec<_>>(), ["sound 8"], "invalid key once");
    // A hot key has no place on the menu.
    ui.event(&mut f, &mut s, Event::Focused { screen: ROOT, id: 1, index: Some(0) }).unwrap();
    ui.event(&mut f, &mut s, Event::Menu { screen: ROOT, id: 1, index: Some(0) }).unwrap();
    let calls = f.take();
    assert!(calls.iter().any(|c| c.ends_with(" delete/new 0")), "menu: delete, new; no sync: {calls:?}");
}

#[test]
fn letters_typed_quickly_find_a_row_and_one_letter_again_goes_through_its_rows() {
    let (mut s, mut f) = (State::default(), Fake::default());
    s.rows = rows(&[("1", "apple"), ("2", "banana"), ("3", "Blueberry"), ("4", "bread"), ("5", "cherry")]);
    let screen = ListScreen::new("nothing", |s: &State| s.rows.iter().map(|(k, l)| Item::new(k.as_str(), l.as_str())).collect())
        .type_ahead(Some(Duration::from_millis(300)));
    let mut ui = started(&mut s, &mut f, screen);
    f.take();
    let mut row = 1;                                          // apple in hand
    let typed = |ui: &mut Ui<State>, f: &mut Fake, s: &mut State, letter: char, row: &mut u32| {
        ui.event(f, s, Event::Key { screen: ROOT, id: *row, code: Key::typed(letter).code() }).unwrap();
        let calls = f.take();
        if let Some(i) = calls.iter().find_map(|c| c.strip_prefix("cursor 0 ")) { *row = i.parse::<u32>().unwrap() + 1; }
        calls
    };
    typed(&mut ui, &mut f, &mut s, 'b', &mut row); assert_eq!(row, 2, "b: banana");
    typed(&mut ui, &mut f, &mut s, 'l', &mut row); assert_eq!(row, 3, "bl: Blueberry, whatever its case");
    std::thread::sleep(Duration::from_millis(400));
    typed(&mut ui, &mut f, &mut s, 'b', &mut row); assert_eq!(row, 4, "a pause starts again: the next b, bread");
    typed(&mut ui, &mut f, &mut s, 'b', &mut row); assert_eq!(row, 2, "b again: on through the b rows, round to banana");
    let calls = typed(&mut ui, &mut f, &mut s, 'z', &mut row);
    assert_eq!((row, calls), (2, vec!["sound 8".to_string()]), "no row starts bbz: the invalid-key sound");
    typed(&mut ui, &mut f, &mut s, 'b', &mut row); assert_eq!(row, 3, "the z is forgotten: b again");
}

#[test]
fn a_folding_row_can_open_on_enter_and_folds_on_the_screen_s_keys() {
    let (mut s, mut f) = (State::default(), Fake::default());
    let (show, hide) = (Key::space('o'), Key::backspace('o'));
    let screen = |keys: Option<(Key, Key)>| {
        let screen = ListScreen::new("nothing", |s: &State| {
            let mut rows = vec![Item::new("f", "fruit").open(|s: &mut State, _| s.log.push("open".into()))
                .fold(s.check, |s: &mut State, _, open| { s.check = open; s.log.push(format!("fold {open}")); })];
            if s.check { rows.push(Item::new("a", "apple")); }
            rows
        });
        match keys { Some((show, hide)) => screen.fold_keys(show, hide), None => screen }
    };
    let mut ui = started(&mut s, &mut f, screen(Some((show, hide))));
    assert!(f.take().contains(&"keys 0 [0xf815 0xf855 0x200f855] false".to_string()), "the fold keys are taken");
    ui.event(&mut f, &mut s, Event::Activated { screen: ROOT, id: 1 }).unwrap();
    let key = |ui: &mut Ui<State>, f: &mut Fake, s: &mut State, key: Key| ui.event(f, s, Event::Key { screen: ROOT, id: 1, code: key.code() }).unwrap();
    key(&mut ui, &mut f, &mut s, show);
    key(&mut ui, &mut f, &mut s, hide);
    assert_eq!(s.log, ["open", "fold true", "fold false"], "Enter opens; the keys fold");
    ui.event(&mut f, &mut s, Event::Focused { screen: ROOT, id: 1, index: Some(0) }).unwrap();
    ui.event(&mut f, &mut s, Event::Menu { screen: ROOT, id: 1, index: Some(0) }).unwrap();
    assert!(f.take().iter().any(|c| c.ends_with(" Mess_Show 0")), "show is on the menu too");
    // One key for both: by turns.
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, screen(Some((show, show))));
    key(&mut ui, &mut f, &mut s, show);
    key(&mut ui, &mut f, &mut s, show);
    assert_eq!(s.log, ["fold true", "fold false"]);
}

#[test]
fn system_dialogs_answer_their_callbacks_and_close_by_key() {
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, Named("base"));
    f.take();
    ui.timer(&mut f, &mut s, Box::new(|_: &mut State, ui: &mut Ctx<State>| {
        ui.system_message("Saved");
        ui.system_question(Notice::new("Delete?").answers("delete", "keep").details("Book", "A long title").flush(),
            |s: &mut State, _, yes| s.log.push(format!("delete {yes:?}")));
        let key = ui.system_question("Again?", |s: &mut State, _, yes| s.log.push(format!("again {yes:?}")));
        ui.system_question(Notice::new("Go?").sound(Feedback::Default), |s: &mut State, _, yes| s.log.push(format!("go {yes:?}")));
        ui.close_system(key);
    })).unwrap();
    assert_eq!(f.take(), [
        "system Message Saved None None 0 false",
        r#"system Question Delete? Some(("delete", "keep")) Some(("Book", "A long title")) 0 true"#,
        "system Question Again? None None 0 false",
        "system Question Go? None None 22 false",
        "systemclose 3",
    ]);
    for (id, answer) in [(2, 1), (3, 0), (4, -1)] { ui.event(&mut f, &mut s, Event::System { id, answer }).unwrap(); }
    ui.event(&mut f, &mut s, Event::System { id: 1, answer: 0 }).unwrap();    // a message's: none waits
    assert_eq!(s.log, ["delete Some(true)", "again Some(false)", "go None"]);
}

#[test]
fn other_threads_reach_the_screens_through_a_sender_and_spawn() {
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, rows_screen());
    f.take();
    let sender = ui.sender();
    std::thread::spawn(move || sender.send(|s: &mut State, _| s.rows = rows(&[("a", "from a thread")]))).join().unwrap();
    ui.timer(&mut f, &mut s, Box::new(|_: &mut State, ui: &mut Ctx<State>| {
        ui.spawn(|| 6 * 7, |s: &mut State, ui, n: i32| { s.log.push(format!("got {n}")); ui.say("done"); });
    })).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    ui.receive(&mut f, &mut s).unwrap();
    assert_eq!(s.log, ["got 42"]);
    assert_eq!(f.take(), ["say done", "rows 0 from a thread"]);
}

/// A list that logs each move of the row in hand, and its menu's row.
struct Moving;
impl Screen<State> for Moving {
    fn view(&mut self, s: &State) -> View<State> { View::List { items: s.rows.iter().map(|(k, l)| Item::new(k.as_str(), l.as_str())).collect(), empty: "none".into() } }
    fn moved(&mut self, s: &mut State, _: &mut Ctx<State>, key: Option<&str>) { s.log.push(format!("moved {key:?}")); }
    fn menu(&self, _: &State, in_hand: Option<&str>) -> Option<Vec<MenuItem<State>>> {
        let name = format!("on {}", in_hand.unwrap_or("nothing"));
        Some(vec![MenuItem::new(name.as_str(), |_: &mut State, _| {})])
    }
}

#[test]
fn a_screen_hears_the_row_in_hand_move_but_not_its_own_land() {
    let (mut s, mut f) = (State { rows: rows(&[("a", "apple"), ("b", "banana"), ("c", "cherry")]), ..Default::default() }, Fake::default());
    let mut ui = started(&mut s, &mut f, Moving);
    f.take();
    ui.event(&mut f, &mut s, Event::Focused { screen: ROOT, id: 1, index: Some(0) }).unwrap();
    ui.event(&mut f, &mut s, Event::Focused { screen: ROOT, id: 1, index: Some(0) }).unwrap();
    ui.event(&mut f, &mut s, Event::Focused { screen: ROOT, id: 2, index: Some(1) }).unwrap();
    assert_eq!(s.log, ["moved Some(\"a\")", "moved Some(\"b\")"], "once per change");
    ui.timer(&mut f, &mut s, Box::new(|_: &mut State, ui: &mut Ctx<State>| ui.land("c"))).unwrap();
    ui.event(&mut f, &mut s, Event::Focused { screen: ROOT, id: 3, index: Some(2) }).unwrap();   // the firmware follows
    assert_eq!(s.log.len(), 2, "not the app's own land: {:?}", s.log);
    ui.event(&mut f, &mut s, Event::Key { screen: ROOT, id: 3, code: Key::typed('a').code() }).unwrap();
    assert_eq!(s.log[2], "moved Some(\"a\")", "type-ahead");
    f.take();
    ui.event(&mut f, &mut s, Event::Menu { screen: ROOT, id: 1, index: Some(0) }).unwrap();
    assert!(f.take().iter().any(|c| c.starts_with("askchoice ") && c.contains("on a")), "the menu knows the row in hand");
    s.rows.clear();
    ui.refresh(&mut f, &mut s).unwrap();
    ui.event(&mut f, &mut s, Event::Focused { screen: ROOT, id: 4, index: Some(0) }).unwrap();   // the empty row
    assert_eq!(s.log.last().map(String::as_str), Some("moved None"), "emptied");
}

#[test]
fn feedback_codes() {
    assert_eq!((Feedback::Alert.code(), Feedback::Code(3).code(), Feedback::Default.code()), (16, 3, 22));
}

#[test]
fn a_dialog_closed_with_the_screen_under_it_is_answered_as_cancelled() {
    let (mut s, mut f) = (State::default(), Fake::default());
    let mut ui = started(&mut s, &mut f, rows_screen());
    ui.timer(&mut f, &mut s, Box::new(|_: &mut State, ui: &mut Ctx<State>| {
        ui.push(Named("top"));
        ui.confirm("delete?", |s: &mut State, _, yes| s.log.push(format!("confirm {yes}")));
    })).unwrap();
    ui.timer(&mut f, &mut s, Box::new(|_: &mut State, ui: &mut Ctx<State>| {
        ui.form("details", vec![], |s: &mut State, _, values| s.log.push(format!("form {}", values.is_some())));
    })).unwrap();
    s.log.clear();
    ui.timer(&mut f, &mut s, Box::new(|_: &mut State, ui: &mut Ctx<State>| ui.close())).unwrap();
    assert_eq!(s.log, ["closed top", "form false", "confirm false"], "the screen, then its dialogs, the latest first");
    ui.timer(&mut f, &mut s, Box::new(|_: &mut State, ui: &mut Ctx<State>| ui.close())).unwrap();
    assert_eq!(s.log.len(), 3, "answered once");
}

/// A live form's app state: the values it keeps, and whether it refuses dark mode.
#[derive(Default)]
struct Settings { name: String, size: usize, dark: bool, refuse_dark: bool, refusal: Option<String>, extra: bool, open: bool, log: Vec<String> }

fn settings_fields(s: &Settings) -> Vec<Field> {
    let mut fields = Vec::new();
    if let Some(refusal) = &s.refusal { fields.push(Field::text("refusal", refusal)); }
    fields.push(Field::line("name", "name", &s.name));
    fields.push(Field::choice("size", "size", &["s", "l"], s.size));
    fields.push(Field::check("dark", "dark", s.dark));
    if s.extra { fields.push(Field::line("extra", "extra", "")); }
    fields
}
fn settings_form() -> LiveForm<Settings> {
    LiveForm::new("settings", settings_fields)
        .buttons("save", "cancel")
        .on_change(|s: &mut Settings, _, change| {
            s.log.push(format!("{change:?}"));
            match change {
                FormChange::Line { key, value } if key == "name" => s.name = value,
                FormChange::Choice { key, index } if key == "size" => s.size = index,
                FormChange::Check { key, checked } if key == "dark" => {
                    if s.refuse_dark { s.refusal = Some("no dark mode".into()) } else { s.dark = checked }
                }
                _ => {}
            }
        })
        .on_confirm(|s: &mut Settings, _| s.log.push("saved".into()))
        .on_cancel(|s: &mut Settings, _| s.log.push("cancelled".into()))
        .stands(|s: &Settings| s.open)
        .actions(|_: &Settings, key| vec![Action::new(format!("clear {key}"), |s: &mut Settings, _| s.log.push("clear".into()))])
}
struct Blank;
impl Screen<Settings> for Blank { fn view(&mut self, _: &Settings) -> View<Settings> { View::List { items: Vec::new(), empty: "blank".into() } } }

/// The form opened over a blank screen: the app, the fake, the ui and the form's screen.
fn open_settings(s: Settings, focus: Option<&str>) -> (Settings, Fake, Ui<Settings>, u32) {
    let (mut s, mut f) = (Settings { open: true, ..s }, Fake::default());
    let mut ui = Ui::new();
    ui.start(&mut f, &mut s, Blank).unwrap();
    f.take();
    let focus = focus.map(String::from);
    ui.timer(&mut f, &mut s, Box::new(move |_: &mut Settings, ui: &mut Ctx<Settings>| {
        let form = settings_form();
        ui.live_form(match focus { Some(key) => form.focus(key), None => form });
    })).unwrap();
    let form = id_of(&f.calls, "form ");
    (s, f, ui, form)
}

#[test]
fn a_live_form_reports_each_change_as_it_happens() {
    let (mut s, mut f, mut ui, form) = open_settings(Settings { name: "ann".into(), ..Default::default() }, None);
    assert_eq!(f.take(), [format!("form {form} settings"), format!("text {form} name=ann"), format!("choice {form} size s/l 0"), format!("toggle {form} dark false")]);
    f.texts.insert(1, "bo".into());
    ui.event(&mut f, &mut s, Event::Activated { screen: ScreenId(form), id: 1 }).unwrap();
    ui.event(&mut f, &mut s, Event::Focused { screen: ScreenId(form), id: 2, index: Some(1) }).unwrap();
    f.choices.insert(2, 1);
    ui.event(&mut f, &mut s, Event::Activated { screen: ScreenId(form), id: 2 }).unwrap();
    assert_eq!(s.log, [r#"Line { key: "name", value: "bo" }"#, r#"Focus { key: "size" }"#, r#"Choice { key: "size", index: 1 }"#]);
    assert_eq!((s.name.as_str(), s.size), ("bo", 1));
    assert!(f.take().is_empty(), "what the reader shows already, nothing set");
    ui.event(&mut f, &mut s, Event::Focused { screen: ScreenId(form), id: 2, index: Some(1) }).unwrap();
    assert_eq!(s.log.len(), 3, "the same field again is no move");
}

#[test]
fn a_live_form_is_changed_in_place_and_puts_back_what_the_app_refuses() {
    let (mut s, mut f, mut ui, form) = open_settings(Settings { refuse_dark: true, ..Default::default() }, None);
    f.take();
    s.size = 1;
    ui.refresh(&mut f, &mut s).unwrap();
    assert_eq!(f.take(), [format!("setchoice {form} 1")]);
    // A line is set in place: the runtime keeps what is being typed.
    s.name = "cy".into();
    ui.refresh(&mut f, &mut s).unwrap();
    assert_eq!(f.take(), [format!("settext {form} cy")]);
    // Refused: the refusal line is added and moved to the top, and the check put back.
    ui.event(&mut f, &mut s, Event::Focused { screen: ScreenId(form), id: 3, index: Some(2) }).unwrap();
    f.toggles.insert(3, true);
    ui.event(&mut f, &mut s, Event::Activated { screen: ScreenId(form), id: 3 }).unwrap();
    assert_eq!(f.take(), [format!("status {form} no dark mode"), format!("move {form} 3 0"), format!("settoggle {form} false")]);
    // A field added: speech waits for the reader to apply it.
    ui.timer(&mut f, &mut s, Box::new(|s: &mut Settings, ui: &mut Ctx<Settings>| { s.extra = true; ui.say_after("one more"); })).unwrap();
    assert_eq!(f.take(), [format!("text {form} extra=")]);
    let (_, run) = ui.take_timers().into_iter().next().expect("waits");
    ui.timer(&mut f, &mut s, run).unwrap();
    assert_eq!(f.take(), ["sayafter one more"]);
    // Only a value set: said straight away.
    ui.timer(&mut f, &mut s, Box::new(|s: &mut Settings, ui: &mut Ctx<Settings>| { s.size = 0; ui.say_after("small"); })).unwrap();
    assert_eq!(f.take(), [format!("setchoice {form} 0"), "sayafter small".to_string()]);
    s.refusal = None;
    ui.refresh(&mut f, &mut s).unwrap();
    assert_eq!(f.take(), [format!("remove {form} 0")]);
    // Events go on from the same form, its widgets keeping their ids.
    f.texts.insert(5, "x".into());
    ui.event(&mut f, &mut s, Event::Activated { screen: ScreenId(form), id: 5 }).unwrap();
    assert_eq!(s.log.last().unwrap(), r#"Line { key: "extra", value: "x" }"#);
    assert_eq!(f.take(), [format!("settext {form} ")], "not kept by the app: put back");
    ui.event(&mut f, &mut s, Event::Answered { screen: ScreenId(form), id: 0, value: 1 }).unwrap();
    assert_eq!(s.log.last().unwrap(), "saved");
    s.name = "dee".into();
    ui.refresh(&mut f, &mut s).unwrap();
    assert!(f.take().is_empty(), "answered: closed");
}

#[test]
fn speech_for_after_a_live_form_opens_waits_for_the_reader_to_show_it() {
    let (mut s, mut f) = (Settings { open: true, ..Default::default() }, Fake::default());
    let mut ui = Ui::new();
    ui.start(&mut f, &mut s, Blank).unwrap();
    ui.timer(&mut f, &mut s, Box::new(|_: &mut Settings, ui: &mut Ctx<Settings>| {
        ui.live_form(settings_form());
        ui.say_after("refused before");
    })).unwrap();
    assert!(!f.take().iter().any(|c| c.starts_with("sayafter")));
    let (_, run) = ui.take_timers().into_iter().next().expect("waits");
    ui.timer(&mut f, &mut s, run).unwrap();
    assert_eq!(f.take(), ["sayafter refused before"]);
}

#[test]
fn a_live_form_opens_on_its_focus_and_closes_when_it_no_longer_stands() {
    let (mut s, mut f, mut ui, form) = open_settings(Settings::default(), Some("dark"));
    assert_eq!(f.take().last().unwrap(), &format!("cursor {form} 2"));
    s.extra = true;
    s.open = false;
    ui.refresh(&mut f, &mut s).unwrap();
    assert_eq!(f.take(), [format!("pop {form}")], "closed, told nothing");
    assert!(s.log.is_empty());
}

#[test]
fn a_live_form_is_cancelled_by_exit_or_the_screen_under_it() {
    let (mut s, mut f, mut ui, form) = open_settings(Settings::default(), None);
    ui.event(&mut f, &mut s, Event::Answered { screen: ScreenId(form), id: 0, value: 0 }).unwrap();
    assert_eq!(s.log, ["cancelled"]);
    let (mut s, mut f, mut ui, _) = open_settings(Settings::default(), None);
    ui.timer(&mut f, &mut s, Box::new(|_: &mut Settings, ui: &mut Ctx<Settings>| { ui.push(Blank); })).unwrap();
    ui.timer(&mut f, &mut s, Box::new(|_: &mut Settings, ui: &mut Ctx<Settings>| {
        ui.live_form(settings_form());
    })).unwrap();
    ui.timer(&mut f, &mut s, Box::new(|_: &mut Settings, ui: &mut Ctx<Settings>| ui.close())).unwrap();
    assert_eq!(s.log, ["cancelled"], "the form over the closed screen, not the one under it");
}

#[test]
fn a_live_form_offers_a_fields_actions_on_the_menu_key_and_changes_under_them() {
    let (mut s, mut f, mut ui, form) = open_settings(Settings::default(), None);
    f.take();
    ui.event(&mut f, &mut s, Event::Menu { screen: ScreenId(form), id: 2, index: Some(1) }).unwrap();
    let calls = f.take();
    let menu = id_of(&calls, "askchoice ");
    assert_eq!(calls, [format!("askchoice {menu} clear size 0")]);
    s.extra = true;
    ui.refresh(&mut f, &mut s).unwrap();
    assert_eq!(f.take(), [format!("text {form} extra=")], "changed while its menu is open over it");
    ui.event(&mut f, &mut s, Event::Answered { screen: ScreenId(menu), id: 0, value: 0 }).unwrap();
    assert_eq!(s.log, ["clear"]);
    assert!(!f.take().iter().any(|c| c.starts_with("pop") || c.starts_with("form")), "the same form");
}

#[test]
fn a_live_form_closed_by_the_app_is_told_nothing() {
    let (mut s, mut f, mut ui, form) = open_settings(Settings::default(), None);
    f.take();
    // A second form, closed by its key straight away.
    ui.timer(&mut f, &mut s, Box::new(|_: &mut Settings, ui: &mut Ctx<Settings>| {
        let key = ui.live_form(settings_form());
        ui.close_form(key);
    })).unwrap();
    let calls = f.take();
    let second = id_of(&calls, "form ");
    assert_eq!(calls.last().unwrap(), &format!("pop {second}"));
    assert!(second != form && s.log.is_empty());
}
