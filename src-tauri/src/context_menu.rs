//! Adds or removes a "用 toMP3 提取音频" entry in the file manager's context menu.
//! Everything is per-user, so no admin rights are needed.

use std::path::{Path, PathBuf};

pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "m4v", "mkv", "webm", "mov", "avi", "flv", "f4v", "wmv", "asf", "ts", "m2ts", "mts",
    "mpg", "mpeg", "vob", "3gp", "3g2", "rm", "rmvb", "ogv", "mxf", "dv", "wtv",
];
pub const LABEL: &str = "用 toMP3 提取音频";

/// The path the menu should launch. Inside an AppImage `current_exe` points into a
/// temporary mount, so the AppImage file itself is used instead.
pub fn exe_path() -> Result<PathBuf, String> {
    if cfg!(target_os = "linux") {
        if let Some(p) = std::env::var_os("APPIMAGE") {
            return Ok(p.into());
        }
    }
    std::env::current_exe().map_err(|e| e.to_string())
}

pub fn install() -> Result<(), String> {
    imp::install(&exe_path()?)
}

pub fn uninstall() -> Result<(), String> {
    imp::uninstall()
}

pub fn is_installed() -> bool {
    imp::is_installed()
}

#[cfg(test)]
mod tests {
    #[test]
    fn uninstall_hook_covers_every_extension() {
        let hooks = include_str!("../windows/hooks.nsh");
        for ext in super::VIDEO_EXTS {
            assert!(
                hooks.contains(&format!("TOMP3_DEL_MENU \"{ext}\"")),
                "hooks.nsh is missing {ext}"
            );
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::io::ErrorKind;
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    fn key_path(ext: &str) -> String {
        format!(r"Software\Classes\SystemFileAssociations\.{ext}\shell\toMP3")
    }

    fn err(e: std::io::Error) -> String {
        format!("写入注册表失败：{e}")
    }

    pub fn install(exe: &Path) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let exe = exe.display().to_string();
        for ext in VIDEO_EXTS {
            let (key, _) = hkcu.create_subkey(key_path(ext)).map_err(err)?;
            key.set_value("", &LABEL).map_err(err)?;
            key.set_value("Icon", &format!("{exe},0")).map_err(err)?;
            // Without this Explorer hides the entry when more than 15 files are selected.
            key.set_value("MultiSelectModel", &"Player").map_err(err)?;
            let (cmd, _) = key.create_subkey("command").map_err(err)?;
            cmd.set_value("", &format!("\"{exe}\" \"%1\""))
                .map_err(err)?;
        }
        Ok(())
    }

    pub fn uninstall() -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for ext in VIDEO_EXTS {
            match hkcu.delete_subkey_all(key_path(ext)) {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(format!("删除注册表项失败：{e}")),
            }
        }
        Ok(())
    }

    pub fn is_installed() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(format!(r"{}\command", key_path("mp4")))
            .is_ok()
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn data_home() -> PathBuf {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
            })
    }

    /// Quotes an argument for a .desktop `Exec=` line.
    fn desktop_quote(s: &str) -> String {
        let mut out = String::from("\"");
        for c in s.chars() {
            if matches!(c, '"' | '`' | '$' | '\\') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
        out
    }

    fn sh_quote(s: &str) -> String {
        format!("'{}'", s.replace('\'', r"'\''"))
    }

    struct Entry {
        path: PathBuf,
        content: String,
        executable: bool,
    }

    fn entries(exe: &str) -> Vec<Entry> {
        let data = data_home();
        let exts = VIDEO_EXTS.join(";");
        let exec = format!("{} %F", desktop_quote(exe));
        let kde = |service_types: bool| {
            format!(
                "[Desktop Entry]\nType=Service\n{}MimeType=video/*;application/vnd.rn-realmedia;application/vnd.rn-realmedia-vbr;\nActions=tomp3\nX-KDE-Priority=TopLevel\n\n[Desktop Action tomp3]\nName={LABEL}\nIcon=audio-x-generic\nExec={exec}\n",
                if service_types {
                    "ServiceTypes=KonqPopupMenu/Plugin\nX-KDE-ServiceTypes=KonqPopupMenu/Plugin\n"
                } else {
                    ""
                }
            )
        };
        vec![
            Entry {
                path: data.join("nautilus/scripts").join(LABEL),
                content: format!("#!/bin/sh\nexec {} \"$@\"\n", sh_quote(exe)),
                executable: true,
            },
            Entry {
                path: data.join("nemo/actions/tomp3.nemo_action"),
                content: format!(
                    "[Nemo Action]\nName={LABEL}\nComment=把选中的视频转换为 MP3\nExec={exec}\nIcon-Name=audio-x-generic\nSelection=notnone\nExtensions={exts};\n"
                ),
                executable: false,
            },
            Entry {
                path: data.join("kio/servicemenus/tomp3.desktop"),
                content: kde(false),
                executable: true,
            },
            Entry {
                path: data.join("kservices5/ServiceMenus/tomp3.desktop"),
                content: kde(true),
                executable: true,
            },
        ]
    }

    pub fn install(exe: &Path) -> Result<(), String> {
        for e in entries(&exe.to_string_lossy()) {
            let fail = |err: std::io::Error| format!("写入 {} 失败：{err}", e.path.display());
            if let Some(dir) = e.path.parent() {
                std::fs::create_dir_all(dir).map_err(fail)?;
            }
            std::fs::write(&e.path, &e.content).map_err(fail)?;
            let mode = if e.executable { 0o755 } else { 0o644 };
            std::fs::set_permissions(&e.path, std::fs::Permissions::from_mode(mode))
                .map_err(fail)?;
        }
        Ok(())
    }

    pub fn uninstall() -> Result<(), String> {
        for e in entries("") {
            match std::fs::remove_file(&e.path) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(format!("删除 {} 失败：{err}", e.path.display())),
            }
        }
        Ok(())
    }

    pub fn is_installed() -> bool {
        entries("").iter().any(|e| e.path.exists())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn quotes_exec_paths() {
            assert_eq!(
                desktop_quote("/opt/my app/to$mp3"),
                "\"/opt/my app/to\\$mp3\""
            );
            assert_eq!(sh_quote("/a/it's"), "'/a/it'\\''s'");
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::*;

    pub fn install(_exe: &Path) -> Result<(), String> {
        Err("当前系统不支持右键菜单".into())
    }
    pub fn uninstall() -> Result<(), String> {
        Ok(())
    }
    pub fn is_installed() -> bool {
        false
    }
}
