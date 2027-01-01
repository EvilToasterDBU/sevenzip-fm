use std::{
    collections::BTreeMap,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
#[derive(Default, Clone, Debug)]
pub struct Item {
    pub name: String,
    pub dir: bool,
    pub executable: bool,
    pub size: u64,
    pub packed: String,
    pub date: String,
    pub attr: String,
    pub crc: String,
    pub method: String,
}
pub fn parse(s: &str, prefix: &str) -> Vec<Item> {
    let mut rows = BTreeMap::new();
    let s = s
        .trim_start()
        .strip_prefix("Enter password:\n")
        .unwrap_or(s);
    for record in s.split("\n\n") {
        let mut fields = record.lines().filter_map(|l| l.split_once(" = "));
        let Some(("Path", path)) = fields.next() else {
            continue;
        };
        let path = path.trim_start_matches("./");
        let Some(rest) = path.strip_prefix(prefix) else {
            continue;
        };
        let name = rest.split('/').next().unwrap();
        if name.is_empty() || name == "." || name == ".." {
            continue;
        }
        let row = rows.entry(name.to_string()).or_insert_with(|| Item {
            name: name.into(),
            ..Default::default()
        });
        if rest.contains('/') {
            row.dir = true;
            continue;
        }
        for (k, v) in fields {
            match k {
                "Size" => row.size = v.parse().unwrap_or_default(),
                "Packed Size" => row.packed = v.into(),
                "Modified" => row.date = v.split('.').next().unwrap().into(),
                "Mode" => {
                    row.executable = v.starts_with('-') && v.contains('x');
                    row.attr = v.into();
                }
                "Attributes" => {
                    row.attr = v.into();
                    row.dir |= v.starts_with('D')
                }
                "Folder" => row.dir |= v == "+",
                "CRC" => row.crc = v.into(),
                "Method" => row.method = v.into(),
                _ => (),
            }
        }
    }
    rows.into_values().collect()
}
pub fn command(
    dir: &Path,
    op: &str,
    archive: &Path,
    options: &[String],
    files: &[String],
    password: &str,
) -> Result<String, String> {
    let mut cmd = Command::new("7z");
    cmd.current_dir(dir)
        .args([op, "-sccUTF-8", "-spd", "-bb0"])
        .args(options);
    if op == "a" && !password.is_empty() {
        cmd.arg("-p");
    }
    cmd.arg("--")
        .arg(archive)
        .args(files)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("7z: {e}"))?;
    let mut stdin = child.stdin.take().unwrap();
    if !password.is_empty() {
        let _ = writeln!(stdin, "{password}\n{password}");
    }
    drop(stdin);
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(stdout)
    } else {
        Err(format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stderr),
            stdout
                .lines()
                .rev()
                .take(12)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }
}
pub fn list(path: &Path, password: &str) -> Result<String, String> {
    command(
        path.parent().unwrap(),
        "l",
        path,
        &["-slt".into(), "-ba".into()],
        &[],
        password,
    )
}
pub fn compressed_tar(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    [
        ".tar.gz",
        ".tar.xz",
        ".tar.bz2",
        ".tar.zst",
        ".tar.lzma",
        ".tgz",
        ".txz",
        ".tbz",
        ".tbz2",
        ".tzst",
    ]
    .iter()
    .any(|ext| name.ends_with(ext))
}

pub struct InnerTar {
    pub stamp: super::repack::Stamp,
    pub path: std::path::PathBuf,
    _tmp: tempfile::TempDir,
}

pub fn unpack_tar(path: &Path, base: &Path) -> Result<InnerTar, String> {
    let stamp = super::repack::stamp(path)?;
    let tmp = super::io(tempfile::tempdir_in(base))?;
    let tar = tmp.path().join("content.tar");
    let file = super::io(std::fs::File::create_new(&tar))?;
    let out = super::io(
        Command::new("7z")
            .args(["x", "-so", "-bsp0", "-spd", "--"])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(file)
            .stderr(Stdio::piped())
            .output(),
    )?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Ok(InnerTar {
        stamp,
        path: tar,
        _tmp: tmp,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        std::fs::create_dir(d.join("тест")).unwrap();
        std::fs::write(d.join("тест/-a = *.txt"), "hello").unwrap();
        for (ext, pwd) in [("zip", ""), ("7z", "pass")] {
            let a = d.join(format!("a.{ext}"));
            let opts = if ext == "7z" {
                vec!["-mhe=on".into()]
            } else {
                vec![]
            };
            command(d, "a", &a, &opts, &["тест".into()], pwd).unwrap();
            let s = list(&a, pwd).unwrap();
            assert!(parse(&s, "")[0].dir);
            assert_eq!(parse(&s, "тест/")[0].size, 5);
            command(d, "t", &a, &[], &[], pwd).unwrap();
            command(
                d,
                "x",
                &a,
                &["-oout".into(), "-aoa".into()],
                &["тест/-a = *.txt".into()],
                pwd,
            )
            .unwrap();
            assert_eq!(
                std::fs::read_to_string(d.join("out/тест/-a = *.txt")).unwrap(),
                "hello"
            );
            command(d, "d", &a, &[], &["тест".into()], pwd).unwrap();
            assert!(parse(&list(&a, pwd).unwrap(), "").is_empty());
        }
    }
}
