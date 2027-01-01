use super::*;

pub const ACTIONS: [&str; 5] = [
    "--quick-7z",
    "--quick-zip",
    "--add",
    "--extract-here",
    "--extract-folder",
];

pub(super) fn destination(path: &Path, folder: bool) -> Res<PathBuf> {
    let parent = path
        .parent()
        .ok_or(tr!("Нет родительской папки", "No parent folder"))?;
    if !folder {
        return Ok(parent.into());
    }
    let mut name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or(tr!("Нет имени архива", "Missing archive name"))?;
    if name.to_ascii_lowercase().ends_with(".tar") {
        name = &name[..name.len() - 4]
    }
    if matches!(name, "" | "." | "..") {
        return Err(tr!("Недопустимое имя папки", "Invalid folder name").into());
    }
    let dir = parent.join(name);
    if dir.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
        return Err(localized!(
            "Путь занят файлом или ссылкой: {}",
            "Path occupied by a file or link: {}",
            dir.display()
        ));
    }
    Ok(dir)
}

impl Panel {
    pub fn service(&self, action: &str, paths: Vec<PathBuf>) -> Res {
        let cwd = io(std::env::current_dir())?;
        let paths = paths.into_iter().map(|p| cwd.join(p)).collect::<Vec<_>>();
        let first = paths
            .first()
            .ok_or(tr!("Не выбраны файлы", "No files selected"))?;
        if matches!(action, "--add" | "--quick-7z" | "--quick-zip") {
            let dir = first
                .parent()
                .ok_or(tr!("Нет родительской папки", "No parent folder"))?;
            let mut names = vec![];
            for path in &paths {
                if path.parent() != Some(dir) {
                    return Err(tr!(
                        "Выберите файлы из одной папки",
                        "Select files from one folder"
                    )
                    .into());
                }
                names.push(
                    path.file_name()
                        .and_then(|s| s.to_str())
                        .ok_or(tr!("Имя файла не в UTF-8", "File name is not UTF-8"))?
                        .to_owned(),
                );
            }
            self.loc.borrow_mut().dir = dir.into();
            if let Some(ext) = action.strip_prefix("--quick-") {
                return quick_pack(dir, &names, ext).map(|_| ());
            }
            return self.add(names);
        }
        let mut errors = vec![];
        for path in paths {
            if let Err(e) = self.quick_extract(&path, action == "--extract-folder") {
                if e.is_empty() {
                    return Err(e);
                }
                errors.push(format!("{}\n{e}", path.display()));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("\n\n"))
        }
    }

    fn quick_extract(&self, path: &Path, folder: bool) -> Res {
        let dest = destination(path, folder)?;
        let mut loc = Location {
            dir: path.parent().unwrap().into(),
            arc: Some(path.into()),
            ..Default::default()
        };
        self.loc.borrow_mut().dir = loc.dir.clone();
        self.load(&mut loc)?;
        if loc.password.is_empty() && loc.data.lines().any(|l| l == "Encrypted = +") {
            loc.password = self.prompt(tr!("Пароль архива", "Archive password"), "", true)?;
        }
        let tar = archive::compressed_tar(path);
        let path = path.to_owned();
        work(&self.win, move || extract(&path, &dest, &loc.password, tar))
    }
}

fn extract(path: &Path, dest: &Path, pwd: &str, tar: bool) -> Res {
    let dir = path.parent().ok_or(tr!("Нет папки", "Missing folder"))?;
    let opts = [format!("-o{}", dest.display()), "-aou".into()];
    if tar {
        let tarfile = archive::unpack_tar(path, &std::env::temp_dir())?;
        let mut args = opts.to_vec();
        args.push("-ttar".into());
        archive::command(dir, "x", &tarfile.path, &args, &[], pwd)?;
    } else {
        archive::command(dir, "x", path, &opts, &[], pwd)?;
    }
    Ok(())
}

#[test]
fn context_extract() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let zip = d.join("имя #1.zip");
    fs::write(d.join("a"), "packed").unwrap();
    archive::command(d, "a", &zip, &[], &["a".into()], "").unwrap();
    fs::write(d.join("a"), "keep").unwrap();
    extract(&zip, &destination(&zip, false).unwrap(), "", false).unwrap();
    assert_eq!(fs::read_to_string(d.join("a")).unwrap(), "keep");
    assert_eq!(fs::read_to_string(d.join("a_1")).unwrap(), "packed");
    let gz = d.join("bundle.tar.gz");
    archive::command(d, "a", &d.join("bundle.tar"), &[], &["a".into()], "").unwrap();
    archive::command(d, "a", &gz, &["-tgzip".into()], &["bundle.tar".into()], "").unwrap();
    extract(&gz, &destination(&gz, true).unwrap(), "", true).unwrap();
    assert_eq!(fs::read_to_string(d.join("bundle/a")).unwrap(), "keep");
}

fn quick_pack(dir: &Path, names: &[String], ext: &str) -> Res<PathBuf> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    let first = dir.join(&names[0]);
    let base = if names.len() > 1 {
        dir.file_name()
    } else if first.is_dir() {
        first.file_name()
    } else {
        first.file_stem()
    }
    .and_then(|s| s.to_str())
    .unwrap_or("Archive");
    // Only publish complete archives. Never update an unrelated existing file.
    let tmp = io(tempfile::tempdir_in(dir))?;
    let staged = tmp.path().join(format!("archive.{ext}"));
    archive::command(
        dir,
        "a",
        &staged,
        &[format!("-t{ext}"), "-sse".into()],
        names,
        "",
    )?;
    for n in 1u64.. {
        let name = if n == 1 {
            format!("{base}.{ext}")
        } else {
            format!("{base} ({n}).{ext}")
        };
        let path = dir.join(name);
        match renameat_with(CWD, &staged, CWD, &path, RenameFlags::NOREPLACE) {
            Ok(()) => return Ok(path),
            Err(rustix::io::Errno::EXIST) => continue,
            Err(e) => return Err(format!("{} — {e}", path.display())),
        }
    }
    unreachable!()
}

#[test]
fn quick_formats() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("Мои файлы");
    fs::create_dir_all(dir.join("data.1")).unwrap();
    fs::write(dir.join("data.1/a"), "test").unwrap();
    fs::write(dir.join("-файл #1.txt"), "test").unwrap();
    fs::write(dir.join("-файл #1.zip"), "keep").unwrap();
    for (names, ext, out) in [
        (vec!["-файл #1.txt".into()], "zip", "-файл #1 (2).zip"),
        (vec!["data.1".into()], "7z", "data.1.7z"),
        (
            vec!["data.1".into(), "-файл #1.txt".into()],
            "zip",
            "Мои файлы.zip",
        ),
    ] {
        let path = quick_pack(&dir, &names, ext).unwrap();
        assert_eq!(path, dir.join(out));
        archive::command(&dir, "t", &path, &[], &[], "").unwrap();
        assert_eq!(
            archive::parse(&archive::list(&path, "").unwrap(), "").len(),
            names.len()
        );
    }
    assert_eq!(
        fs::read_to_string(dir.join("-файл #1.zip")).unwrap(),
        "keep"
    );
}
