//! Translate the selected Clang compile commands for the GCC syntax judge.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use slip_model::json::{self, Value};

/// The GCC arguments and the exact Clang-only options removed from this command.
pub(super) struct Arguments {
    pub(super) argv: Vec<OsString>,
    pub(super) dropped: Vec<Vec<OsString>>,
}

/// Removes documented Clang spellings. Unknown compiler options reach GCC,
/// which can report a baseline failure if the original command is unsupported.
pub(super) fn translate(
    command: &slip_model::Command,
    map_path: impl Fn(&Path) -> PathBuf,
) -> Result<Arguments, String> {
    let cwd = Path::new(OsStr::from_bytes(&command.directory));
    let mapped = |path: &[u8]| {
        let path = Path::new(OsStr::from_bytes(path));
        if path.is_absolute() { map_path(path) } else { map_path(&cwd.join(path)) }
    };
    let mut result = Arguments { argv: Vec::new(), dropped: Vec::new() };
    let mut args = command.argv.iter().skip(1);
    while let Some(arg) = args.next() {
        let arg = arg.as_slice();
        let text = OsStr::from_bytes(arg);
        if matches!(arg, b"-o" | b"-MF" | b"-MT" | b"-MQ") {
            operand(args.next(), text)?;
        } else if matches!(arg, b"-c" | b"-M" | b"-MM" | b"-MD" | b"-MMD" | b"-MP" | b"-MG") {
            // Syntax judging creates neither object files nor dependency files.
        } else if matches!(
            arg,
            b"-Xclang" | b"-ivfsoverlay" | b"-resource-dir" | b"--config" | b"-MJ"
        ) {
            result.dropped.push(vec![
                text.to_owned(),
                OsStr::from_bytes(operand(args.next(), text)?).to_owned(),
            ]);
        } else if clang_only(arg) {
            result.dropped.push(vec![text.to_owned()]);
        } else if matches!(
            arg,
            b"-I"
                | b"-isystem"
                | b"-iquote"
                | b"-idirafter"
                | b"-include"
                | b"-imacros"
                | b"-isysroot"
                | b"--sysroot"
        ) {
            result.argv.push(text.to_owned());
            let operand = operand(args.next(), text)?;
            if operand.starts_with(b"=")
                || operand.starts_with(b"$SYSROOT")
                || (matches!(arg, b"-include" | b"-imacros")
                    && !cwd.join(OsStr::from_bytes(operand)).exists())
            {
                // GCC also searches for these operands through its include paths.
                result.argv.push(OsStr::from_bytes(operand).to_owned());
            } else {
                result.argv.push(mapped(operand).into_os_string());
            }
        } else if let Some((prefix, path)) = joined_path(arg) {
            let mut new = OsStr::from_bytes(prefix).to_owned();
            // GCC interprets a leading '=' relative to its selected sysroot.
            if path.starts_with(b"=") || path.starts_with(b"$SYSROOT") || path == b"-" {
                new.push(OsStr::from_bytes(path));
            } else {
                new.push(mapped(path));
            }
            result.argv.push(new);
        } else if matches!(arg, b"-D" | b"-U" | b"-x" | b"-std" | b"-B") {
            result.argv.push(text.to_owned());
            result.argv.push(OsStr::from_bytes(operand(args.next(), text)?).to_owned());
        } else if !arg.starts_with(b"-") && !arg.starts_with(b"@") {
            result.argv.push(mapped(arg).into_os_string());
        } else {
            result.argv.push(text.to_owned());
        }
    }
    Ok(result)
}

fn joined_path(arg: &[u8]) -> Option<(&[u8], &[u8])> {
    [b"-I".as_slice(), b"-isystem", b"-iquote", b"-idirafter", b"-isysroot", b"--sysroot="]
        .into_iter()
        .find_map(|prefix| {
            let path = arg.strip_prefix(prefix)?;
            (!path.is_empty()).then_some((prefix, path))
        })
}

fn operand<'a>(next: Option<&'a Vec<u8>>, flag: &OsStr) -> Result<&'a [u8], String> {
    next.map(Vec::as_slice)
        .ok_or_else(|| format!("missing argument after {}", flag.to_string_lossy()))
}

fn clang_only(arg: &[u8]) -> bool {
    let warning = arg
        .strip_prefix(b"-Werror=")
        .or_else(|| arg.strip_prefix(b"-Wno-error="))
        .or_else(|| arg.strip_prefix(b"-Wno-"))
        .or_else(|| arg.strip_prefix(b"-W"));
    matches!(
        warning,
        Some(
            b"unguarded-availability-new"
                | b"c++98-compat-extra-semi"
                | b"covered-switch-default"
                | b"string-conversion"
                | b"global-constructors"
                | b"gnu-zero-variadic-macro-arguments"
        )
    ) || matches!(
        arg,
        b"--no-default-config"
            | b"-fno-crash-diagnostics"
            | b"-fms-compatibility"
            | b"-fdelayed-template-parsing"
            | b"-fno-delayed-template-parsing"
            | b"-stdlib=libstdc++"
    ) || arg.starts_with(b"-fms-compatibility-version=")
        || arg.starts_with(b"-resource-dir=")
        || arg.starts_with(b"--config=")
}

