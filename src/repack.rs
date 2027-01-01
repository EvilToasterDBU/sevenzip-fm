use super::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

pub type Stamp = (u64, u64, u64, i64, i64);
pub fn stamp(path: &Path) -> Res<Stamp> {
    let m = io(path.metadata())?;
    Ok((m.dev(), m.ino(), m.len(), m.ctime(), m.ctime_nsec()))
}

pub fn rar(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("rar"))
}

fn checked(cmd: &mut Command) -> Res {
    let output = io(cmd
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output())?;
    if !output.status.success() {
        return Err(format!(
            "{} ({})\n{}\n{}",
            cmd.get_program().to_string_lossy(),
            output.status,
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        ));
    }
    Ok(())
}

pub(crate) fn compress(tar: &Path, original: &Path, out: &Path) -> Res {
    let suffix = original
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let tool = match suffix.as_str() {
        "xz" | "txz" => "xz",
        "gz" | "tgz" => "gzip",
        "bz2" | "tbz" | "tbz2" => "bzip2",
        "zst" | "tzst" => "zstd",
        "lzma" => "lzma",
        _ => return Err(tr!("Неизвестный формат сжатия", "Unknown compression format").into()),
    };
    let mut cmd = Command::new(tool);
    if tool == "gzip" {
        cmd.arg("-n");
    }
    if tool == "zstd" {
        cmd.arg("-q");
    }
    cmd.args(["-c", "--"])
        .arg(tar)
        .stdout(io(fs::File::create_new(out))?);
    checked(&mut cmd).map_err(|e| {
        localized!(
            "Ошибка сжатия ({tool}): {e}",
            "Compression failed ({tool}): {e}"
        )
    })
}

fn rar_edit(loc: &Location, dir: &Path, op: &str, copy: &Path, entries: &[String]) -> Res {
    if !loc.password.is_empty() || loc.data.lines().any(|l| l == "Encrypted = +") {
        return Err(tr!(
            "Для зашифрованных RAR доступно только чтение",
            "Encrypted RAR archives are read-only"
        )
        .into());
    }
    if entries.iter().any(|s| s.contains(['*', '?', '\\'])) {
        return Err(tr!(
            "RAR не поддерживает эти символы в именах",
            "Unsupported characters in RAR entry names"
        )
        .into());
    }
    let exe = glib::find_program_in_path("rar")
        .or_else(|| {
            let p = glib::home_dir().join(".local/bin/rar");
            p.is_file().then_some(p)
        })
        .ok_or(tr!(
            "Для изменения RAR нужен rar от RARLAB. Утилита unrar поддерживает только чтение.",
            "Editing RAR archives requires rar from RARLAB. unrar only supports reading."
        ))?;
    io(fs::copy(loc.arc.as_ref().unwrap(), copy))?;
    checked(
        Command::new(exe)
            .current_dir(dir)
            .args([op, "-cfg-", "-@", "-p-", "-y", "--"])
            .arg(copy)
            .args(entries),
    )?;
    if !copy.exists() {
        return Err(tr!(
            "RAR удалил бы весь архив. Оригинал сохранён.",
            "This would delete the entire RAR archive. Original preserved."
        )
        .into());
    }
    Ok(())
}

// Work on private copies. The last rename stays on the original filesystem.
pub fn edit(loc: &Location, dir: &Path, op: &str, entries: &[String]) -> Res {
    let original = loc
        .arc
        .as_ref()
        .ok_or(tr!("Нет открытого архива", "No open archive"))?;
    if entries.is_empty() {
        return Err(tr!("Нет выбранных объектов", "No selected items").into());
    }
    let before = stamp(original)?;
    let meta = io(original.metadata())?;
    if meta.permissions().readonly() {
        return Err(tr!("Архив только для чтения", "Read-only archive").into());
    }
    let tmp = io(tempfile::tempdir_in(&loc.dir))?;
    let out = tmp.path().join(original.file_name().unwrap());
    if let Some(inner) = &loc.inner {
        if inner.stamp != before {
            return Err(tr!(
                "Архив изменился на диске. Обновите список (Ctrl+R).",
                "Archive changed on disk. Refresh the list (Ctrl+R)."
            )
            .into());
        }
        let workspace = io(tempfile::tempdir())?;
        let tar = workspace.path().join("updated.tar");
        io(fs::copy(&inner.path, &tar))?;
        if loc.dot_paths() {
            edit_dot_tar(loc, dir, op, &tar, entries)?;
        } else {
            archive::command(dir, op, &tar, &["-ttar".into(), "-sse".into()], entries, "")?;
        }
        archive::command(dir, "t", &tar, &["-ttar".into()], &[], "")?;
        verify_changes(&tar, op, entries)?;
        compress(&tar, original, &out)?;
    } else if rar(original) {
        rar_edit(loc, dir, op, &out, entries)?;
        verify_changes(&out, op, entries)?;
    } else {
        return Err(tr!("Неподдерживаемый тип архива", "Unsupported archive type").into());
    }
    archive::command(dir, "t", &out, &[], &[], "")?;
    io(fs::set_permissions(
        &out,
        fs::Permissions::from_mode(meta.mode() & 0o777),
    ))?;
    io(io(fs::File::open(&out))?.sync_all())?;
    if stamp(original)? != before {
        return Err(tr!(
            "Архив изменён другой программой, запись отменена",
            "Another program modified this archive. Save cancelled."
        )
        .into());
    }
    io(fs::rename(out, original))
}

// 7z normalizes leading ./ on command-line arguments and can silently miss
// the corresponding member on deletion. GNU tar accepts literal member names.
fn edit_dot_tar(loc: &Location, dir: &Path, op: &str, tar: &Path, entries: &[String]) -> Res {
    let mut remove = Vec::new();
    for raw in loc.data.lines().filter_map(|s| s.strip_prefix("Path = ")) {
        let name = raw.trim_start_matches("./");
        if !entries.iter().any(|entry| {
            name == entry || name.strip_prefix(entry).is_some_and(|s| s.starts_with('/'))
        }) {
            continue;
        }
        if Path::new(name)
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err(tr!("Недопустимый путь", "Invalid path").into());
        }
        if op == "d" || dir.join(name).is_file() {
            remove.push(raw);
        }
    }
    if !remove.is_empty() {
        checked(
            Command::new("tar")
                .env_remove("TAR_OPTIONS")
                .args(["--delete", "--no-wildcards", "--no-recursion", "-f"])
                .arg(tar)
                .arg("--")
                .args(remove),
        )?;
    }
    if op == "a" {
        checked(
            Command::new("tar")
                .current_dir(dir)
                .env_remove("TAR_OPTIONS")
                .args(["--append", "-f"])
                .arg(tar)
                .arg("--")
                .args(entries.iter().map(|e| format!("./{e}"))),
        )?;
    }
    Ok(())
}

fn verify_changes(path: &Path, op: &str, entries: &[String]) -> Res {
    let data = archive::list(path, "")?;
    let paths = data
        .lines()
        .filter_map(|s| s.strip_prefix("Path = "))
        .map(|s| s.trim_start_matches("./").trim_end_matches('/'))
        .collect::<std::collections::BTreeSet<_>>();
    for entry in entries {
        let prefix = format!("{entry}/");
        let present = paths.contains(entry.as_str())
            || paths
                .range(prefix.as_str()..)
                .next()
                .is_some_and(|s| s.starts_with(&prefix));
        if present != (op == "a") {
            return Err(localized!(
                "Не удалось подтвердить изменение записи «{entry}». Оригинал сохранён.",
                "Could not verify the change to “{entry}”. Original preserved."
            ));
        }
    }
    Ok(())
}
