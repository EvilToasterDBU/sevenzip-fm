use super::*;

struct Batch {
    files: Vec<PathBuf>,
    entries: Vec<String>,
    conflicts: Vec<String>,
}

impl Batch {
    fn new(loc: &Location, files: Vec<PathBuf>) -> Res<Self> {
        let archive = loc
            .arc
            .as_ref()
            .ok_or(tr!("Архив закрыт", "Archive closed"))?;
        if files.is_empty() {
            return Err(tr!("Нет локальных файлов", "No local files").into());
        }
        if loc.prefix.split('/').any(|part| matches!(part, "." | ".."))
            || loc.prefix.starts_with('/')
        {
            return Err(tr!("Недопустимый путь в архиве", "Invalid path inside archive").into());
        }
        let existing = archive::parse(&loc.data, &loc.prefix);
        let mut entries = vec![];
        let mut conflicts = vec![];
        for src in &files {
            let name = src
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or(tr!("Имя файла не в UTF-8", "File name is not UTF-8"))?;
            let path = io(src.canonicalize())?;
            if archive.starts_with(&path) {
                return Err(tr!(
                    "Нельзя добавить архив в себя или упаковать его родительскую папку",
                    "Cannot add an archive to itself or compress its parent folder"
                )
                .into());
            }
            let entry = format!("{}{name}", loc.prefix);
            if entries.contains(&entry) {
                return Err(localized!(
                    "Два объекта с именем {name}",
                    "Duplicate name: {name}"
                ));
            }
            if let Some(old) = existing.iter().find(|row| row.name == name) {
                if old.dir != src.is_dir() {
                    return Err(localized!(
                        "Конфликт имён файла и папки: {name}",
                        "File and folder name conflict: {name}"
                    ));
                }
                conflicts.push(entry.clone());
            }
            entries.push(entry);
        }
        Ok(Self {
            files,
            entries,
            conflicts,
        })
    }

    fn apply(self, loc: &Location) -> Res {
        let target = loc
            .arc
            .as_ref()
            .ok_or(tr!("Архив закрыт", "Archive closed"))?;
        let hidden = loc.data.trim_start().starts_with("Enter password:");
        let mut options = vec!["-sse".to_string()];
        if hidden {
            options.push("-mhe=on".into())
        }
        if !loc.password.is_empty() {
            archive::command(&loc.dir, "t", target, &[], &[], &loc.password)?;
            if target
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
            {
                options.push("-mem=AES256".into());
            }
        }
        // Build only the requested relative paths. No absolute host paths enter 7z.
        let tmp = io(tempfile::tempdir())?;
        let base = io(tmp.path().canonicalize())?;
        let dest = base.join(&loc.prefix);
        io(fs::create_dir_all(&dest))?;
        for src in &self.files {
            if base.starts_with(io(src.canonicalize())?) {
                return Err(tr!(
                    "Временная папка находится внутри источника",
                    "Temporary folder is inside the source"
                )
                .into());
            }
            drag::check(src)?;
        }
        let out = io(Command::new("cp")
            .args(["-a", "--reflink=auto", "--"])
            .args(&self.files)
            .arg(dest)
            .output())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into());
        }
        drag::check(&base)?;
        if loc.inner.is_some() || repack::rar(target) {
            return repack::edit(loc, &base, "a", &self.entries);
        }
        archive::command(&base, "a", target, &options, &self.entries, &loc.password)?;
        Ok(())
    }
}

impl Panel {
    pub fn import_files(&self, uris: Vec<glib::GString>) -> Res {
        let mut loc = self.loc.borrow().clone();
        let paths = uris
            .iter()
            .map(|u| {
                gio::File::for_uri(u).path().ok_or_else(|| {
                    tr!(
                        "Поддерживаются только локальные файлы и папки",
                        "Only local files and folders are supported"
                    )
                    .to_string()
                })
            })
            .collect::<Res<Vec<_>>>()?;

        self.load(&mut loc)?;
        let batch = Batch::new(&loc, paths)?;
        if !batch.conflicts.is_empty()
            && !message(
                &self.win,
                &localized!(
                    "Заменить совпадающие файлы и объединить папки?\n{}",
                    "Replace matching files and merge folders?\n{}",
                    batch
                        .conflicts
                        .iter()
                        .take(6)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("\n")
                ),
                true,
            )
        {
            return Ok(());
        }
        if loc.password.is_empty() && loc.data.lines().any(|l| l == "Encrypted = +") {
            loc.password = self.prompt(tr!("Пароль архива", "Archive password"), "", true)?;
        }
        let current = loc.clone();
        let result = work(&self.win, move || batch.apply(&current));
        if result.is_err() {
            loc.password = self.loc.borrow().password.clone();
        }
        self.prepare(&mut loc)?;
        self.show(loc)?;
        result
    }
}

