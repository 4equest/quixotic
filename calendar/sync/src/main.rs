#![windows_subsystem = "windows"]
mod events;
mod lang;
mod oauth;
mod storage;
mod zone;

use oauth2::{TokenResponse, basic::BasicTokenResponse};
use reqwest::blocking::Client;
use std::{
    path::Path,
    process::ExitCode,
    ptr::null,
    time::{Duration, Instant, SystemTime},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{
            Console::{ATTACH_PARENT_PROCESS, AttachConsole},
            Threading::*,
        },
    },
    core::w,
};
type Result<T> = std::result::Result<T, &'static str>;
const STOP: *const u16 = w!(r"Local\QuixoticCalendarSyncExit");
const LOCK: *const u16 = w!(r"Local\QuixoticCalendarWriteLock");
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
struct Lock(Handle);
impl Lock {
    fn acquire() -> Result<Self> {
        unsafe {
            let mutex = CreateMutexW(null(), 0, LOCK);
            if mutex.is_null() {
                return Err("sync lock failed");
            }
            let h = Handle(mutex);
            match WaitForSingleObject(mutex, 25000) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self(h)),
                _ => Err("another calendar operation is still in progress"),
            }
        }
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0.0);
        }
    }
}

fn stop() -> Result<()> {
    unsafe {
        let event = OpenEventW(EVENT_MODIFY_STATE, 0, STOP);
        if event.is_null() {
            return if GetLastError() == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err("could not open exit event")
            };
        }
        let _guard = Handle(event);
        if SetEvent(event) == 0 {
            return Err("could not signal daemon");
        }
    }
    Ok(())
}

fn sync(
    http: &Client,
    root: &Path,
    t: &BasicTokenResponse,
    stopped: impl Fn() -> bool,
) -> Result<()> {
    events::sync(http, t.access_token().secret(), root, stopped, None)
}

fn wait_for_stop(event: &Handle, delay: Duration) -> bool {
    unsafe { WaitForSingleObject(event.0, delay.as_millis() as u32) != WAIT_TIMEOUT }
}

fn daemon(http: &Client, root: &Path) -> Result<()> {
    let stop = unsafe {
        let raw = CreateEventW(null(), 1, 0, STOP);
        if raw.is_null() {
            return Err("could not create exit event");
        }
        let guard = Handle(raw);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        guard
    };
    let stopped = || wait_for_stop(&stop, Duration::ZERO);
    let mut token: Option<(Instant, BasicTokenResponse)> = None;
    let mut startup = true;
    while !stopped() {
        let mut wait = events::SYNC_PERIOD;
        let outcome = (|| {
            let _guard = Lock::acquire()?;
            if stopped() {
                return Ok(());
            }
            storage::clean(root, false)?;
            if !root.join(storage::AUTH).is_file() {
                return Err("login required");
            }
            if startup && let Some(delay) = events::startup_delay(root, SystemTime::now()) {
                wait = delay;
                return Ok(());
            }
            if token
                .as_ref()
                .is_none_or(|(expires, _)| Instant::now() >= *expires)
            {
                let fresh = oauth::refresh(http, root)?;
                let seconds = fresh
                    .expires_in()
                    .unwrap_or(Duration::from_secs(3600))
                    .as_secs()
                    .clamp(60, 86400)
                    - 60;
                token = Some((Instant::now() + Duration::from_secs(seconds), fresh));
            }
            let (_, current) = token.as_ref().ok_or("missing calendar authorization")?;
            sync(http, root, current, stopped)
        })();
        startup = false;
        if let Err(reason) = outcome {
            if reason == "login required" {
                return Err(reason);
            }
            // A failed cycle never replaces the previous cache with an empty one.
            if reason == "calendar authorization expired" {
                token = None
            }
            if !stopped() {
                eprintln!("{reason}")
            }
        }
        // Sleep outside the lock. --exit and --logout wake this wait immediately.
        if wait_for_stop(&stop, wait) {
            break;
        }
    }
    Ok(())
}

fn run() -> Result<()> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let folder = storage::folder()?;
    let root = folder.as_path();
    match args.as_slice() {
        [flag] if flag == "--exit" => return stop(),
        [flag] if flag == "--logout" => {
            stop()?;
            let _guard = Lock::acquire()?;
            return storage::clean(root, true);
        }
        _ => {}
    }
    let http = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(18))
        .build()
        .map_err(|_| "failed to create HTTPS client")?;
    match args.as_slice() {
        [] => daemon(&http, root),
        [flag] if flag == "--sync-once" => {
            let _guard = Lock::acquire()?;
            storage::clean(root, false)?;
            let token = oauth::refresh(&http, root)?;
            sync(&http, root, &token, || false)
        }
        [flag, file] if flag == "--login" => {
            stop()?;
            let _guard = Lock::acquire()?;
            storage::clean(root, false)?;
            let (token, protected) = oauth::login(&http, Path::new(file))?;
            events::sync(
                &http,
                token.access_token().secret(),
                root,
                || false,
                Some(&protected),
            )
        }
        _ => Err("usage: calendar-sync [--login desktop.json | --sync-once | --logout | --exit]"),
    }
}
fn main() -> ExitCode {
    let result = run();
    // Attached only now, because closing the console would end the daemon.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    let lang = lang::Lang::system();
    match result {
        Ok(()) => {
            if std::env::args_os()
                .nth(1)
                .is_some_and(|flag| flag == "--login" || flag == "--sync-once")
            {
                println!("{}", lang.pick("予定を同期しました。", "Calendar synced."));
            }
            ExitCode::SUCCESS
        }
        Err(reason) => {
            eprintln!("{}: {reason}", lang.pick("エラー", "Error"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_startup_wait_honors_exit_signal() {
        // Private, unnamed event. No running daemon is contacted.
        let event = Handle(unsafe { CreateEventW(null(), 1, 0, null()) });
        assert!(!event.0.is_null());
        assert!(!wait_for_stop(&event, Duration::ZERO));
        assert_ne!(unsafe { SetEvent(event.0) }, 0);
        assert!(wait_for_stop(&event, events::SYNC_PERIOD));
    }
}
