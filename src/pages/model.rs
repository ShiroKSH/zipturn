use anyhow::{Context as _, Result};
use gpui::{Context, FocusHandle, KeyDownEvent, ScrollStrategy, UniformListScrollHandle, Window};
use rfd::FileDialog;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, TryRecvError},
    },
};
use zipturn::{
    entities::{Archive, EXTENSIONS, is_archive, needs_password},
    features::{
        Plan, Preview, Undo, can_open, create, create_project, drag,
        listing::{Listing, Sort},
        preview, save_entry,
    },
    shared::{Job, Lang, shell, short_error, transfer},
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Modal {
    Create,
    Replace,
    Undo,
    Help,
    Shell,
    Extract,
    Password,
    Preview,
}
#[derive(Clone, Copy)]
pub(super) enum Cmd {
    Open,
    Shell,
    Register,
    Defaults,
    Password,
    Test,
    Export(bool),
    Click(usize),
    Flat,
    Up(usize),
    Start,
    Back,
    Inspect,
    Create,
    AddFiles,
    AddFolder,
    Project,
    Preview(usize),
    Matches,
    Close,
    Clear,
    Dismiss,
    Language,
    Help,
    Choose,
    Refresh,
    Copy,
    Range(usize),
    Confirm,
    Undo,
    Reveal,
    Cancel,
    Replace,
    Conflicts,
    Select,
    Toggle(usize),
    Sort(Sort),
    Search,
    ClearSearch,
}

pub(super) struct Task {
    pub job: Job,
    pub title: &'static str,
    rx: Receiver<Result<Outcome>>,
}
pub(super) enum Notice {
    Success(String, Option<PathBuf>),
    Error(String),
}
pub(super) struct Record {
    pub undo: Arc<Mutex<Undo>>,
    pub path: PathBuf,
    pub count: usize,
    pub originals: usize,
}
enum Outcome {
    Opened(Arc<Archive>, Arc<Plan>, bool),
    Nested(Arc<Archive>, Arc<Plan>, tempfile::TempDir),
    Locked(PathBuf, bool),
    Tested(usize),
    Saved(PathBuf, bool),
    Scanned(Arc<Plan>),
    Prepared(Arc<drag::Prepared>, bool),
    Extracted(Undo),
    Undone,
    Preview(usize, Preview),
}

pub(super) struct Parent {
    view: Listing,
    _folder: tempfile::TempDir,
}

pub struct Desk {
    pub(super) press: Option<(usize, gpui::Point<gpui::Pixels>)>,
    pub(super) scroll_drag: Option<(gpui::Pixels, f32)>,
    pub(super) dragging: bool,
    ready: Option<Arc<drag::Prepared>>,
    clipboard: Option<Arc<drag::Prepared>>,
    pub(super) registered: bool,
    pub(super) password: zeroize::Zeroizing<String>,
    pub(super) pending: Option<(PathBuf, bool)>,
    pub(super) return_extract: bool,
    pub(super) preview: Option<(usize, Preview)>,
    pub(super) written: Vec<bool>,
    pub(super) written_files: usize,
    pub(super) view: Option<Listing>,
    pub(super) parents: Vec<Parent>,
    pub(super) lang: Lang,
    pub(super) modal: Option<Modal>,
    pub(super) task: Option<Task>,
    pub(super) history: Vec<Record>,
    pub(super) notice: Option<Notice>,
    pub(super) focus: FocusHandle,
    pub(super) search: bool,
    pub(super) scroll: UniformListScrollHandle,
}

impl Desk {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let id = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            id.upgrade()
                .is_none_or(|v| v.read(cx).task.is_none() && !v.read(cx).dragging)
        });
        let mut desk = Self {
            press: None,
            scroll_drag: None,
            dragging: false,
            ready: None,
            clipboard: None,
            preview: None,
            registered: shell::installed(),
            password: Default::default(),
            pending: None,
            return_extract: false,
            parents: Vec::new(),
            written: Vec::new(),
            written_files: 0,
            view: None,
            lang: Lang::system(),
            modal: None,
            task: None,
            history: Vec::new(),
            notice: None,
            focus,
            search: false,
            scroll: UniformListScrollHandle::new(),
        };
        if let Some(path) = std::env::args_os().nth(1) {
            desk.open(PathBuf::from(path));
        }
        desk
    }
    fn run(
        &mut self,
        title: &'static str,
        f: impl FnOnce(&Job) -> Result<Outcome> + Send + 'static,
    ) {
        let job = Job::new(self.lang);
        let (tx, rx) = mpsc::channel();
        self.task = Some(Task {
            job: job.clone(),
            title,
            rx,
        });
        self.modal = None;
        std::thread::spawn(move || {
            let _ = tx.send(f(&job));
        });
    }

    pub(super) fn pointer_move(&mut self, event: &gpui::MouseMoveEvent, cx: &mut Context<Self>) {
        if !event.dragging() {
            self.press = None;
            self.scroll_drag = None;
            return;
        }
        if let Some((origin, ratio)) = self.scroll_drag {
            let handle = &self.scroll.0.borrow().base_handle;
            handle.set_offset(gpui::point(
                gpui::px(0.),
                -(event.position.y - origin) * ratio,
            ));
            cx.notify();
            return;
        }
        if let Some((row, origin)) = self.press
            && ((event.position.x - origin.x).abs() >= gpui::px(5.)
                || (event.position.y - origin.y).abs() >= gpui::px(5.))
        {
            self.press = None;
            self.prepare_transfer(row, false, cx);
        }
    }

    fn prepare_transfer(&mut self, row: usize, clipboard: bool, cx: &mut Context<Self>) {
        if self.dragging || self.modal.is_some() || self.task.is_some() {
            return;
        }
        let Some(v) = &mut self.view else { return };
        let Some(selection) = drag::Selection::from_view(v, row) else {
            return;
        };
        if !v.explicit || v.rows[row].marked == 0 {
            v.mark_row(row, true);
        }
        v.cursor = row;
        let archive = v.zip.clone();
        self.notice = None;
        if let Some(cache) = self.ready.take()
            && cache.matches(&archive, &selection)
        {
            self.transfer(cache, clipboard, cx);
        } else {
            self.run(
                self.lang.t(
                    "Готовим файлы для Проводника",
                    "Preparing files for Explorer",
                ),
                move |job| {
                    Ok(Outcome::Prepared(
                        Arc::new(drag::prepare(&archive, selection, job)?),
                        clipboard,
                    ))
                },
            );
        }
        cx.notify();
    }

    fn transfer(&mut self, batch: Arc<drag::Prepared>, clipboard: bool, cx: &mut Context<Self>) {
        self.dragging = true;
        self.press = None;
        cx.spawn(async move |desk, cx| {
            let result = transfer::start(&batch.paths, clipboard);
            let _ = desk.update(cx, |this, cx| {
                this.dragging = false;
                let l = this.lang;
                match result {
                    Ok(transfer::Status::Released) => {
                        this.ready = Some(batch);
                        this.notice = Some(Notice::Success(
                            l.t(
                                "Файлы готовы. Перетащите их ещё раз или нажмите Ctrl+C.",
                                "Files ready. Drag again or press Ctrl+C.",
                            )
                            .into(),
                            None,
                        ));
                    }
                    Ok(transfer::Status::Sent) if clipboard => {
                        this.clipboard = Some(batch);
                        this.notice = Some(Notice::Success(
                            l.t(
                                "Скопировано. Нажмите Ctrl+V в нужной папке до выхода из Zipturn.",
                                "Copied. Paste into a folder before closing Zipturn.",
                            )
                            .into(),
                            None,
                        ));
                    }
                    Ok(transfer::Status::Sent | transfer::Status::Cancelled) => {}
                    Err(e) => this.notice = Some(Notice::Error(short_error(&e))),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load(
        path: PathBuf,
        created: bool,
        password: zeroize::Zeroizing<String>,
        job: &Job,
    ) -> Result<Outcome> {
        let attempted = !password.is_empty();
        let archive = match Archive::unlock(&path, password, job) {
            Ok(a) => Arc::new(a),
            Err(e) if needs_password(&e) => return Ok(Outcome::Locked(path, attempted)),
            Err(e) => return Err(e),
        };
        let target = archive.default_folder();
        let plan = match Plan::scan(&archive, target, job) {
            Ok(p) => p,
            Err(e) => {
                job.check()?;
                let parent = path.parent().context("Missing archive folder")?;
                let Some(other) = (1..=100)
                    .map(|i| parent.join(format!("Extracted ({i})")))
                    .find(|p| !p.exists())
                else {
                    return Err(e);
                };
                Plan::scan(&archive, other, job)?
            }
        };
        Ok(Outcome::Opened(archive, Arc::new(plan), created))
    }
    fn open(&mut self, path: PathBuf) {
        self.notice = None;
        let password = std::mem::take(&mut self.password);
        self.run(
            self.lang.t("Читаем архив", "Opening archive"),
            move |job| Self::load(path, false, password, job),
        );
    }
    fn release_parents(&mut self) {
        while self.parents.pop().is_some() {}
    }
    fn activate(&mut self, index: usize) {
        let Some(v) = &mut self.view else { return };
        let Some(row) = v.rows.get(index) else { return };
        v.cursor = index;
        if let Some(path) = row.directory.clone() {
            v.navigate(path);
            self.scroll = UniformListScrollHandle::new();
            return;
        }
        let id = row.id;
        let a = v.zip.clone();
        let entry = &a.items[id];
        let path = std::path::Path::new(&entry.path);
        let l = self.lang;
        if !entry.folder && is_archive(path) && self.parents.len() < 8 {
            let filename = path.file_name().unwrap().to_os_string();
            let directory = self
                .parents
                .first()
                .map_or_else(|| a.path.clone(), |p| p.view.zip.path.clone());
            self.run(
                l.t("Открываем вложенный архив", "Opening nested archive"),
                move |job| {
                    let temp = tempfile::Builder::new().prefix("zipturn-").tempdir()?;
                    let dest = temp.path().join(filename);
                    save_entry(&a, id, &dest, job)?;
                    let inner = Arc::new(Archive::open(&dest, job).context(l.t(
                        "Попробуйте сначала извлечь вложенный архив",
                        "Try extracting the inner archive first",
                    ))?);
                    let mut out = directory
                        .parent()
                        .context("Missing directory")?
                        .join(inner.default_folder().file_name().context("Invalid name")?);
                    if out.is_file() {
                        out.set_file_name("Extracted");
                    }
                    let plan = Plan::scan(&inner, out, job)?;
                    Ok(Outcome::Nested(inner, Arc::new(plan), temp))
                },
            );
        } else {
            self.run(
                l.t("Загружаем файл", "Loading preview"),
                move |job| Ok(Outcome::Preview(id, preview(&a, id, job)?)),
            );
        }
    }
    fn export(&mut self, open: bool, win: &Window) {
        let (Some((id, _)), Some(v)) = (&self.preview, &self.view) else {
            return;
        };
        let id = *id;
        let archive = v.zip.clone();
        let entry = std::path::Path::new(&archive.items[id].path);
        let Some(name) = entry.file_name() else {
            return;
        };
        let Some(path) = FileDialog::new()
            .set_parent(win)
            .set_file_name(name.to_string_lossy())
            .save_file()
        else {
            return;
        };
        let launch =
            open && can_open(entry) && can_open(&path) && entry.extension() == path.extension();
        self.preview = None;
        self.run(
            self.lang.t("Сохраняем файл", "Saving file"),
            move |job| {
                save_entry(&archive, id, &path, job)?;
                Ok(Outcome::Saved(path, launch))
            },
        );
    }
    fn scan(&mut self, root: Option<PathBuf>) {
        if let Some(v) = &self.view {
            let path = root.unwrap_or_else(|| v.plan.root.clone());
            let zip = v.zip.clone();
            self.run(
                self.lang.t("Проверяем папку", "Checking destination"),
                move |job| Ok(Outcome::Scanned(Arc::new(Plan::scan(&zip, path, job)?))),
            );
        }
    }
    fn pack(&mut self, paths: Vec<PathBuf>, win: &Window, project: bool) {
        if paths.is_empty() {
            return;
        }
        let first = &paths[0];
        let stem = if paths.len() == 1 {
            first.file_stem()
        } else {
            first.parent().and_then(|p| p.file_name())
        };
        let name = format!(
            "{}.zip",
            stem.unwrap_or("Archive".as_ref()).to_string_lossy()
        );
        let Some(mut target) = FileDialog::new()
            .set_parent(win)
            .set_directory(first.parent().unwrap_or(first))
            .set_file_name(&name)
            .set_title(self.lang.t("Создать ZIP", "Create ZIP"))
            .add_filter("ZIP", &["zip"])
            .save_file()
        else {
            return;
        };
        if target
            .extension()
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("zip"))
        {
            let mut s = target.into_os_string();
            s.push(".zip");
            target = s.into();
        }
        self.notice = None;
        self.run(
            self.lang.t("Создаём ZIP", "Creating ZIP"),
            move |job| {
                if project {
                    create_project(&paths[0], &target, job)?;
                } else {
                    create(&paths, &target, job)?;
                }
                let info = job.lang.t(
                    "ZIP создан, но не удалось открыть",
                    "ZIP saved but could not be opened",
                );
                Self::load(target.clone(), true, Default::default(), job)
                    .with_context(|| format!("{info} {}", target.display()))
            },
        );
    }
    pub(super) fn drop_paths(&mut self, paths: &[PathBuf], win: &Window) {
        if self.dragging || self.task.is_some() || self.modal.is_some() || paths.is_empty() {
            return;
        }
        if paths.len() == 1 && paths[0].is_file() && is_archive(&paths[0]) {
            self.open(paths[0].clone());
        } else {
            self.pack(paths.to_vec(), win, false);
        }
    }
    pub(super) fn poll(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self.task.as_ref() else {
            return;
        };
        let result = match task.rx.try_recv() {
            Ok(res) => res,
            Err(TryRecvError::Empty) => {
                win.request_animation_frame();
                return;
            }
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("Worker stopped")),
        };
        self.task = None;
        let l = self.lang;
        match result {
            Err(e) => {
                self.return_extract = false;
                self.notice = Some(Notice::Error(short_error(&e)));
            }
            Ok(Outcome::Locked(path, wrong)) => {
                self.pending = Some((path, wrong));
                self.modal = Some(Modal::Password);
            }
            Ok(Outcome::Tested(count)) => {
                self.notice = Some(Notice::Success(
                    format!(
                        "{}  ({count})",
                        l.t(
                            "Проверка завершена. Ошибок чтения нет",
                            "Read test completed without errors"
                        )
                    ),
                    None,
                ))
            }
            Ok(Outcome::Saved(path, launch)) => {
                if launch {
                    cx.open_with_system(&path);
                }
                self.notice = Some(Notice::Success(
                    l.t("Файл сохранён", "File saved").into(),
                    path.parent().map(|p| p.to_owned()),
                ));
            }
            Ok(Outcome::Nested(a, plan, folder)) => {
                if let Some(view) = self.view.take() {
                    self.parents.push(Parent {
                        view,
                        _folder: folder,
                    });
                }
                self.notice = None;
                self.written.clear();
                self.scroll = UniformListScrollHandle::new();
                self.view = Some(Listing::new(a, plan));
                self.set_title(win);
            }
            Ok(Outcome::Prepared(batch, clipboard)) => self.transfer(batch, clipboard, cx),
            Ok(Outcome::Preview(id, p)) => {
                self.preview = Some((id, p));
                self.modal = Some(Modal::Preview);
            }
            Ok(Outcome::Opened(zip, plan, created)) => {
                self.ready = None;
                self.written.clear();
                self.scroll = UniformListScrollHandle::new();
                self.search = false;
                if created {
                    self.notice = Some(Notice::Success(
                        l.t("ZIP создан", "ZIP saved").into(),
                        zip.path.parent().map(|p| p.to_owned()),
                    ));
                }
                self.view.take();
                self.release_parents();
                self.view = Some(Listing::new(zip, plan));
                self.set_title(win);
            }
            Ok(Outcome::Scanned(plan)) => {
                if let Some(view) = &mut self.view {
                    view.change_plan(plan);
                    if std::mem::take(&mut self.return_extract) {
                        self.modal = Some(Modal::Extract);
                    }
                }
            }
            Ok(Outcome::Extracted(undo)) => {
                self.written_files = undo.count();
                if let Some(v) = &self.view {
                    self.written = v
                        .selected
                        .iter()
                        .enumerate()
                        .map(|(i, &s)| s && (v.replace || !v.plan.conflict(i)))
                        .collect();
                }
                self.notice = Some(Notice::Success(
                    l.t("Распаковка завершена", "Extraction complete").into(),
                    Some(undo.root.clone()),
                ));
                self.history.push(Record {
                    path: undo.root.clone(),
                    count: undo.count(),
                    originals: undo.replacements(),
                    undo: Arc::new(Mutex::new(undo)),
                });
                self.scan(None);
            }
            Ok(Outcome::Undone) => {
                self.written.clear();
                self.history.pop();
                self.notice = Some(Notice::Success(
                    l.t("Распаковка отменена", "Extraction undone").into(),
                    None,
                ));
                self.scan(None);
            }
        }
        if self.task.is_some() {
            win.request_animation_frame();
        }
    }

    fn set_title(&self, w: &mut Window) {
        let title = self
            .view
            .as_ref()
            .and_then(|v| v.zip.path.file_name())
            .map(|n| format!("{} - Zipturn", n.to_string_lossy()))
            .unwrap_or_else(|| "Zipturn".into());
        w.set_window_title(&title);
    }

    fn extract(&mut self) {
        let Some(v) = &self.view else { return };
        if v.will_write() == 0 {
            return;
        }
        if v.replace && v.conflict_count > 0 && self.modal != Some(Modal::Replace) {
            self.modal = Some(Modal::Replace);
            return;
        }
        let (plan, zip, selected, replace) =
            (v.plan.clone(), v.zip.clone(), v.selected.clone(), v.replace);
        self.notice = None;
        self.run(
            self.lang.t("Распаковываем", "Extracting"),
            move |job| {
                Ok(Outcome::Extracted(
                    plan.extract(&zip, &selected, replace, job)?,
                ))
            },
        );
    }
    fn confirm(&mut self) {
        match self.modal {
            Some(Modal::Undo) => {
                if let Some(entry) = self.history.last() {
                    let undo = entry.undo.clone();
                    self.notice = None;
                    self.run(
                        self.lang.t("Возвращаем файлы", "Restoring files"),
                        move |job| {
                            let mut record = undo
                                .lock()
                                .map_err(|_| anyhow::anyhow!("Cannot access backups"))?;
                            record.revert(job)?;
                            Ok(Outcome::Undone)
                        },
                    );
                }
            }
            Some(Modal::Replace | Modal::Extract) => self.extract(),
            _ => self.modal = None,
        }
    }

    pub(super) fn dispatch(&mut self, cmd: Cmd, win: &mut Window, cx: &mut Context<Self>) {
        if self.dragging {
            return;
        }
        if let Some(t) = &self.task {
            if matches!(cmd, Cmd::Cancel) {
                t.job.cancel();
            }
            return;
        }
        if self.modal.is_some()
            && !matches!(
                cmd,
                Cmd::Dismiss
                    | Cmd::Confirm
                    | Cmd::AddFiles
                    | Cmd::AddFolder
                    | Cmd::Project
                    | Cmd::Export(_)
                    | Cmd::Register
                    | Cmd::Defaults
                    | Cmd::Password
                    | Cmd::Replace
                    | Cmd::Choose
                    | Cmd::Conflicts
            )
        {
            return;
        }
        self.focus.focus(win, cx);
        self.search = false;
        let l = self.lang;
        match cmd {
            Cmd::Open => {
                if let Some(p) = FileDialog::new()
                    .set_parent(win)
                    .add_filter(l.t("Архивы и образы", "Archives and images"), EXTENSIONS)
                    .add_filter(l.t("Все файлы", "All files"), &["*"])
                    .pick_file()
                {
                    self.open(p)
                }
            }
            Cmd::Create => self.modal = Some(Modal::Create),
            Cmd::AddFiles | Cmd::AddFolder | Cmd::Project => {
                self.modal = None;
                let dialog = FileDialog::new().set_parent(win);
                let paths = if matches!(cmd, Cmd::AddFiles) {
                    dialog.pick_files()
                } else {
                    dialog.pick_folder().map(|p| vec![p])
                };
                if let Some(paths) = paths {
                    self.pack(paths, win, matches!(cmd, Cmd::Project));
                }
            }
            Cmd::Language => {
                self.lang = if l == Lang::En { Lang::Ru } else { Lang::En };
                self.notice = None;
            }
            Cmd::Help => self.modal = Some(Modal::Help),
            Cmd::Start => {
                if let Some(v) = &mut self.view {
                    if !v.explicit && (!v.filter.is_empty() || v.only_conflicts) {
                        v.select_matches();
                    }
                    if v.count > 0 {
                        self.modal = Some(Modal::Extract);
                    }
                }
            }
            Cmd::Test => {
                if let Some(v) = &self.view {
                    let a = v.zip.clone();
                    self.run(
                        l.t("Проверяем содержимое", "Checking contents"),
                        move |job| {
                            a.test(job)?;
                            Ok(Outcome::Tested(a.items.len()))
                        },
                    );
                }
            }
            Cmd::Export(open) => self.export(open, win),
            Cmd::Inspect => {
                if let Some(v) = &self.view {
                    self.activate(v.cursor);
                }
            }
            Cmd::Shell => {
                self.registered = shell::installed();
                self.modal = Some(Modal::Shell);
            }
            Cmd::Register => {
                self.modal = None;
                match shell::configure(!self.registered, EXTENSIONS) {
                    Ok(()) => {
                        self.registered = shell::installed();
                        self.notice = Some(Notice::Success(
                            if self.registered {
                                l.t(
                                    "Zipturn добавлен в меню «Открыть с помощью»",
                                    "Zipturn added to Open with",
                                )
                            } else {
                                l.t("Zipturn убран из списка приложений", "Zipturn unregistered")
                            }
                            .to_owned(),
                            None,
                        ));
                    }
                    Err(e) => self.notice = Some(Notice::Error(short_error(&e))),
                }
            }
            Cmd::Defaults => cx.open_url("ms-settings:defaultapps"),
            Cmd::Password => {
                if !self.password.is_empty()
                    && let Some((path, _)) = self.pending.take()
                {
                    self.open(path);
                }
            }
            Cmd::Back => {
                if let Some(v) = &mut self.view
                    && !v.cwd.is_empty()
                {
                    let depth = v.cwd.matches('/').count();
                    v.up(depth);
                    self.scroll
                        .scroll_to_item(v.cursor, ScrollStrategy::Nearest);
                } else {
                    self.dispatch(Cmd::Close, win, cx);
                }
            }
            Cmd::Close => {
                self.ready = None;
                self.view.take();
                self.view = self.parents.pop().map(|p| p.view);
                self.written.clear();
                self.scroll = UniformListScrollHandle::new();
                if let Some(v) = &self.view {
                    self.scroll
                        .scroll_to_item(v.cursor, ScrollStrategy::Nearest);
                }
                self.notice = None;
                self.set_title(win);
            }
            Cmd::Dismiss => {
                self.preview = None;
                self.pending = None;
                self.password = Default::default();
                self.modal = None;
            }
            Cmd::Preview(row) => self.activate(row),
            Cmd::Clear => self.notice = None,
            Cmd::Choose => {
                if let Some(root) = FileDialog::new()
                    .set_parent(win)
                    .set_title(l.t("Папка распаковки", "Extract to"))
                    .pick_folder()
                {
                    self.notice = None;
                    self.written.clear();
                    self.return_extract = self.modal == Some(Modal::Extract);
                    self.scan(Some(root));
                }
            }
            Cmd::Refresh => {
                self.notice = None;
                self.written.clear();
                self.scan(None);
            }
            Cmd::Copy => {
                if let Some(v) = &self.view {
                    let row = if v.explicit && v.count > 0 {
                        v.rows.iter().position(|r| r.marked > 0).unwrap_or(v.cursor)
                    } else {
                        v.cursor
                    };
                    self.prepare_transfer(row, true, cx);
                }
            }
            Cmd::Undo => {
                if !self.history.is_empty() {
                    self.modal = Some(Modal::Undo)
                }
            }
            Cmd::Confirm => self.confirm(),
            Cmd::Reveal => {
                if let Some(Notice::Success(_, Some(path))) = &self.notice {
                    cx.open_with_system(path);
                }
            }
            other => {
                if let Some(v) = &mut self.view {
                    match other {
                        Cmd::Search => self.search = true,
                        Cmd::Flat => {
                            v.flat = !v.flat;
                            v.rebuild();
                        }
                        Cmd::Up(depth) => v.up(depth),
                        Cmd::Click(row) => v.mark_row(row, true),
                        Cmd::Range(row) => v.range(row),
                        Cmd::ClearSearch => {
                            v.filter.clear();
                            v.only_conflicts = false;
                            v.rebuild();
                        }
                        Cmd::Replace => v.replace = !v.replace,
                        Cmd::Conflicts => {
                            self.modal = None;
                            v.only_conflicts = !v.only_conflicts;
                            v.rebuild();
                        }
                        Cmd::Select => v.select_on_screen(),
                        Cmd::Matches => {
                            v.select_matches();
                            v.filter.clear();
                            v.only_conflicts = false;
                            v.rebuild();
                        }
                        Cmd::Toggle(row) => v.mark_row(row, false),
                        Cmd::Sort(order) => v.set_order(order),
                        _ => (),
                    }
                    if matches!(
                        other,
                        Cmd::Matches
                            | Cmd::ClearSearch
                            | Cmd::Sort(_)
                            | Cmd::Conflicts
                            | Cmd::Up(_)
                            | Cmd::Flat
                    ) {
                        self.scroll
                            .scroll_to_item(v.cursor, ScrollStrategy::Nearest);
                    }
                }
            }
        }
        cx.notify();
    }

    pub(super) fn keys(&mut self, event: &KeyDownEvent, win: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let key = k.key.as_str();
        if self.modal == Some(Modal::Password) {
            match key {
                "escape" => self.dispatch(Cmd::Dismiss, win, cx),
                "enter" => self.dispatch(Cmd::Password, win, cx),
                "backspace" => {
                    self.password.pop();
                }
                "v" if k.modifiers.control => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|v| v.text()) {
                        self.password = zeroize::Zeroizing::new(
                            text.chars().filter(|c| !c.is_control()).take(512).collect(),
                        );
                    }
                }
                _ if !k.modifiers.control && self.password.len() < 2048 => {
                    if key == "space" {
                        self.password.push(' ');
                    } else if let Some(t) = &k.key_char {
                        self.password.push_str(t);
                    }
                }
                _ => {}
            }
            cx.notify();
            return;
        }
        if key == "tab" {
            if k.modifiers.shift {
                win.focus_prev(cx)
            } else {
                win.focus_next(cx)
            }
            return;
        }
        if self.task.is_some() {
            if key == "escape" {
                self.dispatch(Cmd::Cancel, win, cx)
            }
            return;
        }
        if self.modal.is_some() {
            if key == "escape" {
                self.dispatch(Cmd::Dismiss, win, cx)
            }
            return;
        }
        if k.modifiers.control {
            let cmd = match key {
                "o" => Cmd::Open,
                "n" => Cmd::Create,
                "f" => Cmd::Search,
                "z" => Cmd::Undo,
                "w" => Cmd::Close,
                "a" => Cmd::Select,
                "c" => Cmd::Copy,
                "enter" => Cmd::Start,
                "t" => Cmd::Test,
                "l" => Cmd::Flat,
                "v" if self.search => {
                    if let Some(view) = &mut self.view
                        && let Some(s) = cx.read_from_clipboard().and_then(|c| c.text())
                    {
                        view.filter = s.chars().filter(|c| !c.is_control()).take(120).collect();
                        view.rebuild();
                        self.scroll
                            .scroll_to_item(view.cursor, ScrollStrategy::Nearest);
                        cx.notify();
                    }
                    return;
                }
                _ => return,
            };
            self.dispatch(cmd, win, cx);
            return;
        }
        if key == "f3" {
            self.dispatch(Cmd::Inspect, win, cx);
            return;
        }
        if key == "backspace" && !self.search && self.view.is_some() {
            self.dispatch(Cmd::Back, win, cx);
            return;
        }
        if key == "f1" {
            self.dispatch(Cmd::Help, win, cx);
            return;
        }
        if key == "f5" {
            self.dispatch(Cmd::Refresh, win, cx);
            return;
        }
        if !self.focus.is_focused(win) {
            return;
        }
        let Some(v) = &mut self.view else { return };
        match key {
            "escape" => {
                if self.search || v.only_conflicts || !v.filter.is_empty() {
                    self.dispatch(Cmd::ClearSearch, win, cx)
                } else {
                    self.dispatch(Cmd::Close, win, cx)
                }
            }
            "up" | "down" | "pageup" | "pagedown" | "home" | "end" => {
                let old = v.cursor;
                let last = v.rows.len().saturating_sub(1);
                v.cursor = match key {
                    "up" => v.cursor.saturating_sub(1),
                    "down" => (v.cursor + 1).min(last),
                    "pageup" => v.cursor.saturating_sub(8),
                    "pagedown" => (v.cursor + 8).min(last),
                    "home" => 0,
                    _ => last,
                };
                if k.modifiers.shift {
                    let target = v.cursor;
                    v.cursor = old;
                    v.range(target);
                }
                self.search = false;
                self.scroll
                    .scroll_to_item(v.cursor, ScrollStrategy::Nearest);
            }
            "space" if !self.search => {
                let row = v.cursor;
                self.dispatch(Cmd::Toggle(row), win, cx)
            }
            "enter" => {
                let row = v.cursor;
                self.dispatch(Cmd::Preview(row), win, cx);
            }
            _ if self.search && !k.modifiers.alt => {
                if key == "backspace" {
                    v.filter.pop();
                } else if key == "space" {
                    v.filter.push(' ');
                } else if let Some(s) = &k.key_char
                    && v.filter.len() < 160
                {
                    v.filter.push_str(s);
                } else {
                    return;
                }
                self.search = true;
                v.rebuild();
                self.scroll
                    .scroll_to_item(v.cursor, ScrollStrategy::Nearest);
            }
            _ => return,
        }
        cx.notify();
    }
}