/// Real directories preserve lookup of quoted sibling and parent includes.
/// Untouched leaves point to the source tree. Only replacements copy bytes.
pub(super) struct Image {
    source: PathBuf,
    shadow: PathBuf,
}

impl Image {
    pub(super) fn materialize(source: &Path, shadow: &Path, vfs: &Path) -> Result<Self, String> {
        let contents = fs::read(vfs).map_err(|err| format!("{}: {err}", vfs.display()))?;
        let overlay = json::parse(&contents).map_err(|err| format!("{}: {err}", vfs.display()))?;
        let patches = overlay_files(&overlay, source)?;
        let image = Self { source: source.to_path_buf(), shadow: shadow.to_path_buf() };
        image.mirror(source, &patches).map_err(|err| format!("GCC source image: {err}"))?;
        if let Some(missing) = patches
            .keys()
            .find(|file| !fs::symlink_metadata(image.path(file)).is_ok_and(|m| m.is_file()))
        {
            return Err(format!("GCC source image did not stage {}", missing.display()));
        }
        Ok(image)
    }

    pub(super) fn path(&self, path: &Path) -> PathBuf {
        // Collapse dot segments before deciding which tree owns the path. A
        // relative include argument may enter the source tree from the build.
        let mut logical = PathBuf::new();
        for component in path.components() {
            match component {
                Component::ParentDir => {
                    logical.pop();
                }
                Component::CurDir => {}
                other => logical.push(other),
            }
        }
        match logical.strip_prefix(&self.source) {
            Ok(rel) => self.shadow.join(rel),
            Err(_) => path.to_path_buf(),
        }
    }

    fn mirror(&self, source: &Path, patches: &BTreeMap<PathBuf, PathBuf>) -> std::io::Result<()> {
        let dst = self.path(source);
        fs::create_dir(&dst)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            if entry.file_name() == ".git" {
                continue;
            }
            let original = entry.path();
            let staged = dst.join(entry.file_name());
            let kind = entry.file_type()?;
            if let Some(blob) = patches.get(&original) {
                fs::copy(blob, &staged)?;
            } else if kind.is_dir() {
                self.mirror(&original, patches)?;
            } else if kind.is_symlink() {
                let target = fs::read_link(&original)?;
                let absolute = if target.is_absolute() { target } else { source.join(target) };
                std::os::unix::fs::symlink(self.path(&absolute), &staged)?;
            } else {
                std::os::unix::fs::symlink(original, &staged)?;
            }
        }
        Ok(())
    }
}

fn overlay_files(overlay: &Value, source: &Path) -> Result<BTreeMap<PathBuf, PathBuf>, String> {
    let invalid = || "malformed GCC input overlay".to_owned();
    let roots = overlay.get("roots").and_then(Value::as_array).ok_or_else(invalid)?;
    let mut patches = BTreeMap::new();
    for root in roots {
        let dir = root.get("name").and_then(Value::as_str).ok_or_else(invalid)?;
        let contents = root.get("contents").and_then(Value::as_array).ok_or_else(invalid)?;
        for entry in contents {
            let name = entry.get("name").and_then(Value::as_str).ok_or_else(invalid)?;
            let blob =
                entry.get("external-contents").and_then(Value::as_str).ok_or_else(invalid)?;
            if Path::new(name).components().count() != 1
                || !matches!(Path::new(name).components().next(), Some(Component::Normal(_)))
            {
                return Err(invalid());
            }
            let file = Path::new(dir).join(name);
            if !file.starts_with(source) || file.canonicalize().ok().as_ref() != Some(&file) {
                return Err(format!(
                    "GCC overlay path {} is outside its source image or is not canonical",
                    file.display()
                ));
            }
            if patches.insert(file, PathBuf::from(blob)).is_some() {
                return Err(invalid());
            }
        }
    }
    Ok(patches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaps_compile_paths_and_reports_clang_options_with_their_operands() {
        let command = slip_model::Command {
            directory: b"/corpus/build".to_vec(),
            argv: [
                "clang++",
                "-Xclang",
                "-fopaque-clang-flag",
                "-Werror=global-constructors",
                "-fms-compatibility",
                "-std=c++17",
                "-D",
                "CONFIG=1",
                "-I../src",
                "-isystem",
                "/vendor",
                "-c",
                "/corpus/src/a.cpp",
                "-MD",
                "-MF",
                "a.d",
                "-o",
                "a.o",
            ]
            .map(|arg| arg.as_bytes().to_vec())
            .to_vec(),
            env: Vec::new(),
        };
        let translated = translate(&command, |path| {
            path.strip_prefix("/corpus")
                .map_or_else(|_| path.to_path_buf(), |rel| Path::new("/post").join(rel))
        })
        .unwrap();
        assert_eq!(
            translated.argv,
            [
                "-std=c++17",
                "-D",
                "CONFIG=1",
                "-I/post/build/../src",
                "-isystem",
                "/vendor",
                "/post/src/a.cpp"
            ],
        );
        assert_eq!(
            translated.dropped,
            [
                vec!["-Xclang", "-fopaque-clang-flag"],
                vec!["-Werror=global-constructors"],
                vec!["-fms-compatibility"],
            ],
        );
    }
}
