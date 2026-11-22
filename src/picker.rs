//! A file picker: the device's storages, then their folders, as list screens on the stack.
//!
//! The firmware has no file picker widget; its own apps build one from lists. This one follows
//! them: internal memory and whichever of the SD card, USB and cartridge are mounted, folders
//! before files, Exit up to the parent, and the firmware's rule for ignored files (a name that
//! starts with `.` or `~`, as `hwcommon::fileUtil::isIgnoredPath`). Labels are firmware message
//! ids, so the picker reads in the device's language.
use crate::{Ctx, Item, Once, Screen, ScreenKey, View};
use bread_app::TextFlags;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

/// Where the firmware keeps the user's files in internal memory.
pub const INTERNAL: &str = "/mnt/user/userdata";
/// Removable storages by mount point, as `Capabilities::getSupportedMountPath` lays them out.
const REMOVABLE: [(&str, &str); 4] =
    [("/mnt/sd", "Mess_SD"), ("/mnt/usb", "Mess_USB"), ("/mnt/usb-c", "Mess_USB"), ("/mnt/nls-cartridge", "Mess_Cartridge")];

const FOLDER: &str = "Mess_Folder";
const EMPTY: &str = "Mess_Empty";
const FILENAME: &str = "Mess_Filename";
const SELECT_FOLDER: &str = "Mess_SelectFolder";
const NEW_FOLDER: &str = "Mess_CommandCreateFolder";
const OVERWRITE: &str = "Mess_PasteOverwrite";
const NAME_EMPTY: &str = "Mess_FileNameCannotBeEmpty";
const FOLDER_EXISTS: &str = "Mess_FileFolderNameAlreadyExists";
const ALREADY_EXISTS: &str = "Mess_AlreadyExists";
const FAILED: &str = "Mess_Failed";

/// A storage the picker starts from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub path: PathBuf,
    /// What its row says: a message id (`Mess_SD`) or plain text.
    pub name: String,
}
impl Root {
    pub fn new(path: impl Into<PathBuf>, name: impl Into<String>) -> Root { Root { path: path.into(), name: name.into() } }
    /// The device's storages now: internal memory, then the removable ones that are mounted.
    pub fn device() -> Vec<Root> {
        let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
        let mounted = |point: &str| mounts.lines().any(|l| l.split(' ').nth(1) == Some(point));
        let mut roots = vec![Root::new(INTERNAL, "Mess_InternalMemory")];
        roots.extend(REMOVABLE.iter().filter(|(point, _)| mounted(point)).map(|(point, name)| Root::new(*point, *name)));
        roots
    }
}

/// Whether the firmware hides `name` from its file lists.
pub fn ignored(name: &str) -> bool { name.starts_with('.') || name.starts_with('~') }

/// What the picker picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// An existing file: Enter on it.
    File,
    /// A folder: its first row selects it.
    Folder,
    /// A file to write: its first row is the name, and Enter on a file takes its name (asking
    /// before overwriting).
    Save,
}

/// What to pick and where, for [`Ctx::pick`].
#[derive(Clone, Debug)]
pub struct Picker {
    pick: Pick,
    name: String,
    extensions: Vec<String>,
    start: Option<PathBuf>,
    roots: Option<Vec<Root>>,
}
impl Picker {
    fn new(pick: Pick) -> Picker { Picker { pick, name: String::new(), extensions: Vec::new(), start: None, roots: None } }
    pub fn file() -> Picker { Picker::new(Pick::File) }
    pub fn folder() -> Picker { Picker::new(Pick::Folder) }
    /// Save as `name` (the name row starts with it).
    pub fn save(name: impl Into<String>) -> Picker { Picker { name: name.into(), ..Picker::new(Pick::Save) } }
    /// Only files with these extensions (without the dot, any case). Saving adds the first to a
    /// name without one of them.
    pub fn extensions(mut self, extensions: &[&str]) -> Picker {
        self.extensions = extensions.iter().map(|e| e.trim_start_matches('.').to_lowercase()).collect(); self
    }
    /// Open in `folder` (Exit goes up through its parents to the storages). By default the
    /// picker opens in the first storage, internal memory.
    pub fn start(mut self, folder: impl Into<PathBuf>) -> Picker { self.start = Some(folder.into()); self }
    /// Pick from these storages instead of the device's.
    pub fn roots(mut self, roots: Vec<Root>) -> Picker { self.roots = Some(roots); self }

