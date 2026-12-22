use crate::Result;
use std::{
    ffi::OsString,
    fs,
    io::{ErrorKind, Write},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::*,
    Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW},
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath},
};
use zeroize::{Zeroize, Zeroizing};

pub const AUTH: &str = "account.dpapi";
const FILES: [&str; 3] = [AUTH, "events.json", "days.txt"];
const STAGE: &str = ".quixotic-stage";
const PENDING: &str = ".quixotic-pending";

/// The per-user data folder, which quixotic-agenda reads as well.
pub fn folder() -> Result<PathBuf> {
    let mut raw = null_mut();
    let base = unsafe {
        let status = SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, null_mut(), &mut raw);
        let text = (status >= 0 && !raw.is_null()).then(|| {
            let length = (0..).take_while(|&i| *raw.add(i) != 0).count();
            OsString::from_wide(std::slice::from_raw_parts(raw, length))
        });
        CoTaskMemFree(raw.cast());
        PathBuf::from(text.ok_or("local application data folder unavailable")?)
    };
    prepare_folder(&base)
}

// Refuse links, so that account data cannot be redirected elsewhere.
fn prepare_folder(base: &Path) -> Result<PathBuf> {
    let mut path = base.to_owned();
    for name in ["Quixotic", "Calendar"] {
        path.push(name);
        match fs::create_dir(&path) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => {
                return Err("could not create the data folder");
            }
            _ => {}
        }
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && !m.is_symlink())
        {
            return Err("unexpected data folder");
        }
    }
    Ok(path)
}

fn move_into_place(tmp: &Path, dest: &Path) -> Result<()> {
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let ok = unsafe {
        MoveFileExW(
            wide(tmp).as_ptr(),
            wide(dest).as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        return Err("could not replace data file");
    }
    Ok(())
}
pub fn replace(root: &Path, file: &str, bytes: &[u8]) -> Result<()> {
    let dest = root.join(file);
    let tmp = root.join(format!("{file}.tmp"));
    let result = (|| {
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp)
            .map_err(|_| "could not create staging file")?;
        f.write_all(bytes)
            .and_then(|_| f.sync_all())
            .map_err(|_| "could not save data")?;
        drop(f);
        move_into_place(&tmp, &dest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        _ => Err("could not remove staged file"),
    }
}

// No recursive deletion. Only the names prepared by this writer are eligible.
fn discard(dir: &Path) -> Result<()> {
    if !dir
        .try_exists()
        .map_err(|_| "could not check staging directory")?
    {
        return Ok(());
    }
    if !dir
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() && !m.is_symlink())
    {
        return Err("unexpected staging directory");
    }
    for file in FILES {
        for suffix in ["", ".tmp", ".prior", ".absent"] {
            remove_file(&dir.join(format!("{file}{suffix}")))?;
        }
    }
    fs::remove_dir(dir).map_err(|_| "could not remove staging directory")
}

// The caller holds the calendar write lock. A pending directory means that
// staging finished but the whole batch did not commit. Each prior file is
// consumed by rename, so an interrupted rollback can be repeated safely.
fn rollback(root: &Path) -> Result<()> {
    let pending = root.join(PENDING);
    if !pending
        .try_exists()
        .map_err(|_| "could not check pending update")?
    {
        return Ok(());
    }
    if !pending
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() && !m.is_symlink())
    {
        return Err("unexpected pending directory");
    }
    for file in FILES {
        if pending
            .join(file)
            .try_exists()
            .map_err(|_| "could not inspect pending update")?
        {
            continue; // Not replaced. The original may still be locked.
        }
        let prior = pending.join(format!("{file}.prior"));
        let absent = pending.join(format!("{file}.absent"));
        if prior
            .try_exists()
            .map_err(|_| "could not inspect prior file")?
        {
            move_into_place(&prior, &root.join(file))?;
        } else if absent
            .try_exists()
            .map_err(|_| "could not inspect prior file")?
        {
            remove_file(&root.join(file))?;
        }
    }
    // Move out of the pending state before discarding the remaining markers.
    fs::rename(&pending, root.join(STAGE)).map_err(|_| "could not complete rollback")?;
    discard(&root.join(STAGE))
}

