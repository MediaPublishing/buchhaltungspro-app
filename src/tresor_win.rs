//! Anmeldeinformationsverwaltung von Windows. Der Eintrag gehört dem angemeldeten Benutzer und bleibt auf diesem Rechner.
use super::DIENST;
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC},
};

/// So meldet Windows einen Eintrag, den es nicht gibt (ERROR_NOT_FOUND als HRESULT)
const FEHLT: i32 = 0x8007_0490_u32 as i32;
const NEIN: &str = "Die Anmeldeinformationsverwaltung von Windows hat den Zugriff nicht erlaubt.";

fn ziel(name: &str) -> HSTRING {
    HSTRING::from(format!("{DIENST}/{name}"))
}

pub fn schreiben(name: &str, s: &str) -> Result<(), String> {
    let (z, wer) = (ziel(name), HSTRING::from(name));
    let mut b = s.as_bytes().to_vec();
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(z.as_ptr().cast_mut()),
        UserName: PWSTR(wer.as_ptr().cast_mut()),
        CredentialBlobSize: b.len() as u32,
        CredentialBlob: b.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // Windows liest die Felder nur. `z`, `wer` und `b` leben bis nach dem Aufruf.
    unsafe { CredWriteW(&c, 0) }.map_err(|_| NEIN.into())
}

pub fn lesen(name: &str) -> Result<Option<String>, String> {
    let z = ziel(name);
    let mut p: *mut CREDENTIALW = std::ptr::null_mut();
    match unsafe { CredReadW(PCWSTR(z.as_ptr()), CRED_TYPE_GENERIC, None, &mut p) } {
        Err(e) if e.code().0 == FEHLT => Ok(None),
        Err(_) => Err(NEIN.into()),
        Ok(()) => {
            // Nach Erfolg zeigt `p` auf einen Eintrag, den `CredFree` wieder freigibt
            let s = unsafe {
                let c = &*p;
                let b = if c.CredentialBlob.is_null() { vec![] } else { std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec() };
                CredFree(p.cast());
                b
            };
            Ok(String::from_utf8(s).ok())
        }
    }
}

pub fn loeschen(name: &str) -> Result<(), String> {
    let z = ziel(name);
    match unsafe { CredDeleteW(PCWSTR(z.as_ptr()), CRED_TYPE_GENERIC, None) } {
        Err(e) if e.code().0 != FEHLT => Err(NEIN.into()),
        _ => Ok(()),
    }
}