    fn shows(&self, name: &str, dir: bool) -> bool {
        !ignored(name) && (dir || match self.pick {
            Pick::Folder => false,
            Pick::File | Pick::Save => self.extensions.is_empty() || self.extensions.contains(&extension(name)),
        })
    }
    /// `name` with the first extension added, unless it has one of them.
    fn named(&self, name: &str) -> String {
        match self.extensions.first() {
            Some(first) if !self.extensions.contains(&extension(name)) => format!("{name}.{first}"),
            _ => name.to_string(),
        }
    }
    fn roots_now(&self) -> Vec<Root> { self.roots.clone().unwrap_or_else(Root::device) }
}

fn extension(name: &str) -> String {
    Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

struct Shared<A> { picker: Picker, done: Option<Once<A, Option<PathBuf>>>, base: Option<ScreenKey> }
type Share<A> = Rc<RefCell<Shared<A>>>;

/// Close the picker's screens, then tell the app.
fn finish<A>(share: &Share<A>, app: &mut A, ui: &mut Ctx<A>, path: Option<PathBuf>) {
    let (done, base) = { let mut s = share.borrow_mut(); (s.done.take(), s.base) };
    if let Some(base) = base { ui.close_screen(base); }
    if let Some(done) = done { done(app, ui, path); }
}

pub(crate) fn open<A: 'static>(ui: &mut Ctx<A>, picker: Picker, done: Once<A, Option<PathBuf>>) {
    let roots = picker.roots_now();
    let start = picker.start.clone().or_else(|| roots.first().map(|r| r.path.clone()));
    let share = Rc::new(RefCell::new(Shared { picker, done: Some(done), base: None }));
    let base = ui.push(Storages { share: share.clone() });
    share.borrow_mut().base = Some(base);
    let Some(start) = start else { return };
    let Some(root) = roots.iter().find(|r| start.starts_with(&r.path) && r.path.is_dir()) else { return };
    ui.land(root.path.to_string_lossy());
    let mut path = root.path.clone();
    ui.push(Folder::new(share.clone(), path.clone()));
    for part in start.strip_prefix(&root.path).unwrap_or(Path::new("")).components() {
        let next = path.join(part);
        if !next.is_dir() { break; }
        ui.land(part.as_os_str().to_string_lossy());
        ui.push(Folder::new(share.clone(), next.clone()));
        path = next;
    }
}

/// The storages: the picker's bottom screen. Exit on it cancels.
struct Storages<A> { share: Share<A> }
impl<A: 'static> Screen<A> for Storages<A> {
    fn view(&mut self, _app: &A) -> View<A> {
        let roots = self.share.borrow().picker.roots_now();
        let items = roots.into_iter().filter(|r| r.path.is_dir()).map(|root| {
            let share = self.share.clone();
            let path = root.path.clone();
            Item::new(root.path.to_string_lossy(), root.name)
                .open(move |_, ui| { ui.push(Folder::new(share.clone(), path.clone())); })
        }).collect();
        View::List { items, empty: EMPTY.into() }
    }
    fn closed(&mut self, app: &mut A, ui: &mut Ctx<A>) {
        let done = self.share.borrow_mut().done.take();
        if let Some(done) = done { done(app, ui, None); }
    }
}

struct Entry { name: String, dir: bool }

/// One folder. It stands while the folder is there, so removing a card closes it.
struct Folder<A> {
    share: Share<A>,
    path: PathBuf,
    listed: Option<(Option<SystemTime>, Vec<Entry>)>,
    stale: Rc<Cell<bool>>,
}
impl<A: 'static> Folder<A> {
    fn new(share: Share<A>, path: PathBuf) -> Self { Folder { share, path, listed: None, stale: Rc::new(Cell::new(false)) } }

    /// The folder's entries, read again when it changed: folders first, then by name.
    fn entries(&mut self) -> &[Entry] {
        let modified = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        let stale = self.stale.replace(false);
        if stale || modified.is_none() || !matches!(&self.listed, Some((when, _)) if *when == modified) {
            let picker = self.share.borrow().picker.clone();
            let mut entries: Vec<Entry> = std::fs::read_dir(&self.path).into_iter().flatten().flatten().filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let dir = std::fs::metadata(e.path()).map(|m| m.is_dir()).unwrap_or(false);
                picker.shows(&name, dir).then_some(Entry { name, dir })
            }).collect();
            entries.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
            self.listed = Some((modified, entries));
        }
        &self.listed.as_ref().expect("listed").1
    }
}