pub fn publish(root: &Path, account: Option<&[u8]>, events: &[u8], days: &[u8]) -> Result<()> {
    let staged = root.join(STAGE);
    let pending = root.join(PENDING);
    fs::create_dir(&staged).map_err(|_| "could not prepare calendar update")?;
    let files = [
        (AUTH, account),
        ("events.json", Some(events)),
        ("days.txt", Some(days)),
    ];
    let prepare = (|| {
        for (name, data) in files {
            let Some(bytes) = data else { continue };
            replace(&staged, name, bytes)?;
            let old = root.join(name);
            if old
                .try_exists()
                .map_err(|_| "could not inspect previous data")?
            {
                // Copy bytes only. CopyFileW would also copy a read-only
                // attribute, which can prevent cleanup after a failed commit.
                let mut source = fs::File::open(old).map_err(|_| "could not read previous data")?;
                let mut previous = fs::File::create_new(staged.join(format!("{name}.prior")))
                    .map_err(|_| "could not retain previous data")?;
                std::io::copy(&mut source, &mut previous)
                    .and_then(|_| previous.sync_all())
                    .map_err(|_| "could not retain previous data")?;
            } else {
                fs::write(staged.join(format!("{name}.absent")), [])
                    .map_err(|_| "could not mark new data")?;
            }
        }
        fs::rename(&staged, &pending).map_err(|_| "could not start calendar update")
    })();
    if let Err(error) = prepare {
        discard(&staged)?;
        return Err(error);
    }
    let commit = (|| {
        for (name, data) in files {
            if data.is_some() {
                move_into_place(&pending.join(name), &root.join(name))?;
            }
        }
        fs::rename(&pending, &staged).map_err(|_| "could not finish calendar update")
    })();
    if let Err(error) = commit {
        rollback(root)?;
        return Err(error);
    }
    // Published data is already consistent. Any interrupted cleanup is retried
    // before the next update or logout.
    if let Err(error) = discard(&staged) {
        eprintln!("{error}");
    }
    Ok(())
}

pub fn clean(root: &Path, logout: bool) -> Result<()> {
    if !logout {
        rollback(root)?;
    }
    let mut failed = false;
    for dir in [STAGE, PENDING] {
        if discard(&root.join(dir)).is_err() {
            failed = true;
        }
    }
    for name in FILES {
        for file in [
            Some(format!("{name}.tmp")),
            logout.then(|| name.to_string()),
        ]
        .into_iter()
        .flatten()
        {
            match fs::remove_file(root.join(file)) {
                Err(e) if e.kind() != ErrorKind::NotFound => failed = true,
                _ => {}
            }
        }
    }
    if failed {
        Err("could not clean local account or cache files")
    } else {
        Ok(())
    }
}

