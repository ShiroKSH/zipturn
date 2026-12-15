use anyhow::{Context, Result, ensure};
use std::{io::ErrorKind, path::Path};
use winreg::{
    RegKey, RegValue,
    enums::{HKEY_CURRENT_USER, KEY_WRITE, REG_NONE},
};

const PROGID: &str = "Zipturn.Archive";
const HANDLER: &str = r"Software\Classes\Zipturn.Archive";
const CAP: &str = r"Software\Zipturn\Capabilities";
const REGISTERED: &str = r"Software\RegisteredApplications";

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHChangeNotify(
        event: i32,
        flags: u32,
        a: *const std::ffi::c_void,
        b: *const std::ffi::c_void,
    );
}

fn command(path: &Path) -> Result<String> {
    ensure!(path.is_absolute(), "Expected an absolute path");
    let file = path.to_str().context("Unsupported application path")?;
    ensure!(
        !file.contains(['"', '%']),
        "Move Zipturn to a folder without percent signs"
    );
    Ok(format!("\"{file}\" \"%1\""))
}

pub fn installed() -> bool {
    let Ok(path) = std::env::current_exe() else {
        return false;
    };
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let value: std::io::Result<String> = root
        .open_subkey(format!(r"{HANDLER}\shell\open\command"))
        .and_then(|k| k.get_value(""));
    matches!((value,command(&path)),(Ok(v),Ok(c)) if v==c)
}

fn absent(result: std::io::Result<()>) -> std::io::Result<()> {
    result.or_else(|e| {
        if e.kind() == ErrorKind::NotFound {
            Ok(())
        } else {
            Err(e)
        }
    })
}

// Register an optional handler. Only Windows chooses the user's default application.
pub fn configure(enable: bool, extensions: &[&str]) -> Result<()> {
    let path = std::env::current_exe()?;
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let cmd = command(&path)?;
    let icon = format!("\"{}\",0", path.display());
    if enable {
        let key = root.create_subkey(HANDLER)?.0;
        key.set_value("", &"Zipturn")?;
        key.set_value("FriendlyTypeName", &"Zipturn")?;
        key.create_subkey("DefaultIcon")?.0.set_value("", &icon)?;
        key.create_subkey(r"shell\open\command")?
            .0
            .set_value("", &cmd)?;
        let cap = root.create_subkey(CAP)?.0;
        cap.set_value("ApplicationName", &"Zipturn")?;
        cap.set_value("ApplicationDescription", &"Zipturn archive manager")?;
        cap.set_value("ApplicationIcon", &icon)?;
        let types = cap.create_subkey("FileAssociations")?.0;
        for ext in extensions {
            types.set_value(format!(".{ext}"), &PROGID)?;
            root.create_subkey(format!(r"Software\Classes\.{ext}\OpenWithProgids"))?
                .0
                .set_raw_value(
                    PROGID,
                    &RegValue {
                        vtype: REG_NONE,
                        bytes: Vec::new().into(),
                    },
                )?;
        }
        root.create_subkey(REGISTERED)?
            .0
            .set_value("Zipturn", &CAP)?;
    } else {
        ensure!(installed(), "Zipturn is registered elsewhere");
        for ext in extensions {
            let key = format!(r"Software\Classes\.{ext}\OpenWithProgids");
            absent(
                root.open_subkey_with_flags(key, KEY_WRITE)
                    .and_then(|k| k.delete_value(PROGID)),
            )?;
        }
        absent(
            root.open_subkey_with_flags(REGISTERED, KEY_WRITE)
                .and_then(|k| k.delete_value("Zipturn")),
        )?;
        absent(root.delete_subkey_all(CAP))?;
        absent(root.delete_subkey_all(HANDLER))?;
    }
    unsafe {
        SHChangeNotify(0x08000000, 0, std::ptr::null(), std::ptr::null());
    }
    Ok(())
}

#[test]
fn command_quotes_both_paths() {
    assert_eq!(
        command(Path::new(r"C:\My Tools\Zipturn.exe")).unwrap(),
        r#""C:\My Tools\Zipturn.exe" "%1""#
    );
    assert!(command(Path::new("relative.exe")).is_err());
}