/// Save as `name` in `folder`, asking before overwriting a file.
fn save<A: 'static>(share: &Share<A>, app: &mut A, ui: &mut Ctx<A>, folder: &Path, name: &str) {
    let name = name.trim();
    if name.is_empty() { ui.message(NAME_EMPTY, None); return; }
    if name.contains('/') || name == "." || name == ".." { ui.message(FAILED, None); return; }
    let name = share.borrow().picker.named(name);
    let path = folder.join(&name);
    if path.is_dir() { ui.message(ALREADY_EXISTS, None); return; }
    if !path.exists() { finish(share, app, ui, Some(path)); return; }
    let share = share.clone();
    ui.confirm(OVERWRITE, move |app, ui, yes| if yes { finish(&share, app, ui, Some(path)) });
}

impl<A: 'static> Screen<A> for Folder<A> {
    fn view(&mut self, _app: &A) -> View<A> {
        let (pick, name) = { let s = self.share.borrow(); (s.picker.pick, s.picker.name.clone()) };
        let folder = self.path.clone();
        let mut items = Vec::new();
        match pick {
            Pick::File => {}
            Pick::Folder => {
                let (share, path) = (self.share.clone(), folder.clone());
                items.push(Item::new("\0select", SELECT_FOLDER).open(move |app, ui| finish(&share, app, ui, Some(path.clone()))));
            }
            Pick::Save => {
                let (share, path) = (self.share.clone(), folder.clone());
                items.push(Item::new("\0name", FILENAME).field(name, TextFlags::default(), move |app, ui, typed: String| {
                    share.borrow_mut().picker.name = typed.clone();
                    save(&share, app, ui, &path, &typed);
                }));
            }
        }
        let share = self.share.clone();
        for entry in self.entries() {
            let (share, path, name) = (share.clone(), folder.join(&entry.name), entry.name.clone());
            let item = Item::new(entry.name.as_str(), entry.name.as_str());
            items.push(if entry.dir {
                item.detail(FOLDER).open(move |_, ui| { ui.push(Folder::new(share.clone(), path.clone())); })
            } else {
                let folder = folder.clone();
                item.open(move |app, ui| match pick {
                    Pick::Save => { share.borrow_mut().picker.name = name.clone(); save(&share, app, ui, &folder, &name); }
                    _ => finish(&share, app, ui, Some(path.clone())),
                })
            });
        }
        View::List { items, empty: EMPTY.into() }
    }

    fn actions(&self, _app: &A) -> Vec<crate::Action<A>> {
        if self.share.borrow().picker.pick == Pick::File { return Vec::new(); }
        let (folder, stale) = (self.path.clone(), self.stale.clone());
        vec![crate::Action::new(NEW_FOLDER, move |_, ui| {
            let (folder, stale) = (folder.clone(), stale.clone());
            ui.ask_line(NEW_FOLDER, "", false, move |_, ui, name| {
                let Some(name) = name.map(|n| n.trim().to_string()) else { return };
                if name.is_empty() || name.contains('/') || name == "." || name == ".." { ui.message(NAME_EMPTY, None); return; }
                let path = folder.join(&name);
                if path.exists() { ui.message(FOLDER_EXISTS, None); return; }
                match std::fs::create_dir(&path) {
                    Ok(()) => { stale.set(true); ui.land(name); }
                    Err(_) => ui.message(FAILED, None),
                }
            });
        })]
    }

    fn on_top(&mut self, _app: &mut A, _ui: &mut Ctx<A>) { self.stale.set(true); }
    fn stands(&self, _app: &A) -> bool { self.path.is_dir() }
}
