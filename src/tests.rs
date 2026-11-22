//! The screen layer against a fake reader that records what it is asked.
use crate::*;
use bread_app::{Event, Frame, Input, Presented, Result, Row, ScreenId, SurfaceFlags, TextFlags, WaitFlags, ROOT};
use std::collections::HashMap;
use std::time::Duration;

#[derive(Default)]
struct Fake {
    calls: Vec<String>,
    toggles: HashMap<u32, bool>,
    texts: HashMap<u32, String>,
    choices: HashMap<u32, usize>,
    value_text: String,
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
    fn push(&mut self, s: ScreenId) -> Result<()> { self.log(format!("push {}", s.0)) }
    fn push_surface(&mut self, s: ScreenId, f: SurfaceFlags) -> Result<()> { self.log(format!("surface {} back={}", s.0, f.can_back)) }
    fn pop(&mut self, s: ScreenId) -> Result<()> { self.log(format!("pop {}", s.0)) }
    fn present(&mut self, f: &Frame) -> Result<Presented> {
        self.log(format!("present {}", f.text))?;
        Ok(Presented { shown: true, extent: 0, occupied: 0 })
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
    fn home(&mut self) -> Result<()> { self.log("home".into()) }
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
    assert_eq!(f.take(), ["remove 0 0", "insert 0 0 A"]);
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
    fn input(&mut self, s: &mut State, _: &mut Ctx<State>, input: Input) { s.log.push(format!("{input:?}")); }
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
    assert_eq!(calls, [format!("surface {canvas} back=true"), "present at 0".to_string()]);
    ui.input(&mut f, &mut s, Input::Command(bread_app::Command::Next)).unwrap();
    assert_eq!(f.take(), ["present at 1"], "drawn again with the new state");
    ui.input(&mut f, &mut s, Input::Command(bread_app::Command::Back)).unwrap();
    assert_eq!(f.take()[0], format!("pop {canvas}"));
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
