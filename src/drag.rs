use super::*;
use gtk::{DestDefaults, TargetEntry, TargetFlags};
use std::path::Component;

const URI: &str = "text/uri-list";

pub(super) fn check(path: &Path) -> Res {
    let kind = io(path.symlink_metadata())?.file_type();
    if kind.is_dir() {
        for child in io(fs::read_dir(path))? {
            check(&io(child)?.path())?;
        }
    } else if !kind.is_file() {
        return Err(tr!(
            "Перетаскивание ссылок и специальных файлов не поддерживается",
            "Dragging links and special files is unsupported"
        )
        .into());
    }
    Ok(())
}

// Strip the current archive folder, but retain the selected subtrees.
fn stage(loc: &Location, names: &[String], temp: &Path) -> Res<Vec<PathBuf>> {
    let archive = loc
        .source()
        .ok_or(tr!("Откройте архив", "Open an archive"))?;
    if names.is_empty() {
        return Err(String::new());
    }
    let paths: Vec<_> = names
        .iter()
        .map(|name| format!("{}{name}", loc.prefix))
        .collect();
    if paths.iter().any(|s| {
        Path::new(s)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    }) {
        return Err(tr!("Некорректный путь в архиве", "Invalid archive path").into());
    }
    let dir = io(tempfile::tempdir_in(temp))?;
    let mut opts = vec![format!("-o{}", dir.path().display()), "-aos".into()];
    if loc.dot_paths() {
        opts.extend(paths.iter().map(|n| format!("-i!./{n}")));
    }
    archive::command(&loc.dir, "x", archive, &opts, &paths, &loc.password)?;
    check(dir.path())?;
    let result = paths
        .iter()
        .map(|name| dir.path().join(name))
        .collect::<Vec<_>>();
    for file in &result {
        io(file.symlink_metadata())?;
    }
    let _ = dir.keep();
    Ok(result)
}

impl Panel {
    pub fn drag_mode(&self, archive: bool) {
        let action = gdk::DragAction::COPY;
        if archive {
            self.view.drag_dest_set(
                DestDefaults::ALL,
                &[TargetEntry::new(URI, TargetFlags::OTHER_APP, 0)],
                action,
            );
        } else {
            self.view.drag_dest_set(
                DestDefaults::ALL,
                &[TargetEntry::new(URI, TargetFlags::SAME_APP, 0)],
                action,
            );
        }
    }

    fn receive(&self, x: i32, y: i32, data: &gtk::SelectionData) -> Res {
        let mut dest = self.loc.borrow().dir.clone();
        let (x, y) = self.view.convert_widget_to_bin_window_coords(x, y);
        if let Some((Some(path), _, _, _)) = self.view.path_at_pos(x, y)
            && let Some(iter) = self.store.iter(&path)
        {
            let name = self.store.value(&iter, 1).get::<String>().unwrap();
            let folder = dest.join(name);
            if folder.is_dir() {
                dest = folder;
            }
        }
        let mut files = vec![];
        for uri in data.uris() {
            let src = gio::File::for_uri(&uri)
                .path()
                .ok_or(tr!("Нет локального пути", "No local path"))?;
            let name = src
                .file_name()
                .ok_or(tr!("Нет имени файла", "Missing file name"))?;
            if dest.join(name).symlink_metadata().is_ok() {
                return Err(localized!(
                    "Уже существует: {}",
                    "Already exists: {}",
                    dest.join(name).display()
                ));
            }
            files.push(src);
        }
        if files.is_empty() {
            return Ok(());
        }
        work(&self.win, move || {
            let out = io(Command::new("cp")
                .args(["-a", "-n", "--"])
                .args(files)
                .arg(dest)
                .output())?;
            if out.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).into())
            }
        })?;
        self.action("refresh")
    }
}

