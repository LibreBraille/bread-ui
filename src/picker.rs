//! The file picker: the stock text and braille editors' own file screens, from the runtime
//! (bread-app-runtime 0.4-2, through `bread_app::App::pick_file`).
//!
//! The runtime builds them from the reader's rows, dialogs and messages, so they look, sound and
//! navigate like the stock editors': the storages (internal storage, then each USB stick or SD
//! card as it comes and goes), the user's file manager sort order, the browser's shortcut keys,
//! and Save As's own form. The picker only chooses a path: the app reads and writes the file.
use crate::Ctx;
use bread_app::{EncodingList, FileChange, Pick, PickMode};
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub(crate) type Changed<A> = Rc<dyn Fn(&mut A, &mut Ctx<A>, FileChange)>;

/// What to pick and where, for [`Ctx::pick`].
pub struct Picker<A> {
    mode: PickMode,
    name: String,
    extensions: Vec<String>,
    start: Option<PathBuf>,
    select: Option<String>,
    manage: bool,
    changed: Option<Changed<A>>,
    encodings: Option<(EncodingList, String)>,
}
impl<A> Clone for Picker<A> {
    fn clone(&self) -> Self {
        Picker { mode: self.mode, name: self.name.clone(), extensions: self.extensions.clone(), start: self.start.clone(),
            select: self.select.clone(), manage: self.manage, changed: self.changed.clone(), encodings: self.encodings.clone() }
    }
}
impl<A> Picker<A> {
    fn new(mode: PickMode) -> Self {
        Picker { mode, name: String::new(), extensions: Vec::new(), start: None, select: None, manage: false, changed: None, encodings: None }
    }
    /// An existing file: folders first, then files; Enter on a file picks it.
    pub fn file() -> Self { Picker::new(PickMode::Open) }
    /// A folder: "select folder" picks the one shown.
    pub fn folder() -> Self { Picker::new(PickMode::Folder) }
    /// A file to write, in the stock Save As form, named `name`. Its extension is the first of
    /// [`Picker::extensions`], or else `name`'s own; it needs one. The picker asks before
    /// overwriting, and refuses names the firmware does not allow.
    pub fn save(name: impl Into<String>) -> Self { Picker { name: name.into(), ..Picker::new(PickMode::Save) } }
    /// Only files with these extensions (without the dot, any case); a name without one is
    /// hidden. Saving adds the first to a name that does not end with it.
    pub fn extensions(mut self, extensions: &[&str]) -> Self {
        self.extensions = extensions.iter().map(|e| e.trim_start_matches('.').to_string()).filter(|e| !e.is_empty()).collect(); self
    }
    /// Open in `folder` (saving: save there). By default the picker opens where the last one in
    /// this app was left, as the stock editors do, and the first time in the documents folder.
    pub fn start(mut self, folder: impl Into<PathBuf>) -> Self { self.start = Some(folder.into()); self }
    /// Put the cursor on `name` in the folder it opens in.
    pub fn select(mut self, name: impl Into<String>) -> Self { self.select = Some(name.into()); self }
    /// The browser's menu (the menu key), as the stock editors have it: info, rename, sort, where
    /// am I, select drive and delete, and their shortcut keys.
    pub fn manage(mut self) -> Self { self.manage = true; self }
    /// [`Picker::manage`], telling `changed` of each file or folder renamed or deleted from the
    /// menu, as it happens: follow an open document to its new name, or mark it as having no file.
    pub fn on_change(mut self, changed: impl Fn(&mut A, &mut Ctx<A>, FileChange) + 'static) -> Self {
        self.manage = true;
        self.changed = Some(Rc::new(changed));
        self
    }
    /// The menu also offers "select encoding", with the cursor on `current`: text files'
    /// encodings, or with `braille` BRF files'. The choice is [`bread_app::Picked::encoding`],
    /// also when the picker is cancelled.
    pub fn encoding(mut self, current: impl Into<String>, braille: bool) -> Self {
        self.encodings = Some((if braille { EncodingList::Braille } else { EncodingList::Text }, current.into()));
        self
    }

    pub(crate) fn changed(&self) -> Option<Changed<A>> { self.changed.clone() }

    /// The request, with `last` (the folder the last picker was left in, and the name chosen)
    /// where the picker has no start of its own.
    pub(crate) fn request<'a>(&'a self, last: Option<&'a (PathBuf, String)>) -> Result<Request<'a, A>, String> {
        let (name, extension) = match self.mode {
            PickMode::Save => {
                let extension = self.extensions.first().cloned().or_else(|| own_extension(&self.name))
                    .ok_or_else(|| format!("saving {:?} needs an extension", self.name))?;
                (strip_extension(&self.name, &extension).to_string(), extension)
            }
            _ => Default::default(),
        };
        let start = self.start.as_deref().or(last.map(|(folder, _)| folder.as_path()));
        let select = self.select.as_deref().or(match (&self.start, last) { (None, Some((_, name))) if !name.is_empty() => Some(name.as_str()), _ => None });
        let filter = if self.mode == PickMode::Open { self.extensions.iter().map(String::as_str).collect() } else { Vec::new() };
        Ok(Request { picker: self, name, extension, filter, start, select })
    }
}

/// A [`Picker`] made ready for the runtime: what its [`Pick`] borrows.
pub(crate) struct Request<'a, A> {
    picker: &'a Picker<A>,
    name: String,
    extension: String,
    filter: Vec<&'a str>,
    start: Option<&'a Path>,
    select: Option<&'a str>,
}
impl<A> Request<'_, A> {
    pub(crate) fn pick(&self) -> Pick<'_> {
        let p = self.picker;
        let mut pick = match p.mode {
            PickMode::Open => Pick::open(),
            PickMode::Folder => Pick::folder(),
            PickMode::Save => Pick::save(&self.name, &self.extension),
        };
        if p.mode == PickMode::Save { pick.folder = self.start; } else { (pick.start, pick.select) = (self.start, self.select); }
        if !self.filter.is_empty() { pick.filter = Some(&self.filter); }
        pick.manage = p.manage;
        if let Some((list, current)) = &p.encodings {
            pick.encodings = Some(*list);
            pick.encoding = Some(current.as_str()).filter(|c| !c.is_empty());
        }
        pick
    }
}

fn own_extension(name: &str) -> Option<String> {
    Path::new(name).extension().map(|e| e.to_string_lossy().into_owned()).filter(|e| !e.is_empty())
}
/// `name` without `.extension` (ignoring case), as the runtime adds it back.
fn strip_extension<'a>(name: &'a str, extension: &str) -> &'a str {
    let cut = name.len().checked_sub(extension.len() + 1);
    match cut {
        Some(at) if at > 0 && name.is_char_boundary(at) && name[at..].starts_with('.') && name[at + 1..].eq_ignore_ascii_case(extension) => &name[..at],
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_strips_the_extension_the_runtime_adds_back() {
        assert_eq!(strip_extension("backup.ZIP", "zip"), "backup");
        assert_eq!(strip_extension("notes", "txt"), "notes");
        assert_eq!(strip_extension(".txt", "txt"), ".txt");
        assert_eq!(own_extension("a.tar.gz").as_deref(), Some("gz"));
        assert_eq!(own_extension("README"), None);
    }
}
