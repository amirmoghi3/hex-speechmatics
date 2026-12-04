//! Windows dictation through Speechmatics: its settings, a per-user credential
//! outside settings.json, and one live session per dictation ([`realtime`]).

use std::ptr::null_mut;
use std::sync::RwLock;
use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
use windows_sys::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use zeroize::{Zeroize, Zeroizing};

pub(crate) mod realtime;

use realtime::Recognition;

const TARGET: windows_sys::core::PCWSTR = windows_sys::w!("sphex/Speechmatics");
const KEY_ERROR: &str = "Could not access the Speechmatics key in Windows Credential Manager.";

/// The model and languages a dictation asks Speechmatics for, read when the
/// capture starts so a settings change mid-capture cannot split one.
#[derive(Clone)]
pub(crate) struct Config {
    pub(crate) model: String,
    pub(crate) source: String,
    pub(crate) target: String,
}

static CONFIG: RwLock<Option<Config>> = RwLock::new(None);

pub(crate) fn apply(settings: &crate::app_settings::LabsSettings) {
    *CONFIG.write().unwrap_or_else(|error| error.into_inner()) =
        settings.speechmatics.then(|| Config {
            model: settings.speechmatics_model.clone(),
            source: settings.speechmatics_source.clone(),
            target: settings.speechmatics_target.clone(),
        });
}

pub(crate) fn config() -> Option<Config> {
    CONFIG
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

pub(crate) fn enabled() -> bool {
    CONFIG
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .is_some()
}

impl Config {
    /// Starts the live session a dictation streams its audio to, or says why it
    /// could not: no key, or settings the API refuses. A capture that gets an
    /// error keeps the Batch path.
    pub(crate) fn start_session(&self) -> Result<realtime::Session, String> {
        if !enabled() {
            return Err("Speechmatics is turned off.".into());
        }
        crate::net::speechmatics::validated(&self.model, &self.source, &self.target)?;
        realtime::Session::start(Recognition {
            model: self.model.clone(),
            source: self.source.clone(),
            target: self.target.clone(),
        })
    }

    /// Sends a finished clip to the Batch API: what a dictation falls back to
    /// when its live session committed nothing.
    pub(crate) fn recognize(&self, samples: &[f32]) -> Result<String, String> {
        if !enabled() {
            return Err("Speechmatics was turned off before this dictation was sent.".into());
        }
        let key = read_key()?.ok_or("Add your Speechmatics API key in Settings › Labs.")?;
        crate::net::speechmatics::recognize(&key, &self.model, &self.source, &self.target, samples)
    }
}

pub(crate) fn read_key() -> Result<Option<Zeroizing<String>>, &'static str> {
    let mut credential = null_mut();
    // SAFETY: TARGET is NUL-terminated and Windows initializes the out pointer on success.
    if unsafe { CredReadW(TARGET, CRED_TYPE_GENERIC, 0, &mut credential) } == 0 {
        // SAFETY: called immediately after the failed Win32 API call.
        return if unsafe { GetLastError() } == ERROR_NOT_FOUND {
            Ok(None)
        } else {
            Err(KEY_ERROR)
        };
    }
    // SAFETY: successful CredReadW returns an allocation valid through CredFree.
    unsafe {
        let entry = &*credential;
        let key = if entry.CredentialBlobSize == 0 {
            Ok(None)
        } else {
            let bytes = std::slice::from_raw_parts_mut(
                entry.CredentialBlob,
                entry.CredentialBlobSize as usize,
            );
            let key = std::str::from_utf8(bytes)
                .map(|key| Some(Zeroizing::new(key.to_owned())))
                .map_err(|_| KEY_ERROR);
            bytes.zeroize();
            key
        };
        CredFree(credential.cast());
        key
    }
}

pub(crate) fn save_key(key: &str) -> Result<(), &'static str> {
    let key = key.trim();
    if key.is_empty() || key.len() > 1024 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Enter a valid Speechmatics API key.");
    }
    let mut bytes = Zeroizing::new(key.as_bytes().to_vec());
    let entry = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: TARGET.cast_mut(),
        CredentialBlobSize: bytes.len() as u32,
        CredentialBlob: bytes.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: every non-null field points to a live buffer during the call.
    if unsafe { CredWriteW(&entry, 0) } == 0 {
        return Err(KEY_ERROR);
    }
    Ok(())
}

pub(crate) fn remove_key() -> Result<(), &'static str> {
    // SAFETY: TARGET is NUL-terminated.
    if unsafe { CredDeleteW(TARGET, CRED_TYPE_GENERIC, 0) } != 0
        || unsafe { GetLastError() } == ERROR_NOT_FOUND
    {
        return Ok(());
    }
    Err(KEY_ERROR)
}