pub fn connect(p: &Rc<Panel>) {
    p.view.set_rubber_banding(true);
    // Let GTK handle range selection. Delay a plain click on selected rows
    // until release, so a drag preserves the complete selection.
    let pending = Rc::new(RefCell::new(None));
    let press = pending.clone();
    let q = p.clone();
    p.view.connect_button_press_event(move |v, e| {
        press.take();
        if e.button() != 1
            || e.state()
                .intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK)
            || q.loc.borrow().arc.is_none()
            || e.window() != v.bin_window()
        {
            return glib::Propagation::Proceed;
        }
        let (x, y) = e.position();
        let (x, y) = (x as i32, y as i32);
        if e.event_type() == gdk::EventType::DoubleButtonPress
            && let Some((Some(path), Some(col), _, _)) = v.path_at_pos(x, y)
        {
            gtk::prelude::TreeViewExt::set_cursor(v, &path, gtk::TreeViewColumn::NONE, false);
            v.row_activated(&path, &col);
            return glib::Propagation::Stop;
        }
        if e.event_type() == gdk::EventType::ButtonPress
            && let Some((Some(path), col, cell_x, _)) = v.path_at_pos(x, y)
            && let Some(iter) = q.store.iter(&path)
            && let Ok(name) = q.store.value(&iter, 1).get::<String>()
            && name != ".."
            && (v.selection().path_is_selected(&path)
                || (col == v.column(0)
                    && cell_x < 32 + v.create_pango_layout(Some(&name)).pixel_size().0))
        {
            v.grab_focus();
            if !v.selection().path_is_selected(&path) {
                gtk::prelude::TreeViewExt::set_cursor(v, &path, gtk::TreeViewColumn::NONE, false);
            }
            press.replace(Some((x, y, path)));
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    let motion = pending.clone();
    p.view.connect_motion_notify_event(move |v, e| {
        let (x, y) = e.position();
        if let Some((sx, sy, _)) = motion.borrow().as_ref().cloned()
            && e.state().contains(gdk::ModifierType::BUTTON1_MASK)
            && v.drag_check_threshold(sx, sy, x as i32, y as i32)
        {
            let targets = gtk::TargetList::new(&[TargetEntry::new(URI, TargetFlags::empty(), 0)]);
            if let Some(ctx) =
                v.drag_begin_with_coordinates(&targets, gdk::DragAction::COPY, 1, Some(e), -1, -1)
            {
                ctx.drag_set_icon_name("application-x-7z-compressed", 0, 0);
            }
        } else {
            return glib::Propagation::Proceed;
        }
        motion.take();
        glib::Propagation::Stop
    });
    p.view.connect_button_release_event(move |v, e| {
        if e.button() == 1
            && let Some((_, _, path)) = pending.take()
        {
            gtk::prelude::TreeViewExt::set_cursor(v, &path, gtk::TreeViewColumn::NONE, false);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    let cached = Rc::new(RefCell::new(None::<Res<Vec<PathBuf>>>));
    let state = cached.clone();
    let q = p.clone();
    p.view.connect_drag_begin(move |_, ctx| {
        state.take();
        if q.selected().is_empty() {
            ctx.drag_cancel();
        }
    });
    let q = p.clone();
    let state = cached.clone();
    p.view.connect_drag_data_get(move |_, _, data, _, _| {
        // A destination can ask for the same URI list more than once.
        if state.borrow().is_none() {
            let names = q.selected().into_iter().map(|x| x.name).collect::<Vec<_>>();
            q.status
                .set_text(tr!("  Извлечение файлов…", "  Extracting files…"));
            let result = stage(&q.loc.borrow(), &names, q.tmp.path());
            state.replace(Some(result));
        }
        if let Some(Ok(paths)) = state.borrow().as_ref() {
            let uris = paths
                .iter()
                .map(|p| gio::File::for_path(p).uri())
                .collect::<Vec<_>>();
            data.set_uris(&uris.iter().map(|u| u.as_str()).collect::<Vec<_>>());
        }
    });
    let q = p.clone();
    p.view.connect_drag_end(move |_, _| {
        q.status();
        if let Some(Err(e)) = cached.take()
            && !e.is_empty()
        {
            let p = q.clone();
            glib::idle_add_local_once(move || {
                if e.to_lowercase().contains("password") {
                    if let Ok(pwd) = p.prompt(
                        tr!(
                            "Введите пароль и повторите перетаскивание",
                            "Enter the password and drag again"
                        ),
                        "",
                        true,
                    ) {
                        p.loc.borrow_mut().password = pwd;
                    }
                } else {
                    p.text(tr!("Ошибка извлечения", "Extraction failed"), &e)
                        .ok();
                }
            });
        }
    });
    let q = p.clone();
    p.view
        .connect_drag_data_received(move |_, _, x, y, data, _, _| {
            if q.loc.borrow().arc.is_some() {
                let p = q.clone();
                let uris = data.uris();
                glib::idle_add_local_once(move || {
                    if let Err(e) = p.import_files(uris)
                        && !e.is_empty()
                    {
                        p.text(
                            tr!("Ошибка добавления в архив", "Could not add to archive"),
                            &e,
                        )
                        .ok();
                    }
                });
            } else if let Err(e) = q.receive(x, y, data) {
                let p = q.clone();
                glib::idle_add_local_once(move || {
                    p.text(tr!("Ошибка извлечения", "Extraction failed"), &e)
                        .ok();
                });
            }
        });
}

#[test]
fn nested_drag() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::create_dir_all(dir.join("папка/sub")).unwrap();
    for f in ["sub/test", "a #%.txt", "skip"] {
        fs::write(dir.join("папка").join(f), f).unwrap()
    }
    let a = dir.join("drag.7z");
    archive::command(dir, "a", &a, &[], &["папка".into()], "").unwrap();
    let loc = Location {
        dir: dir.into(),
        arc: Some(a),
        prefix: "папка/".into(),
        ..Default::default()
    };
    let paths = stage(&loc, &["sub".into(), "a #%.txt".into()], dir).unwrap();
    assert_eq!(
        fs::read_to_string(paths[0].join("test")).unwrap(),
        "sub/test"
    );
    assert_eq!(fs::read_to_string(&paths[1]).unwrap(), "a #%.txt");
    assert!(!paths[1].parent().unwrap().join("skip").exists());
    assert!(stage(&loc, &["..".into()], dir).is_err());
}

#[test]
fn compressed_tar_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let path = if let Some(source) = std::env::var_os("SEVENZIP_TEST_TAR_XZ") {
        PathBuf::from(source)
    } else {
        fs::create_dir(d.join("folder")).unwrap();
        fs::write(d.join("folder/GPLv3.txt"), "test").unwrap();
        archive::command(d, "a", &d.join("sample.tar"), &[], &["folder".into()], "").unwrap();
        let file = d.join("sample.tar.xz");
        archive::command(d, "a", &file, &["-txz".into()], &["sample.tar".into()], "").unwrap();
        file
    };
    assert!(archive::compressed_tar(&path));
    let inner = archive::unpack_tar(&path, d).unwrap();
    let data = archive::list(&inner.path, "").unwrap();
    let root = archive::parse(&data, "");
    assert!(root[0].dir);
    let prefix = format!("{}/", root[0].name);
    let rows = archive::parse(&data, &prefix);
    let file = rows.iter().find(|r| r.name == "GPLv3.txt").unwrap();
    let loc = Location {
        dir: d.into(),
        arc: Some(path),
        inner: Some(std::sync::Arc::new(inner)),
        prefix,
        ..Default::default()
    };
    let selected = stage(&loc, std::slice::from_ref(&file.name), d).unwrap();
    assert_eq!(fs::metadata(&selected[0]).unwrap().len(), file.size);
    println!("{}{}: {} bytes", loc.prefix, file.name, file.size);
}
