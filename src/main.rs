#[macro_use]
mod locale;
mod archive;
mod drag;
mod import;
mod repack;
mod service;
use archive::Item;
use gtk::{
    Orientation::{Horizontal as H, Vertical as V},
    ResponseType as R, gdk, gio, glib,
    prelude::*,
};
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
};

type Res<T = ()> = Result<T, String>;
fn io<T>(r: std::io::Result<T>) -> Res<T> {
    r.map_err(|e| e.to_string())
}
fn dialog(w: &gtk::Window, title: &str) -> gtk::Dialog {
    let d = gtk::Dialog::with_buttons(
        Some(title),
        Some(w),
        gtk::DialogFlags::MODAL,
        &[("OK", R::Ok), (tr!("Отмена", "Cancel"), R::Cancel)],
    );
    d.set_default_response(R::Ok);
    let b = d.content_area();
    b.set_border_width(12);
    b.set_spacing(7);
    d
}
fn entry(b: &gtk::Box, label: &str, value: &str) -> gtk::Entry {
    let l = gtk::Label::new(Some(label));
    l.set_xalign(0.);
    b.add(&l);
    let e = gtk::Entry::new();
    e.set_width_chars(52);
    e.set_text(value);
    e.set_activates_default(true);
    b.add(&e);
    e
}
fn choice(b: &gtk::Box, title: &str, items: &[&str], index: u32) -> gtk::ComboBoxText {
    let row = gtk::Box::new(H, 8);
    row.add(&gtk::Label::new(Some(title)));
    let c = gtk::ComboBoxText::new();
    for i in items {
        c.append_text(i)
    }
    c.set_active(Some(index));
    row.pack_end(&c, false, false, 0);
    b.add(&row);
    c
}
fn accept(d: &gtk::Dialog) -> Res {
    d.show_all();
    let r = d.run();
    d.hide();
    d.close();
    if r == R::Ok {
        Ok(())
    } else {
        Err(String::new())
    }
}
fn message(w: &gtk::Window, s: &str, ask: bool) -> bool {
    let d = gtk::MessageDialog::new(
        Some(w),
        gtk::DialogFlags::MODAL,
        if ask {
            gtk::MessageType::Question
        } else {
            gtk::MessageType::Info
        },
        if ask {
            gtk::ButtonsType::YesNo
        } else {
            gtk::ButtonsType::Ok
        },
        s,
    );
    d.set_title("7-Zip");
    d.set_default_response(R::No);
    let r = d.run();
    d.hide();
    d.close();
    r == R::Yes
}
fn work<T: Send + 'static>(w: &gtk::Window, f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    let d = gtk::Dialog::with_buttons(Some("7-Zip"), Some(w), gtk::DialogFlags::MODAL, &[]);
    d.set_deletable(false);
    d.content_area().set_border_width(16);
    let p = gtk::ProgressBar::new();
    p.set_size_request(320, 22);
    p.set_show_text(true);
    p.set_text(Some(tr!("Выполнение операции…", "Working…")));
    d.content_area().add(&p);
    let job = std::thread::spawn(f);
    let done = Rc::new(RefCell::new(None));
    let result = done.clone();
    let dlg = d.clone();
    let mut job = Some(job);
    glib::timeout_add_local(std::time::Duration::from_millis(60), move || {
        if job.as_ref().unwrap().is_finished() {
            *result.borrow_mut() = Some(
                job.take()
                    .unwrap()
                    .join()
                    .unwrap_or_else(|_| Err(tr!("Ошибка операции", "Operation failed").into())),
            );
            dlg.response(R::Ok);
            glib::ControlFlow::Break
        } else {
            p.pulse();
            glib::ControlFlow::Continue
        }
    });
    d.show_all();
    while done.borrow().is_none() {
        d.run();
    }
    d.hide();
    d.close();
    done.take().unwrap()
}
#[derive(Default, Clone)]
struct Location {
    dir: PathBuf,
    arc: Option<PathBuf>,
    inner: Option<std::sync::Arc<archive::InnerTar>>,
    prefix: String,
    data: String,
    password: String,
}
struct Panel {
    active: std::cell::Cell<bool>,
    other: RefCell<std::rc::Weak<Panel>>,
    win: gtk::Window,
    view: gtk::TreeView,
    store: gtk::ListStore,
    address: gtk::Entry,
    status: gtk::Label,
    loc: RefCell<Location>,
    rows: RefCell<Vec<Item>>,
    tmp: tempfile::TempDir,
}
impl Location {
    fn dot_paths(&self) -> bool {
        self.inner.is_some()
            && self
                .data
                .lines()
                .any(|s| s.starts_with("Path = ./") || s == "Path = .")
    }
    fn source(&self) -> Option<&PathBuf> {
        self.inner.as_ref().map(|t| &t.path).or(self.arc.as_ref())
    }
}
fn is_archive(s: &str) -> bool {
    matches!(
        s.to_lowercase().rsplit('.').next().unwrap(),
        "7z" | "zip"
            | "tar"
            | "rar"
            | "gz"
            | "bz2"
            | "xz"
            | "tgz"
            | "txz"
            | "tbz"
            | "tbz2"
            | "tzst"
            | "iso"
            | "cab"
            | "wim"
            | "zst"
            | "001"
            | "jar"
            | "apk"
            | "deb"
            | "rpm"
            | "arj"
            | "lzma"
    )
}
fn folder_icon(local: Option<&Path>, name: &str) -> gio::Icon {
    if name == ".." {
        return gio::ThemedIcon::from_names(&["go-up-symbolic", "go-up", "folder"]).upcast();
    }
    if let Some(base) = local
        && let Ok(info) = gio::File::for_path(base.join(name)).query_info(
            "standard::icon",
            gio::FileQueryInfoFlags::NONE,
            gio::Cancellable::NONE,
        )
        && let Some(icon) = info.icon()
        && !icon.equal(Some(&gio::ThemedIcon::new("folder")))
        && !icon.equal(Some(&gio::content_type_get_icon("inode/directory")))
    {
        return icon;
    }
    gio::ThemedIcon::from_names(&["folder-blue", "folder"]).upcast()
}
fn number(n: u64) -> String {
    let s = n.to_string();
    let mut t = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            t.push(' ')
        }
        t.push(c)
    }
    t
}
impl Panel {
    fn selected(&self) -> Vec<Item> {
        let (paths, m) = self.view.selection().selected_rows();
        let rows = self.rows.borrow();
        paths
            .iter()
            .filter_map(|p| {
                rows.get(m.value(&m.iter(p)?, 8).get::<u32>().ok()? as usize)
                    .cloned()
            })
            .filter(|x| x.name != "..")
            .collect()
    }
    fn status(&self) {
        let sel = self.selected();
        self.status.set_text(&localized!(
            "  Выделено объектов: {} / {}      │      {} байт",
            "  Selected: {} / {}      │      {} bytes",
            sel.len(),
            self.rows.borrow().iter().filter(|x| x.name != "..").count(),
            number(sel.iter().map(|x| x.size).sum())
        ))
    }
    fn show(&self, l: Location) -> Res {
        let mut rows = vec![];
        let path = if let Some(a) = &l.arc {
            rows = archive::parse(&l.data, &l.prefix);
            format!("{}/{}", a.display(), l.prefix)
        } else {
            for f in io(fs::read_dir(&l.dir))?.flatten() {
                let Ok(name) = f.file_name().into_string() else {
                    continue;
                };
                let Ok(m) = f.metadata() else { continue };
                rows.push(Item {
                    name,
                    dir: f.path().is_dir(),
                    executable: std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111
                        != 0,
                    size: if m.is_dir() { 0 } else { m.len() },
                    date: m
                        .modified()
                        .map(|t| {
                            chrono::DateTime::<chrono::Local>::from(t)
                                .format("%Y-%m-%d %H:%M:%S")
                                .to_string()
                        })
                        .unwrap_or_default(),
                    attr: if m.is_symlink() {
                        "L"
                    } else if m.is_dir() {
                        "D"
                    } else {
                        "A"
                    }
                    .into(),
                    ..Default::default()
                });
            }
            l.dir.display().to_string()
        };
        rows.sort_by_cached_key(|x| (!x.dir, x.name.to_lowercase()));
        if l.arc.is_some() || l.dir.parent().is_some() {
            rows.insert(
                0,
                Item {
                    name: "..".into(),
                    dir: true,
                    ..Default::default()
                },
            )
        }
        self.win.set_title(&format!("{path} - 7-Zip File Manager"));
        self.address.set_text(&path);
        self.drag_mode(l.arc.is_some());
        let local_dir = l.arc.is_none().then(|| l.dir.clone());
        *self.loc.borrow_mut() = l;
        self.store.clear();
        let mut icons = std::collections::HashMap::new();
        for (i, x) in rows.iter().enumerate() {
            let icon = if x.dir {
                folder_icon(local_dir.as_deref(), &x.name)
            } else {
                let (mut mime, uncertain) = gio::content_type_guess(Some(&x.name), &[]);
                if x.executable && (uncertain || Path::new(&x.name).extension().is_none()) {
                    mime = "application-x-executable".into();
                }
                icons
                    .entry(mime)
                    .or_insert_with_key(|mime| gio::content_type_get_icon(mime))
                    .clone()
            };
            let size = if x.dir { String::new() } else { number(x.size) };
            self.store.insert_with_values(
                None,
                &[
                    (0, &icon),
                    (1, &x.name),
                    (2, &size),
                    (3, &x.packed),
                    (4, &x.date),
                    (5, &x.attr),
                    (6, &x.crc),
                    (7, &x.method),
                    (8, &(i as u32)),
                    (9, &x.size),
                    (10, &x.packed.parse::<u64>().unwrap_or_default()),
                ],
            );
        }
        *self.rows.borrow_mut() = rows;
        self.status();
        self.view.grab_focus();
        Ok(())
    }
    fn go(&self, p: PathBuf) -> Res {
        let p = io(p.canonicalize())?;
        if p.is_dir() {
            return self.show(Location {
                dir: p,
                ..Default::default()
            });
        }
        let mut l = Location {
            dir: p.parent().unwrap().into(),
            arc: Some(p),
            ..Default::default()
        };
        self.prepare(&mut l)?;
        self.show(l)
    }
    fn prepare(&self, l: &mut Location) -> Res {
        if let Some(a) = l.arc.clone()
            && archive::compressed_tar(&a)
        {
            let base = self.tmp.path().to_owned();
            l.inner = Some(std::sync::Arc::new(work(&self.win, move || {
                archive::unpack_tar(&a, &base)
            })?));
        }
        self.load(l)
    }
    fn load(&self, l: &mut Location) -> Res {
        let Some(a) = l.source().cloned() else {
            return Ok(());
        };
        loop {
            let path = a.clone();
            let pwd = l.password.clone();
            match work(&self.win, move || archive::list(&path, &pwd)) {
                Ok(s) => {
                    l.data = s;
                    return Ok(());
                }
                Err(e) if e.to_lowercase().contains("password") => {
                    l.password = self.prompt(tr!("Введите пароль", "Enter password"), "", true)?
                }
                Err(e) => return Err(e),
            }
        }
    }
    fn prompt(&self, title: &str, value: &str, secret: bool) -> Res<String> {
        let d = dialog(&self.win, "7-Zip");
        let e = entry(&d.content_area(), title, value);
        e.set_visibility(!secret);
        accept(&d)?;
        let s = e.text().to_string();
        if s.is_empty() {
            return Err(String::new());
        }
        Ok(s)
    }
    fn run(
        &self,
        op: &'static str,
        a: PathBuf,
        opts: Vec<String>,
        files: Vec<String>,
        pwd: String,
    ) -> Res<String> {
        let dir = self.loc.borrow().dir.clone();
        let mut opts = opts;
        if self.loc.borrow().dot_paths() && matches!(op, "x" | "e" | "t") {
            opts.extend(files.iter().map(|name| format!("-i!./{name}")));
        }
        work(&self.win, move || {
            archive::command(&dir, op, &a, &opts, &files, &pwd)
        })
    }
    fn add(&self, files: Vec<String>) -> Res {
        let l = self.loc.borrow().clone();
        let d = dialog(&self.win, tr!("Добавить к архиву", "Add to archive"));
        let b = d.content_area();
        let name = if files.len() == 1 {
            Path::new(&files[0]).file_stem()
        } else {
            l.dir.file_name()
        }
        .and_then(|s| s.to_str())
        .unwrap_or("Archive");
        let mut suggested = format!("{name}.7z");
        if files.contains(&suggested) {
            suggested = format!("{name} (2).7z");
        }
        let dest = entry(&b, tr!("Архив", "Archive"), &suggested);
        let fmt = choice(
            &b,
            tr!("Формат архива", "Archive format"),
            &["7z", "zip", "tar", "gzip", "bzip2", "xz"],
            0,
        );
        let e = dest.clone();
        fmt.connect_changed(move |c| {
            let mut p = PathBuf::from(e.text().as_str());
            p.set_extension(["7z", "zip", "tar", "gz", "bz2", "xz"][c.active().unwrap() as usize]);
            e.set_text(&p.to_string_lossy());
        });
        let level = choice(
            &b,
            tr!("Уровень сжатия", "Compression level"),
            &[
                tr!("Без сжатия", "Store"),
                tr!("Скоростной", "Fastest"),
                tr!("Быстрый", "Fast"),
                tr!("Нормальный", "Normal"),
                tr!("Максимальный", "Maximum"),
                tr!("Ультра", "Ultra"),
            ],
            3,
        );
        let method = choice(
            &b,
            tr!("Метод сжатия", "Compression method"),
            &[
                tr!("Авто", "Auto"),
                "LZMA2",
                "LZMA",
                "PPMd",
                "BZip2",
                "Deflate",
            ],
            0,
        );
        let solid = choice(
            &b,
            tr!("Размер блока", "Block size"),
            &[
                tr!("Авто", "Auto"),
                tr!("Непрерывный", "Solid"),
                tr!("Без непрерывного сжатия", "Non-solid"),
                "64m",
                "1g",
            ],
            0,
        );
        let vol = entry(
            &b,
            tr!(
                "Разбить на тома размером (например, 100m)",
                "Split into volumes, bytes (e.g. 100m)"
            ),
            "",
        );
        let pwd = entry(&b, tr!("Введите пароль", "Enter password"), "");
        pwd.set_visibility(false);
        let repeat = entry(&b, tr!("Повторите пароль", "Confirm password"), "");
        repeat.set_visibility(false);
        let hide = gtk::CheckButton::with_label(tr!(
            "Шифровать имена файлов (7z)",
            "Encrypt file names (7z)"
        ));
        b.add(&hide);
        accept(&d)?;
        let target = l.dir.join(dest.text().as_str());
        if target.exists()
            && !message(
                &self.win,
                tr!(
                    "Обновить существующий архив?",
                    "Update the existing archive?"
                ),
                true,
            )
        {
            return Ok(());
        }
        let f = fmt.active_text().unwrap();
        let mut opts = vec![format!("-t{f}")];
        if f != "tar" {
            opts.push(format!(
                "-mx={}",
                level.active().unwrap().saturating_mul(2).saturating_sub(1)
            ))
        }
        if method.active() != Some(0) {
            opts.push(format!(
                "{}={}",
                if f == "7z" { "-m0" } else { "-mm" },
                method.active_text().unwrap()
            ))
        }
        if f == "7z" && solid.active() != Some(0) {
            opts.push(format!(
                "-ms={}",
                ["", "on", "off", "64m", "1g"][solid.active().unwrap() as usize]
            ))
        }
        if !vol.text().is_empty() {
            opts.push(format!("-v{}", vol.text()))
        }
        if pwd.text() != repeat.text() {
            return Err(tr!("Пароли не совпадают", "Passwords do not match").into());
        }
        if !pwd.text().is_empty() && f != "7z" && f != "zip" {
            return Err(tr!(
                "Шифрование доступно для 7z и ZIP",
                "Encryption is available for 7z and ZIP"
            )
            .into());
        }
        if f == "zip" && !pwd.text().is_empty() {
            opts.push("-mem=AES256".into())
        }
        if hide.is_active() {
            if f != "7z" || pwd.text().is_empty() {
                return Err(tr!(
                    "Задайте пароль и выберите 7z",
                    "Set a password and select 7z"
                )
                .into());
            }
            opts.push("-mhe=on".into())
        }
        self.run("a", target, opts, files, pwd.text().into())?;
        Ok(())
    }
    fn action(&self, id: &str) -> Res {
        let mut l = self.loc.borrow().clone();
        if id == "rename" && (l.inner.is_some() || l.arc.as_deref().is_some_and(repack::rar)) {
            return Err(tr!(
                "Переименование в этом формате не поддерживается",
                "This format does not support renaming"
            )
            .into());
        }
        if id == "refresh" && l.inner.is_some() {
            self.prepare(&mut l)?;
            return self.show(l);
        }
        let sel = self.selected();
        let w = &self.win;
        let files: Vec<String> = sel
            .iter()
            .map(|x| format!("{}{}", l.prefix, x.name))
            .collect();
        let first = || {
            sel.first().ok_or_else(|| {
                tr!("Выберите файл или папку", "Select a file or folder").to_string()
            })
        };
        let path = || -> Res<PathBuf> { Ok(l.dir.join(&first()?.name)) };
        let arc = || -> Res<PathBuf> { l.source().cloned().map(Ok).unwrap_or_else(path) };
        let open = |p: PathBuf| -> Res {
            io(Command::new("xdg-open").arg(p).spawn())?;
            Ok(())
        };
        let local = || {
            if l.arc.is_some() {
                Err(tr!("Сначала выйдите из архива", "Exit the archive first").to_string())
            } else {
                Ok(())
            }
        };
        match id {
            "exit" => {
                w.close();
                return Ok(());
            }
            "all" => {
                self.view.selection().select_all();
                return Ok(());
            }
            "none" => {
                self.view.selection().unselect_all();
                return Ok(());
            }
            "invert" => {
                let s = self.view.selection();
                self.store.foreach(|_, p, _| {
                    if s.path_is_selected(p) {
                        s.unselect_path(p)
                    } else {
                        s.select_path(p)
                    }
                    false
                });
                return Ok(());
            }
            "home" => return self.go(glib::home_dir()),
            "root" => return self.go("/".into()),
            "address" => {
                let s = self.address.text();
                if let Some(a) = &l.arc
                    && let Ok(rel) = Path::new(s.as_str()).strip_prefix(a)
                {
                    l.prefix = rel.to_string_lossy().into();
                    if !l.prefix.is_empty() {
                        l.prefix.push('/')
                    }
                    return self.show(l);
                }
                return self.go(l.dir.join(s.as_str()));
            }
            "up" => {
                if l.arc.is_none() {
                    l.dir.pop();
                } else if l.prefix.is_empty() {
                    return self.go(l.dir);
                } else {
                    l.prefix = l
                        .prefix
                        .trim_end_matches('/')
                        .rsplit_once('/')
                        .map(|(p, _)| format!("{p}/"))
                        .unwrap_or_default()
                }
                return self.show(l);
            }
            "inside" => {
                local()?;
                return self.go(path()?);
            }
            "open" | "outside" | "edit" | "view" => {
                if sel.is_empty() {
                    return self.action("up");
                }
                let x = first()?;
                if x.dir && id == "open" {
                    if l.arc.is_some() {
                        l.prefix += &format!("{}/", x.name);
                        return self.show(l);
                    }
                    return self.go(path()?);
                }
                if l.arc.is_some() {
                    let tmp = io(tempfile::tempdir_in(self.tmp.path()))?.keep();
                    self.run(
                        "e",
                        arc()?,
                        vec![format!("-o{}", tmp.display()), "-aos".into()],
                        vec![files[0].clone()],
                        l.password.clone(),
                    )?;
                    let p = tmp.join(&x.name);
                    if !io(p.symlink_metadata())?.is_file() {
                        return Err(tr!("Ожидался обычный файл", "Expected a regular file").into());
                    }
                    if id == "view" {
                        return self.viewer(&p);
                    }
                    if !message(
                        w,
                        tr!(
                            "Открыть временную копию во внешней программе? Изменения не попадут в архив.",
                            "Open a temporary copy in an external application? Changes will not be saved to the archive."
                        ),
                        true,
                    ) {
                        return Ok(());
                    }
                    return open(p);
                }
                if id == "view" {
                    return self.viewer(&path()?);
                }
                if id == "open" && is_archive(&x.name) {
                    return self.go(path()?);
                }
                return open(path()?);
            }
            "info" => {
                let x = first()?;
                message(
                    w,
                    &localized!(
                        "{}\n\nРазмер: {} байт\nСжато: {}\nИзменён: {}\nАтрибуты: {}\nCRC: {}\nМетод: {}",
                        "{}\n\nSize: {} bytes\nPacked: {}\nModified: {}\nAttributes: {}\nCRC: {}\nMethod: {}",
                        x.name,
                        number(x.size),
                        x.packed,
                        x.date,
                        x.attr,
                        x.crc,
                        x.method
                    ),
                    false,
                );
                return Ok(());
            }
            "add" => {
                local()?;
                first()?;
                self.add(files)?
            }
            "extract" | "copy" if id == "extract" || l.arc.is_some() => {
                let a = arc()?;
                let d = dialog(w, tr!("Распаковать", "Extract"));
                let b = d.content_area();
                let dest = entry(
                    &b,
                    tr!("Распаковать в", "Extract to"),
                    &service::destination(l.arc.as_ref().unwrap_or(&a), true)
                        .unwrap_or_else(|_| l.dir.clone())
                        .to_string_lossy(),
                );
                let mode = choice(
                    &b,
                    tr!("Режим путей", "Path mode"),
                    &[
                        tr!("Полные пути", "Full paths"),
                        tr!("Без путей", "No paths"),
                    ],
                    0,
                );
                let overwrite = choice(
                    &b,
                    tr!("Перезапись", "Overwrite mode"),
                    &[
                        tr!("Пропустить существующие", "Skip existing files"),
                        tr!("Автопереименование", "Auto rename"),
                        tr!("Переименовать старые", "Rename existing files"),
                        tr!("Перезаписать всё", "Overwrite all"),
                    ],
                    0,
                );
                let pwd = entry(&b, tr!("Пароль", "Password"), &l.password);
                pwd.set_visibility(false);
                accept(&d)?;
                if dest.text().is_empty() {
                    return Err(tr!("Укажите папку", "Specify a folder").into());
                }
                let opts = vec![
                    format!("-o{}", l.dir.join(dest.text().as_str()).display()),
                    ["-aos", "-aou", "-aot", "-aoa"][overwrite.active().unwrap() as usize].into(),
                ];
                let op = if mode.active() == Some(0) { "x" } else { "e" };
                if l.arc.is_some() {
                    self.run(op, a, opts, files, pwd.text().into())?;
                    if l.inner.is_some() {
                        return Ok(());
                    }
                } else {
                    for x in sel {
                        let src = l.dir.join(x.name);
                        let inner = if archive::compressed_tar(&src) {
                            let file = src.clone();
                            let base = self.tmp.path().to_owned();
                            Some(work(w, move || archive::unpack_tar(&file, &base))?)
                        } else {
                            None
                        };
                        self.run(
                            op,
                            inner.as_ref().map(|tar| tar.path.clone()).unwrap_or(src),
                            opts.clone(),
                            vec![],
                            pwd.text().into(),
                        )?;
                    }
                }
            }
            "test" => {
                let mut pwd = l.password.clone();
                let a = arc()?;
                let items = if l.arc.is_some() { files } else { vec![] };
                loop {
                    match self.run("t", a.clone(), vec![], items.clone(), pwd.clone()) {
                        Ok(s) => {
                            message(
                                w,
                                &localized!(
                                    "Ошибок нет\n{}",
                                    "No errors\n{}",
                                    s.lines()
                                        .rev()
                                        .take(4)
                                        .collect::<Vec<_>>()
                                        .into_iter()
                                        .rev()
                                        .collect::<Vec<_>>()
                                        .join("\n")
                                ),
                                false,
                            );
                            return Ok(());
                        }
                        Err(e) if e.to_lowercase().contains("password") => {
                            pwd = self.prompt(tr!("Введите пароль", "Enter password"), "", true)?
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            "delete" => {
                first()?;
                if !message(
                    w,
                    &localized!(
                        "{} {} объектов?\n{}",
                        "{} {} item(s)?\n{}",
                        if l.arc.is_some() {
                            tr!(
                                "Удалить из архива безвозвратно",
                                "Permanently delete from archive"
                            )
                        } else {
                            tr!("Переместить в корзину", "Move to Trash")
                        },
                        files.len(),
                        files.iter().take(6).cloned().collect::<Vec<_>>().join("\n")
                    ),
                    true,
                ) {
                    return Ok(());
                }
                if let Some(a) = &l.arc {
                    if l.inner.is_some() || repack::rar(a) {
                        let current = l.clone();
                        work(w, move || repack::edit(&current, &current.dir, "d", &files))?;
                        self.prepare(&mut l)?;
                        return self.show(l);
                    }
                    self.run("d", a.clone(), vec![], files, l.password.clone())?;
                } else {
                    for f in files {
                        let p = l.dir.join(f);
                        io(gio::File::for_path(p)
                            .trash(gio::Cancellable::NONE)
                            .map_err(std::io::Error::other))?;
                    }
                }
            }
            "rename" | "mkdir" | "new" => {
                let old = if id == "rename" { &first()?.name } else { "" };
                let n = self.prompt(tr!("Имя", "Name"), old, false)?;
                if n.contains('/') || n == "." || n == ".." {
                    return Err(tr!("Недопустимое имя", "Invalid name").into());
                }
                let p = l.dir.join(&n);
                if id == "rename" && l.arc.is_some() {
                    self.run(
                        "rn",
                        arc()?,
                        vec![],
                        vec![files[0].clone(), format!("{}{n}", l.prefix)],
                        l.password.clone(),
                    )?;
                } else {
                    local()?;
                    match id {
                        "mkdir" => io(fs::create_dir(p))?,
                        "new" => {
                            io(fs::File::create_new(p))?;
                        }
                        _ => {
                            if p.symlink_metadata().is_ok() {
                                return Err(tr!("Имя уже занято", "Name already taken").into());
                            }
                            io(fs::rename(path()?, p))?
                        }
                    }
                }
            }
            "copy" | "move" => {
                local()?;
                first()?;
                let peer = self
                    .other
                    .borrow()
                    .upgrade()
                    .filter(|o| o.view.is_mapped() && o.loc.borrow().arc.is_none());
                let default = peer
                    .as_ref()
                    .map(|o| o.loc.borrow().dir.clone())
                    .unwrap_or_else(|| l.dir.clone());
                let dest = l.dir.join(self.prompt(
                    tr!("Папка назначения", "Destination folder"),
                    &default.to_string_lossy(),
                    false,
                )?);
                if !dest.is_dir() {
                    return Err(
                        tr!("Выберите существующую папку", "Select an existing folder").into(),
                    );
                }
                for f in &files {
                    if dest.join(f).symlink_metadata().is_ok() {
                        return Err(localized!("Уже существует: {f}", "Already exists: {f}"));
                    }
                }
                let mut cmd = Command::new(if id == "copy" { "cp" } else { "mv" });
                if id == "copy" {
                    cmd.arg("-a");
                }
                cmd.current_dir(&l.dir)
                    .arg("-n")
                    .arg("--")
                    .args(files)
                    .arg(dest);
                work(w, move || {
                    let o = io(cmd.output())?;
                    if o.status.success() {
                        Ok(())
                    } else {
                        Err(String::from_utf8_lossy(&o.stderr).into())
                    }
                })?;
                if let Some(peer) = peer {
                    let location = peer.loc.borrow().clone();
                    peer.show(location)?;
                }
            }
            "hash" => {
                local()?;
                first()?;
                let mut c = Command::new("7z");
                c.current_dir(&l.dir)
                    .args(["h", "-scrcSHA256", "-spd", "--"])
                    .args(files);
                let s = work(w, move || {
                    let o = io(c.output())?;
                    if o.status.success() {
                        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
                    } else {
                        Err(String::from_utf8_lossy(&o.stderr).into())
                    }
                })?;
                return self.text("SHA-256", &s);
            }
            "about" => {
                message(
                    w,
                    tr!(
                        concat!(
                            "SevenZip FM ",
                            env!("CARGO_PKG_VERSION"),
                            " · Rust / GTK 3\nНезависимый интерфейс для 7z\nАвтор: EvilToasterDBU aka toshtaru"
                        ),
                        concat!(
                            "SevenZip FM ",
                            env!("CARGO_PKG_VERSION"),
                            " · Rust / GTK 3\nIndependent interface for 7z\nAuthor: EvilToasterDBU aka toshtaru"
                        )
                    ),
                    false,
                );
                return Ok(());
            }
            "refresh" => (),
            _ => unreachable!(),
        }
        self.load(&mut l)?;
        self.show(l)
    }
    fn viewer(&self, p: &Path) -> Res {
        use std::io::Read;
        let mut buf = vec![];
        io(io(fs::File::open(p))?
            .take(1024 * 1024)
            .read_to_end(&mut buf))?;
        self.text(
            tr!("Просмотр (первый МиБ)", "View (first MiB)"),
            &String::from_utf8_lossy(&buf).replace('\0', "·"),
        )
    }
    fn text(&self, title: &str, s: &str) -> Res {
        let d = gtk::Dialog::with_buttons(
            Some(title),
            Some(&self.win),
            gtk::DialogFlags::MODAL,
            &[(tr!("Закрыть", "Close"), R::Close)],
        );
        d.set_default_size(760, 480);
        let v = gtk::TextView::new();
        v.set_editable(false);
        v.set_monospace(true);
        v.buffer().unwrap().set_text(s);
        let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        scroll.add(&v);
        d.content_area().pack_start(&scroll, true, true, 0);
        d.show_all();
        d.run();
        d.hide();
        d.close();
        Ok(())
    }
    fn global(&self, id: &str) {
        if let Some(other) = self.other.borrow().upgrade()
            && other.active.get()
            && other.view.is_mapped()
        {
            other.dispatch(id)
        } else {
            self.dispatch(id)
        }
    }
    fn dispatch(&self, id: &str) {
        if let Err(e) = self.action(id)
            && !e.is_empty()
        {
            self.text(tr!("7-Zip — ошибка", "7-Zip error"), &e).ok();
        }
    }
}
fn file_actions() -> [(&'static str, &'static str, &'static str); 13] {
    [
        (tr!("Открыть", "Open"), "open", ""),
        (
            tr!("Открыть внутри", "Open inside"),
            "inside",
            "<Control>Page_Down",
        ),
        (
            tr!("Открыть снаружи", "Open outside"),
            "outside",
            "<Shift>Return",
        ),
        (tr!("Просмотр", "View"), "view", "F3"),
        (tr!("Редактировать", "Edit"), "edit", "F4"),
        (tr!("Переименовать", "Rename"), "rename", "F2"),
        (tr!("Копировать…", "Copy…"), "copy", "F5"),
        (tr!("Переместить…", "Move…"), "move", "F6"),
        (tr!("Удалить", "Delete"), "delete", "Delete"),
        (tr!("Свойства", "Properties"), "info", "<Alt>Return"),
        (tr!("Создать папку", "Create folder"), "mkdir", "F7"),
        (tr!("Создать файл", "Create file"), "new", "<Control>n"),
        (tr!("Выход", "Exit"), "exit", "<Alt>F4"),
    ]
}
fn menu(p: &Rc<Panel>, acc: &gtk::AccelGroup, items: &[(&str, &'static str, &str)]) -> gtk::Menu {
    let m = gtk::Menu::new();
    for &(label, id, key) in items {
        let i = gtk::MenuItem::with_label(label);
        if !key.is_empty() {
            let (k, mods) = gtk::accelerator_parse(key);
            i.add_accelerator("activate", acc, k, mods, gtk::AccelFlags::VISIBLE)
        }
        let q = p.clone();
        i.connect_activate(move |_| q.global(id));
        m.append(&i);
    }
    m.show_all();
    m
}
fn panel(win: &gtk::Window, root: &gtk::Box, acc: &gtk::AccelGroup) -> Rc<Panel> {
    let s = String::static_type();
    let store = gtk::ListStore::new(&[
        gio::Icon::static_type(),
        s,
        s,
        s,
        s,
        s,
        s,
        s,
        u32::static_type(),
        u64::static_type(),
        u64::static_type(),
    ]);
    let view = gtk::TreeView::with_model(&store);
    view.selection().set_mode(gtk::SelectionMode::Multiple);
    view.set_search_column(1);
    view.set_enable_tree_lines(false);
    for (i, (title, width)) in [
        (tr!("Имя", "Name"), 305),
        (tr!("Размер", "Size"), 100),
        (tr!("Сжато", "Packed"), 92),
        (tr!("Изменён", "Modified"), 160),
        (tr!("Атрибуты", "Attributes"), 90),
        ("CRC", 90),
        (tr!("Метод", "Method"), 110),
    ]
    .iter()
    .enumerate()
    {
        let col = gtk::TreeViewColumn::new();
        col.set_title(title);
        col.set_resizable(true);
        col.set_reorderable(true);
        col.set_sizing(gtk::TreeViewColumnSizing::Fixed);
        col.set_fixed_width(*width);
        col.set_sort_column_id(match i {
            1 => 9,
            2 => 10,
            _ => i as i32 + 1,
        });
        if i == 0 {
            let icon = gtk::CellRendererPixbuf::new();
            TreeViewColumnExt::pack_start(&col, &icon, false);
            icon.set_padding(2, 0);
            TreeViewColumnExt::add_attribute(&col, &icon, "gicon", 0)
        }
        let t = gtk::CellRendererText::new();
        t.set_padding(4, 1);
        t.set_ellipsize(gtk::pango::EllipsizeMode::End);
        if i == 1 || i == 2 {
            t.set_xalign(1.)
        }
        TreeViewColumnExt::pack_start(&col, &t, true);
        TreeViewColumnExt::add_attribute(&col, &t, "text", i as i32 + 1);
        view.append_column(&col);
    }
    let p = Rc::new(Panel {
        active: Default::default(),
        other: Default::default(),
        win: win.clone(),
        view: view.clone(),
        store,
        address: gtk::Entry::new(),
        status: gtk::Label::new(None),
        loc: Default::default(),
        rows: Default::default(),
        tmp: tempfile::tempdir().unwrap(),
    });
    drag::connect(&p);
    let nav = gtk::Box::new(H, 2);
    let up = gtk::Button::from_icon_name(Some("go-up-symbolic"), gtk::IconSize::Menu);
    let q = p.clone();
    up.connect_clicked(move |_| q.dispatch("up"));
    nav.add(&up);
    p.address
        .set_icon_from_icon_name(gtk::EntryIconPosition::Primary, Some("folder-symbolic"));
    nav.pack_start(&p.address, true, true, 0);
    root.add(&nav);
    let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroll.add(&view);
    root.pack_start(&scroll, true, true, 0);
    p.status.set_xalign(0.);
    root.add(&p.status);
    let q = p.clone();
    p.address.connect_activate(move |_| q.dispatch("address"));
    let q = p.clone();
    view.selection().connect_changed(move |_| q.status());
    let q = p.clone();
    view.connect_row_activated(move |_, path, _| {
        let i = q.store.iter(path).unwrap();
        let name = q.store.value(&i, 1).get::<String>().unwrap();
        q.dispatch(if name == ".." { "up" } else { "open" })
    });
    let popup = menu(
        &p,
        acc,
        &file_actions()[..9]
            .iter()
            .map(|&(a, b, _)| (a, b, ""))
            .collect::<Vec<_>>(),
    );
    view.connect_button_press_event(move |v, e| {
        if e.button() == 3 {
            let (x, y) = e.position();
            if let Some((Some(path), _, _, _)) = v.path_at_pos(x as i32, y as i32) {
                if !v.selection().path_is_selected(&path) {
                    v.selection().unselect_all();
                    v.selection().select_path(&path)
                }
                popup.popup_easy(3, e.time());
                return glib::Propagation::Stop;
            }
        }
        glib::Propagation::Proceed
    });

    for widget in [
        p.view.clone().upcast::<gtk::Widget>(),
        p.address.clone().upcast(),
    ] {
        let q = p.clone();
        widget.connect_focus_in_event(move |_, _| {
            q.active.set(true);
            if let Some(other) = q.other.borrow().upgrade() {
                other.active.set(false)
            }
            glib::Propagation::Proceed
        });
    }
    let q = p.clone();
    view.connect_key_press_event(move |_, e| {
        if e.keyval() == gdk::keys::constants::Tab
            && let Some(other) = q.other.borrow().upgrade()
            && other.view.is_mapped()
        {
            other.view.grab_focus();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    p
}
fn theme_path() -> PathBuf {
    glib::user_config_dir().join("sevenzip-fm").join("theme")
}
fn set_theme(provider: &gtk::CssProvider, dark: bool) {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(dark);
    }
    provider
        .load_from_data(if dark {
            include_bytes!("dark.css")
        } else {
            b""
        })
        .unwrap();
}
fn main() {
    glib::set_prgname(Some("sevenzip-fm"));
    glib::set_application_name("SevenZip FM");
    gtk::init().unwrap();
    gdk::set_program_class("sevenzip-fm");
    let arg = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(glib::home_dir);
    run_window(arg);
}
fn run_window(arg: PathBuf) {
    let css = gtk::CssProvider::new();
    css.load_from_data(include_bytes!("windows.css")).unwrap();
    gtk::StyleContext::add_provider_for_screen(
        &gdk::Screen::default().unwrap(),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let theme = gtk::CssProvider::new();
    gtk::StyleContext::add_provider_for_screen(
        &gdk::Screen::default().unwrap(),
        &theme,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
    let dark = !matches!(fs::read_to_string(theme_path()).as_deref(), Ok("light"));
    set_theme(&theme, dark);
    let win = gtk::Window::new(gtk::WindowType::Toplevel);
    win.set_default_size(950, 580);
    let icons = gtk::IconTheme::default().unwrap();
    let icon = [
        "application-x-7z-compressed",
        "application-zip",
        "package-x-generic",
    ]
    .into_iter()
    .find(|name| icons.has_icon(name))
    .unwrap_or("package-x-generic");
    gtk::Window::set_default_icon_name(icon);
    win.set_icon_name(Some(icon));
    win.connect_delete_event(|_, _| {
        gtk::main_quit();
        glib::Propagation::Proceed
    });
    let root = gtk::Box::new(V, 0);
    root.set_widget_name("manager");
    win.add(&root);
    let split = gtk::Paned::new(H);
    let acc = gtk::AccelGroup::new();
    let left = gtk::Box::new(V, 0);
    let right = gtk::Box::new(V, 0);
    let p = panel(&win, &left, &acc);
    if let Some(action) = arg.to_str().filter(|s| service::ACTIONS.contains(s)) {
        let paths = std::env::args_os().skip(2).map(PathBuf::from).collect();
        if let Err(e) = p.service(action, paths)
            && !e.is_empty()
        {
            p.text(tr!("SevenZip FM — ошибка", "SevenZip FM error"), &e)
                .ok();
            std::process::exit(1)
        }
        return;
    }
    let other = panel(&win, &right, &acc);
    p.other.replace(Rc::downgrade(&other));
    other.other.replace(Rc::downgrade(&p));
    split.pack1(&left, true, true);
    split.pack2(&right, true, true);
    split.set_position(475);
    win.add_accel_group(&acc);
    let bar = gtk::MenuBar::new();
    root.add(&bar);
    for (title, items) in [
        (tr!("Файл", "File"), &file_actions()[..]),
        (
            tr!("Правка", "Edit"),
            &[
                (tr!("Выделить всё", "Select all"), "all", "<Control>a"),
                (
                    tr!("Снять выделение", "Clear selection"),
                    "none",
                    "<Control>u",
                ),
                (
                    tr!("Инвертировать выделение", "Invert selection"),
                    "invert",
                    "<Control>i",
                ),
            ],
        ),
        (
            tr!("Вид", "View"),
            &[
                (tr!("На уровень вверх", "Up one level"), "up", "BackSpace"),
                (tr!("Обновить", "Refresh"), "refresh", "<Control>r"),
            ],
        ),
        (
            tr!("Избранное", "Favorites"),
            &[
                (tr!("Домашняя папка", "Home folder"), "home", "<Alt>Home"),
                (tr!("Корень", "Root"), "root", ""),
            ],
        ),
        (
            tr!("Сервис", "Tools"),
            &[
                (tr!("Добавить к архиву…", "Add to archive…"), "add", ""),
                (tr!("Распаковать…", "Extract…"), "extract", ""),
                (tr!("Тестировать", "Test archive"), "test", ""),
                ("SHA-256", "hash", ""),
            ],
        ),
        (
            tr!("Справка", "Help"),
            &[(tr!("О программе", "About"), "about", "F1")],
        ),
    ] {
        let i = gtk::MenuItem::with_label(title);
        i.set_submenu(Some(&menu(&p, &acc, items)));
        bar.append(&i);
    }
    let tools = gtk::Box::new(H, 0);
    root.add(&tools);
    for (label, id, names) in [
        (
            tr!("Добавить", "Add"),
            "add",
            ["archive-insert", "list-add", "list-add-symbolic"],
        ),
        (
            tr!("Извлечь", "Extract"),
            "extract",
            [
                "archive-extract",
                "extract-archive",
                "folder-download-symbolic",
            ],
        ),
        (
            tr!("Тест", "Test"),
            "test",
            ["checkmark", "object-select", "object-select-symbolic"],
        ),
        (
            tr!("Копировать", "Copy"),
            "copy",
            ["edit-copy", "edit-copy-symbolic", "document-new"],
        ),
        (
            tr!("Переместить", "Move"),
            "move",
            ["edit-move", "go-next", "go-next-symbolic"],
        ),
        (
            tr!("Удалить", "Delete"),
            "delete",
            ["edit-delete", "user-trash", "edit-delete-symbolic"],
        ),
        (
            tr!("Информация", "Info"),
            "info",
            [
                "dialog-information",
                "document-properties",
                "dialog-information-symbolic",
            ],
        ),
    ] {
        if id == "copy" || id == "info" {
            tools.add(&gtk::Separator::new(V))
        }
        let icon = gtk::Image::from_gicon(
            &gio::ThemedIcon::from_names(&names),
            gtk::IconSize::LargeToolbar,
        );
        icon.set_pixel_size(32);
        icon.set_size_request(48, 36);
        icon.set_widget_name("tool-icon");
        let b = gtk::Button::new();
        let box_ = gtk::Box::new(V, 0);
        box_.add(&icon);
        box_.add(&gtk::Label::new(Some(label)));
        b.add(&box_);
        let q = p.clone();
        b.connect_clicked(move |_| q.global(id));
        tools.add(&b);
    }
    root.pack_start(&split, true, true, 0);
    let toggle = gtk::MenuItem::with_label(tr!("Две панели", "Two panes"));
    let (key, mods) = gtk::accelerator_parse("F9");
    toggle.add_accelerator("activate", &acc, key, mods, gtk::AccelFlags::VISIBLE);
    let q = p.clone();
    let r = other.clone();
    let second = right.clone();
    toggle.connect_activate(move |_| {
        if second.is_visible() {
            second.hide();
            q.view.grab_focus();
            q.active.set(true);
            r.active.set(false);
        } else {
            second.show_all();
            let dir = if r.loc.borrow().dir.as_os_str().is_empty() {
                q.loc.borrow().dir.clone()
            } else {
                r.loc.borrow().dir.clone()
            };
            r.go(dir).ok();
            split.set_position(split.allocated_width() / 2);
        }
    });
    let view_menu = bar.children()[2]
        .clone()
        .downcast::<gtk::MenuItem>()
        .unwrap()
        .submenu()
        .unwrap()
        .downcast::<gtk::Menu>()
        .unwrap();
    view_menu.append(&toggle);
    let mode = gtk::CheckMenuItem::with_label(tr!("Тёмная тема", "Dark theme"));
    mode.set_active(dark);
    let parent = win.clone();
    mode.connect_toggled(move |item| {
        let dark = item.is_active();
        set_theme(&theme, dark);
        let path = theme_path();
        if let Err(e) = fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| fs::write(path, if dark { "dark" } else { "light" }))
        {
            message(
                &parent,
                &localized!(
                    "Не удалось сохранить тему — {e}",
                    "Could not save theme — {e}"
                ),
                false,
            );
        }
    });
    view_menu.append(&mode);
    mode.show();
    toggle.show();
    win.show_all();
    right.hide();
    p.active.set(true);

    if let Err(e) = p.go(arg) {
        p.go(glib::home_dir()).ok();
        if !e.is_empty() {
            p.text(tr!("Ошибка", "Error"), &e).ok();
        }
    }
    #[cfg(test)]
    {
        assert!(gtk::accel_groups_activate(&win, key, mods));
        assert!(right.is_visible());
        assert!(gtk::accel_groups_activate(&win, key, mods));
        assert!(!right.is_visible());
        glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || win.close());
    }
    gtk::main();
    for pane in [p, other] {
        let _ = fs::remove_dir_all(pane.tmp.path());
    }
}

#[test]
#[ignore = "needs GTK display and 7z"]
fn gui_roundtrip() {
    gtk::init().unwrap();
    let css = gtk::CssProvider::new();
    for dark in [true, false, true] {
        set_theme(&css, dark)
    }
    let w = gtk::Window::new(gtk::WindowType::Toplevel);
    let root = gtk::Box::new(V, 0);
    w.add(&root);
    let p = panel(&w, &root, &gtk::AccelGroup::new());
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(dir.join("sample.txt"), "test").unwrap();
    p.go(dir.into()).unwrap();
    w.show_all();
    fn ok() {
        glib::idle_add_local_once(|| {
            for window in gtk::Window::list_toplevels() {
                if let Ok(d) = window.downcast::<gtk::Dialog>()
                    && d.is_visible()
                {
                    d.response(R::Ok);
                }
            }
        });
    }
    ok();
    p.add(vec!["sample.txt".into()]).unwrap();
    p.go(dir.join("sample.7z")).unwrap();
    assert_eq!(p.rows.borrow()[1].name, "sample.txt");
    ok();
    p.action("extract").unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("sample/sample.txt")).unwrap(),
        "test"
    );
    p.action("up").unwrap();
    assert!(p.loc.borrow().arc.is_none());
    let tar = dir.join("sample.tar");
    archive::command(dir, "a", &tar, &[], &["sample.txt".into()], "").unwrap();
    let outer = dir.join("sample.tar.xz");
    repack::compress(&tar, &outer, &outer).unwrap();
    p.go(outer.clone()).unwrap();
    fs::create_dir(dir.join("added")).unwrap();
    fs::write(dir.join("added/file"), "new").unwrap();
    p.import_files(vec![gio::File::for_path(dir.join("added")).uri()])
        .unwrap();
    assert_eq!(p.rows.borrow()[1].name, "added");
    p.view
        .selection()
        .select_path(&gtk::TreePath::from_indicesv(&[1]));
    glib::idle_add_local_once(|| {
        for window in gtk::Window::list_toplevels() {
            if let Ok(d) = window.downcast::<gtk::MessageDialog>()
                && d.is_visible()
            {
                d.response(R::Yes);
            }
        }
    });
    p.action("delete").unwrap();
    p.go(outer).unwrap();
    assert_eq!(p.rows.borrow().len(), 2);
    assert_eq!(p.rows.borrow()[1].name, "sample.txt");
    w.close();
    run_window(dir.into());
}