fn dpapi(input: &[u8], protect: bool) -> Result<Zeroizing<Vec<u8>>> {
    let data = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into().map_err(|_| "invalid account data")?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &data,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &data,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return Err("Windows DPAPI failed");
        }
        let bytes = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let copied = Zeroizing::new(bytes.to_vec());
        bytes.zeroize();
        LocalFree(output.pbData.cast());
        Ok(copied)
    }
}
pub fn protect<T: serde::Serialize>(account: &T) -> Result<Zeroizing<Vec<u8>>> {
    let bytes =
        Zeroizing::new(serde_json::to_vec(account).map_err(|_| "could not encode account")?);
    dpapi(&bytes, true)
}
pub fn save<T: serde::Serialize>(root: &Path, account: &T) -> Result<()> {
    replace(root, AUTH, &protect(account)?)
}
pub fn load<T: serde::de::DeserializeOwned>(root: &Path) -> Result<T> {
    let protected = fs::read(root.join(AUTH)).map_err(|_| "login required")?;
    let bytes = dpapi(&protected, false)?;
    serde_json::from_slice(&bytes).map_err(|_| "account cannot be loaded")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synthetic_current_user_dpapi() {
        let data = b"calendar test, no account";
        let cipher = dpapi(data, true).unwrap();
        assert_ne!(&cipher[..], data);
        assert_eq!(&dpapi(&cipher, false).unwrap()[..], data);
    }
    #[test]
    fn publication_lock_failure_and_interrupted_recovery() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!("sync-publish-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        publish(&root, Some(b"old-auth"), b"old-events", b"old-index").unwrap();
        // Allow a backup read but deny replacement of the final file.
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(root.join("days.txt"))
            .unwrap();
        assert_eq!(
            publish(&root, Some(b"new-auth"), b"new-events", b"new-index"),
            Err("could not replace data file")
        );
        drop(lock);
        for (key, value) in FILES
            .into_iter()
            .zip(["old-auth", "old-events", "old-index"])
        {
            assert_eq!(fs::read(root.join(key)).unwrap(), value.as_bytes());
        }
        assert!(!root.join(PENDING).exists());
        let index = root.join("days.txt");
        let original = index.metadata().unwrap().permissions();
        let mut readonly = original.clone();
        readonly.set_readonly(true);
        fs::set_permissions(&index, readonly).unwrap();
        assert!(publish(&root, None, b"not-published", b"not-published").is_err());
        assert!(!root.join(STAGE).exists());
        assert_eq!(fs::read(root.join("events.json")).unwrap(), b"old-events");
        fs::set_permissions(&index, original).unwrap();
        // Simulate a previous termination after writing two of three files.
        let pending = root.join(PENDING);
        fs::create_dir(&pending).unwrap();
        fs::write(pending.join("account.dpapi.prior"), b"old-auth").unwrap();
        fs::write(root.join(AUTH), b"new-auth").unwrap();
        fs::write(pending.join("events.json.absent"), []).unwrap();
        fs::write(pending.join("days.txt"), b"new-index").unwrap();
        fs::write(pending.join("days.txt.prior"), b"old-index").unwrap();
        clean(&root, false).unwrap();
        assert_eq!(fs::read(root.join(AUTH)).unwrap(), b"old-auth");
        assert!(!root.join("events.json").exists());
        assert_eq!(fs::read(root.join("days.txt")).unwrap(), b"old-index");
        publish(&root, None, b"updated", b"new-index").unwrap();
        assert_eq!(fs::read(root.join(AUTH)).unwrap(), b"old-auth");
        assert_eq!(fs::read(root.join("events.json")).unwrap(), b"updated");
        assert_eq!(fs::read(root.join("days.txt")).unwrap(), b"new-index");
        clean(&root, true).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn data_folder_is_created_once_and_must_be_a_directory() {
        let base = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!("sync-folder-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        let path = prepare_folder(&base).unwrap();
        assert_eq!(path, base.join(r"Quixotic\Calendar"));
        assert_eq!(prepare_folder(&base).unwrap(), path);
        fs::remove_dir(&path).unwrap();
        fs::write(&path, []).unwrap();
        assert!(prepare_folder(&base).is_err());
        fs::remove_file(&path).unwrap();
        fs::remove_dir(base.join("Quixotic")).unwrap();
        fs::remove_dir(base).unwrap();
    }
    #[test]
    fn replace_and_clean_only_in_fixture_directory() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!("sync-fixture-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        replace(&dir, "events.json", b"v1").unwrap();
        replace(&dir, "events.json", b"v2").unwrap();
        assert_eq!(fs::read(dir.join("events.json")).unwrap(), b"v2");
        clean(&dir, true).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