#[test]
fn import_roundtrip() {
    for (ext, pwd) in [("zip", ""), ("7z", "pass")] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let archive = dir.join(format!("test.{ext}"));
        fs::create_dir(dir.join("inside")).unwrap();
        fs::write(dir.join("inside/keep"), "old").unwrap();
        fs::create_dir(dir.join("тест")).unwrap();
        fs::write(dir.join("тест/child"), "nested").unwrap();
        fs::write(dir.join("-a #1"), "new").unwrap();
        let opts = if pwd.is_empty() {
            vec![]
        } else {
            vec!["-mhe=on".into()]
        };
        archive::command(dir, "a", &archive, &opts, &["inside".into()], pwd).unwrap();
        let mut loc = Location {
            dir: dir.into(),
            arc: Some(archive.clone()),
            inner: None,
            prefix: "inside/".into(),
            password: pwd.into(),
            data: archive::list(&archive, pwd).unwrap(),
        };
        let paths = vec![dir.join("тест"), dir.join("-a #1")];
        assert!(Batch::new(&loc, vec![dir.into()]).is_err());
        assert!(Batch::new(&loc, vec![archive.clone()]).is_err());
        Batch::new(&loc, paths.clone())
            .unwrap()
            .apply(&loc)
            .unwrap();
        loc.data = archive::list(&archive, pwd).unwrap();
        assert_eq!(Batch::new(&loc, paths).unwrap().conflicts.len(), 2);
        if !pwd.is_empty() {
            assert!(archive::list(&archive, "").is_err())
        }
        archive::command(dir, "x", &archive, &["-oout".into()], &[], pwd).unwrap();
        for (f, data) in [("keep", "old"), ("тест/child", "nested"), ("-a #1", "new")] {
            assert_eq!(
                fs::read_to_string(dir.join("out/inside").join(f)).unwrap(),
                data
            );
        }
        assert!(dir.join("тест/child").is_file());
    }
}

#[test]
fn edit_compressed_tar() {
    for suffix in ["xz", "gz", "bz2", "zst", "lzma"] {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        fs::create_dir(d.join("inside")).unwrap();
        fs::write(d.join("inside/keep"), "keep").unwrap();
        fs::create_dir(d.join("папка")).unwrap();
        fs::write(d.join("папка/test.txt"), "test").unwrap();
        fs::write(d.join("file #1"), "payload").unwrap();
        let path = d.join(format!("test.tar.{suffix}"));
        let tar = d.join("base.tar");
        if suffix == "gz" {
            assert!(
                Command::new("tar")
                    .current_dir(d)
                    .args(["cf", "base.tar", "./inside"])
                    .status()
                    .unwrap()
                    .success()
            );
        } else {
            archive::command(d, "a", &tar, &[], &["inside".into()], "").unwrap();
        }
        repack::compress(&tar, &path, &path).unwrap();
        let open = || {
            let inner = archive::unpack_tar(&path, d).unwrap();
            let data = archive::list(&inner.path, "").unwrap();
            Location {
                dir: d.into(),
                arc: Some(path.clone()),
                inner: Some(std::sync::Arc::new(inner)),
                prefix: "inside/".into(),
                data,
                ..Default::default()
            }
        };
        let loc = open();
        Batch::new(&loc, vec![d.join("папка"), d.join("file #1")])
            .unwrap()
            .apply(&loc)
            .unwrap();
        assert!(repack::edit(&loc, d, "d", &["inside/keep".into()]).is_err());
        let next = open();
        assert_eq!(archive::parse(&next.data, "inside/").len(), 3);
        assert!(next.data.contains("inside/папка/test.txt"));
        repack::edit(
            &next,
            d,
            "d",
            &["inside/папка".into(), "inside/file #1".into()],
        )
        .unwrap();
        let end = open();
        assert_eq!(archive::parse(&end.data, "inside/").len(), 1);
        assert!(!end.data.contains("test.txt"));
        assert!(end.data.contains("inside/keep"));
        assert!(d.join("папка/test.txt").exists());
    }
}
