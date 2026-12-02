//! Windows administration for `news service install` and Board (ADR 0007 decisions 11 and 12): the
//! Credential Manager, the no-echo password prompt, elevation, the "Log on as a service" right and
//! the per-user log-on entry for Board, the admin-only install folder, and the service's access list.
//! Behind safe functions, like the rest of this crate.

use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authentication::Identity::{
    LSA_OBJECT_ATTRIBUTES, LSA_UNICODE_STRING, LsaAddAccountRights, LsaClose,
    LsaNtStatusToWinError, LsaOpenPolicy, POLICY_CREATE_ACCOUNT, POLICY_LOOKUP_NAMES,
};
use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;
use windows_sys::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows_sys::Win32::System::Console::{
    ENABLE_ECHO_INPUT, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE, SetConsoleMode,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use zeroize::Zeroizing;

fn last() -> io::Error {
    io::Error::last_os_error()
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

// ---- Credential Manager --------------------------------------------------------------------------

/// Write a generic credential under `target` for the current user. The secret is stored as UTF-8 and
/// is never logged or returned.
#[allow(unsafe_code)]
pub fn cred_write(target: &str, secret: &str) -> io::Result<()> {
    let t = wide(target);
    // Zeroed when dropped, on every path out of this function.
    let mut blob = Zeroizing::new(secret.as_bytes().to_vec());
    let user = wide("news");
    // SAFETY: a zeroed CREDENTIALW is valid; the fields set below are the ones CredWriteW reads.
    let mut c: CREDENTIALW = unsafe { std::mem::zeroed() };
    c.Type = CRED_TYPE_GENERIC;
    c.TargetName = t.as_ptr().cast_mut();
    c.CredentialBlobSize = u32::try_from(blob.len()).map_err(io::Error::other)?;
    c.CredentialBlob = blob.as_mut_ptr();
    c.Persist = CRED_PERSIST_LOCAL_MACHINE;
    c.UserName = user.as_ptr().cast_mut();
    // SAFETY: `c` points at buffers that outlive the call; CredWriteW copies them.
    let ok = unsafe { CredWriteW(&c, 0) };
    if ok == 0 { Err(last()) } else { Ok(()) }
}

/// Read a credential's secret, or `None` when there is none (or it is not UTF-8).
#[allow(unsafe_code)]
pub fn cred_read(target: &str) -> Option<String> {
    let t = wide(target);
    let mut out: *mut CREDENTIALW = null_mut();
    // SAFETY: `t` is NUL-terminated; `out` receives a credential we free with CredFree.
    if unsafe { CredReadW(t.as_ptr(), CRED_TYPE_GENERIC, 0, &mut out) } == 0 {
        return None;
    }
    // SAFETY: `out` is valid until CredFree; the blob pointer and size describe its bytes.
    let secret = unsafe {
        let c = &*out;
        let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
        String::from_utf8(bytes.to_vec()).ok()
    };
    // SAFETY: frees the buffer CredReadW allocated, once.
    unsafe { CredFree(out.cast()) };
    secret
}

/// Whether a credential exists (without reading its secret into a `String`).
pub fn cred_exists(target: &str) -> bool {
    cred_read(target).is_some()
}

/// Delete a credential; a missing one is not an error.
#[allow(unsafe_code)]
pub fn cred_delete(target: &str) -> io::Result<()> {
    let t = wide(target);
    // SAFETY: `t` is NUL-terminated.
    if unsafe { CredDeleteW(t.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
        let e = last();
        // ERROR_NOT_FOUND
        return if e.raw_os_error() == Some(1168) {
            Ok(())
        } else {
            Err(e)
        };
    }
    Ok(())
}

/// The secrets of this user's credentials whose target name `want` accepts (`trust-board`'s K5
/// check). Only matching blobs are copied, into zeroed-on-drop buffers.
#[allow(unsafe_code)]
pub fn cred_secrets(want: impl Fn(&str) -> bool) -> io::Result<Vec<Zeroizing<Vec<u8>>>> {
    use windows_sys::Win32::Security::Credentials::CredEnumerateW;
    let mut count = 0u32;
    let mut list: *mut *mut CREDENTIALW = null_mut();
    // SAFETY: no filter (every credential of this user); `list` receives an array freed with CredFree.
    if unsafe { CredEnumerateW(null(), 0, &mut count, &mut list) } == 0 {
        let e = last();
        // ERROR_NOT_FOUND: this user has no credentials at all.
        return if e.raw_os_error() == Some(1168) {
            Ok(Vec::new())
        } else {
            Err(e)
        };
    }
    let mut out = Vec::new();
    for i in 0..count as usize {
        // SAFETY: `list` holds `count` valid credential pointers until CredFree.
        let c = unsafe { &**list.add(i) };
        if c.TargetName.is_null() {
            continue;
        }
        // SAFETY: TargetName is a NUL-terminated UTF-16 string inside the CredEnumerateW buffer.
        let target = unsafe {
            let len = (0..).take_while(|&k| *c.TargetName.add(k) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(c.TargetName, len))
        };
        if !want(&target) || c.CredentialBlob.is_null() {
            continue;
        }
        // SAFETY: the blob pointer and size describe its bytes, valid until CredFree.
        let blob =
            unsafe { std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize) };
        out.push(Zeroizing::new(blob.to_vec()));
    }
    // SAFETY: frees the array CredEnumerateW allocated, once.
    unsafe { CredFree(list.cast()) };
    Ok(out)
}

/// A string value of the persistent environment, unexpanded: the user's (`HKCU\Environment`) or,
/// with `machine`, the system's (`HKLM\...\Session Manager\Environment`). `Ok(None)` when it is not
/// set; any other failure is an error, so a caller can refuse rather than pass.
#[allow(unsafe_code)]
pub fn env_var(machine: bool, name: &str) -> io::Result<Option<Zeroizing<String>>> {
    use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    use windows_sys::Win32::System::Registry::{
        RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW,
    };
    let (root, key) = if machine {
        (
            HKEY_LOCAL_MACHINE,
            wide(r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment"),
        )
    } else {
        (HKEY_CURRENT_USER, wide("Environment"))
    };
    let value = wide(name);
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let mut len = 0u32;
    // SAFETY: a size-only query; both names are NUL-terminated.
    let st = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            flags,
            null_mut(),
            null_mut(),
            &mut len,
        )
    };
    // ERROR_FILE_NOT_FOUND: the value (or, for HKCU, the key) does not exist.
    if st == 2 {
        return Ok(None);
    }
    if st != 0 {
        return Err(io::Error::from_raw_os_error(st as i32));
    }
    if len < 2 {
        return Ok(None);
    }
    let mut buf = Zeroizing::new(vec![0u16; (len as usize).div_ceil(2)]);
    // SAFETY: `buf` holds `len` bytes; RegGetValueW writes at most that and updates `len`.
    let st = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            flags,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    // Includes ERROR_MORE_DATA (the value grew between the two calls): an error, not "unset".
    if st != 0 {
        return Err(io::Error::from_raw_os_error(st as i32));
    }
    let units = &buf[..(len as usize / 2).min(buf.len())];
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    String::from_utf16(&units[..end])
        .map(|t| Some(Zeroizing::new(t)))
        .map_err(|_| io::Error::other(format!("{name} is not valid UTF-16")))
}

// ---- DPAPI ---------------------------------------------------------------------------------------

/// `CryptProtectData` in the current user's scope with `entropy`, no UI: the vault's protection at
/// rest (ADR 0019 §9.2). The access list on the file is the boundary; this only keeps a copied file
/// (a backup, a disk image) unreadable elsewhere.
#[allow(unsafe_code)]
pub fn protect(plain: &[u8], entropy: &[u8]) -> io::Result<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::CryptProtectData;
    dpapi(plain, entropy, |i, e, o| {
        // SAFETY: the blobs point at live buffers for the call; no prompt struct, no description.
        unsafe { CryptProtectData(i, null(), e, null(), null(), CRYPTPROTECT_UI_FORBIDDEN, o) }
    })
    .map(|z| z.to_vec())
}

/// The inverse of [`protect`]; the plain bytes are zeroed when dropped.
#[allow(unsafe_code)]
pub fn unprotect(blob: &[u8], entropy: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
    use windows_sys::Win32::Security::Cryptography::CryptUnprotectData;
    dpapi(blob, entropy, |i, e, o| {
        // SAFETY: as in `protect`; the description out-pointer is not asked for.
        unsafe {
            CryptUnprotectData(
                i,
                null_mut(),
                e,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                o,
            )
        }
    })
}

const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

#[allow(unsafe_code)]
fn dpapi(
    input: &[u8],
    entropy: &[u8],
    call: impl FnOnce(
        *const windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB,
        *const windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB,
        *mut windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB,
    ) -> i32,
) -> io::Result<Zeroizing<Vec<u8>>> {
    use windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB;
    let blob = |b: &[u8]| -> io::Result<CRYPT_INTEGER_BLOB> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(b.len()).map_err(io::Error::other)?,
            pbData: b.as_ptr().cast_mut(),
        })
    };
    let (i, e) = (blob(input)?, blob(entropy)?);
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    if call(&i, &e, &mut out) == 0 {
        return Err(last());
    }
    // SAFETY: on success `out` describes a LocalAlloc'd buffer of `cbData` bytes.
    let bytes = unsafe { std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize) };
    let copy = Zeroizing::new(bytes.to_vec());
    bytes.fill(0);
    // SAFETY: frees the buffer the call allocated, once.
    unsafe { LocalFree(out.pbData.cast()) };
    Ok(copy)
}

// ---- Console -------------------------------------------------------------------------------------

/// The longest password the prompt takes, in UTF-16 units (a Windows password is at most 256).
const PASSWORD_MAX: usize = 512;

/// Read one line from the console without echoing it (the service account's password), as
/// NUL-terminated UTF-16 ready for the SCM. `ReadConsoleW` reads straight into one buffer allocated at
/// full size up front, so the password is never copied, reallocated, decoded to UTF-8 or left in the
/// standard input's buffer; the buffer is zeroed when dropped. (The console host's own input buffer
/// belongs to Windows.)
#[allow(unsafe_code)]
pub fn read_password(prompt: &str) -> io::Result<Zeroizing<Vec<u16>>> {
    use std::io::Write;
    use windows_sys::Win32::System::Console::{FlushConsoleInputBuffer, ReadConsoleW};
    print!("{prompt}");
    io::stdout().flush()?;
    // SAFETY: standard handle query.
    let h = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    let mut mode = 0u32;
    // SAFETY: `h` is the console input handle; `mode` receives its mode.
    if unsafe { GetConsoleMode(h, &mut mode) } == 0 {
        return Err(io::Error::other(
            "no console: run this in a terminal window",
        ));
    }
    // Room for the longest password and its CR LF.
    let mut buf = Zeroizing::new(vec![0u16; PASSWORD_MAX + 2]);
    let mut read = 0u32;
    // SAFETY: sets the mode with echo off; restored below.
    unsafe { SetConsoleMode(h, mode & !ENABLE_ECHO_INPUT) };
    // SAFETY: `buf` holds the number of UTF-16 units passed; `read` receives how many were written.
    let ok = unsafe {
        ReadConsoleW(
            h,
            buf.as_mut_ptr().cast(),
            buf.len() as u32,
            &mut read,
            null(),
        )
    };
    let failed = (ok == 0).then(last);
    // SAFETY: restores the mode read above.
    unsafe { SetConsoleMode(h, mode) };
    println!();
    if let Some(e) = failed {
        return Err(e);
    }
    let n = (read as usize).min(buf.len());
    let end = buf[..n]
        .iter()
        .position(|&c| c == u16::from(b'\r') || c == u16::from(b'\n'));
    let Some(end) = end else {
        // SAFETY: drops the rest of an over-long line from the console's input.
        unsafe { FlushConsoleInputBuffer(h) };
        return Err(io::Error::other(if n == 0 {
            "no password was read"
        } else {
            "the password is longer than 512 characters"
        }));
    };
    // Keep the password and one NUL; the line end and the rest are zero. Truncating never reallocates.
    buf[end..].fill(0);
    buf.truncate(end + 1);
    Ok(buf)
}

// ---- Elevation -----------------------------------------------------------------------------------

/// Whether this process has an elevated (administrator) token.
#[allow(unsafe_code)]
pub fn is_elevated() -> bool {
    let mut tok: HANDLE = null_mut();
    // SAFETY: the current process pseudo-handle; `tok` receives a handle we close.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) } == 0 {
        return false;
    }
    let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut len = 0u32;
    // SAFETY: `e` is a TOKEN_ELEVATION of the size passed.
    let ok = unsafe {
        GetTokenInformation(
            tok,
            TokenElevation,
            std::ptr::from_mut(&mut e).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
    };
    // SAFETY: closes the token handle opened above.
    unsafe { CloseHandle(tok) };
    ok != 0 && e.TokenIsElevated != 0
}

/// Run `exe args` elevated (Windows shows its consent prompt) and wait for it; returns its exit code.
#[allow(unsafe_code)]
pub fn relaunch_elevated(exe: &std::path::Path, args: &str) -> io::Result<u32> {
    let verb = wide("runas");
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let params = wide(args);
    // SAFETY: a zeroed SHELLEXECUTEINFOW is valid; the fields set below are the ones read.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params.as_ptr();
    info.nShow = 1; // SW_SHOWNORMAL
    // SAFETY: all pointers outlive the call.
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(last());
    }
    let mut code = 1u32;
    // SAFETY: `hProcess` is the process handle the call returned (NOCLOSEPROCESS); closed once.
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
    }
    Ok(code)
}

// ---- "Log on as a service" -----------------------------------------------------------------------

/// Grant `SeServiceLogonRight` to the account with this SID string (`CreateServiceW` does not; without
/// it the first start fails with error 1069). Needs an elevated process.
#[allow(unsafe_code)]
pub fn grant_service_logon(sid: &str) -> io::Result<()> {
    check_user_sid(sid)?;
    let w = wide(sid);
    let mut psid = null_mut();
    // SAFETY: `w` is NUL-terminated; `psid` receives a LocalAlloc'd SID freed below.
    if unsafe { ConvertStringSidToSidW(w.as_ptr(), &mut psid) } == 0 {
        return Err(last());
    }
    // SAFETY: a zeroed attributes struct is what LsaOpenPolicy expects for defaults.
    let attrs: LSA_OBJECT_ATTRIBUTES = unsafe { std::mem::zeroed() };
    let mut policy: isize = 0;
    // SAFETY: local system (null name), valid attributes; `policy` receives a handle closed below.
    let st = unsafe {
        LsaOpenPolicy(
            null(),
            &attrs,
            (POLICY_CREATE_ACCOUNT | POLICY_LOOKUP_NAMES) as u32,
            &mut policy,
        )
    };
    if st != 0 {
        // SAFETY: frees the SID allocated above.
        unsafe { LocalFree(psid) };
        // SAFETY: plain status conversion.
        return Err(io::Error::from_raw_os_error(
            unsafe { LsaNtStatusToWinError(st) } as i32,
        ));
    }
    let right: Vec<u16> = "SeServiceLogonRight".encode_utf16().collect();
    let name = LSA_UNICODE_STRING {
        Length: (right.len() * 2) as u16,
        MaximumLength: (right.len() * 2) as u16,
        Buffer: right.as_ptr().cast_mut(),
    };
    // SAFETY: valid policy handle, SID and one right; the buffers outlive the call.
    let st = unsafe { LsaAddAccountRights(policy, psid, &name, 1) };
    // SAFETY: closes the policy and frees the SID, once each.
    unsafe {
        LsaClose(policy);
        LocalFree(psid);
    }
    if st != 0 {
        // SAFETY: plain status conversion.
        return Err(io::Error::from_raw_os_error(
            unsafe { LsaNtStatusToWinError(st) } as i32,
        ));
    }
    Ok(())
}

// ---- Board's log-on entry --------------------------------------------------------------------------

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "NewsBoard";

#[allow(unsafe_code)]
fn open_run_key(access: u32) -> io::Result<HKEY> {
    let k = wide(RUN_KEY);
    let mut h: HKEY = null_mut();
    // SAFETY: HKCU is a predefined key; `k` is NUL-terminated; `h` receives a key closed by the caller.
    let st = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            access,
            null(),
            &mut h,
            null_mut(),
        )
    };
    if st != 0 {
        return Err(io::Error::from_raw_os_error(st as i32));
    }
    Ok(h)
}

/// Set (or with `None`, remove) the current user's log-on entry; `command` is the whole command line.
#[allow(unsafe_code)]
pub fn set_logon_entry(command: Option<&str>) -> io::Result<()> {
    let h = open_run_key(KEY_SET_VALUE)?;
    let name = wide(RUN_VALUE);
    let st = match command {
        Some(c) => {
            let v = wide(c);
            // SAFETY: `h` is open; `v` is a NUL-terminated UTF-16 string of the byte length passed.
            unsafe {
                RegSetValueExW(
                    h,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    v.as_ptr().cast(),
                    (v.len() * 2) as u32,
                )
            }
        }
        // SAFETY: `h` is open; `name` is NUL-terminated.
        None => match unsafe { RegDeleteValueW(h, name.as_ptr()) } {
            2 => 0, // ERROR_FILE_NOT_FOUND: already gone
            other => other,
        },
    };
    // SAFETY: closes the key opened above.
    unsafe { RegCloseKey(h) };
    if st != 0 {
        return Err(io::Error::from_raw_os_error(st as i32));
    }
    Ok(())
}

/// Whether the log-on entry exists.
#[allow(unsafe_code)]
pub fn logon_entry_exists() -> bool {
    let Ok(h) = open_run_key(KEY_QUERY_VALUE) else {
        return false;
    };
    let name = wide(RUN_VALUE);
    let mut len = 0u32;
    // SAFETY: a size-only query on an open key.
    let st =
        unsafe { RegQueryValueExW(h, name.as_ptr(), null(), null_mut(), null_mut(), &mut len) };
    // SAFETY: closes the key opened above.
    unsafe { RegCloseKey(h) };
    st == 0
}

/// The log-on entry's command line; `None` when there is none, or when it is not a plain string
/// (`REG_SZ`), which no News code ever wrote.
#[allow(unsafe_code)]
pub fn logon_entry() -> io::Result<Option<String>> {
    let h = open_run_key(KEY_QUERY_VALUE)?;
    let name = wide(RUN_VALUE);
    let (mut ty, mut len) = (0u32, 0u32);
    // SAFETY: a size-only query on an open key.
    let mut st =
        unsafe { RegQueryValueExW(h, name.as_ptr(), null(), &mut ty, null_mut(), &mut len) };
    let mut buf = vec![0u16; (len as usize).div_ceil(2)];
    if st == 0 && ty == REG_SZ && len <= 64 * 1024 {
        // SAFETY: `buf` holds `len` bytes; the key is open.
        st = unsafe {
            RegQueryValueExW(
                h,
                name.as_ptr(),
                null(),
                &mut ty,
                buf.as_mut_ptr().cast(),
                &mut len,
            )
        };
    } else if st == 0 {
        ty = 0; // too long or not a string: not ours
    }
    // SAFETY: closes the key opened above.
    unsafe { RegCloseKey(h) };
    match st {
        2 => Ok(None), // ERROR_FILE_NOT_FOUND
        0 if ty == REG_SZ => {
            buf.truncate(len as usize / 2);
            let text = String::from_utf16_lossy(&buf);
            Ok(Some(text.trim_end_matches('\0').to_owned()))
        }
        0 => Ok(None),
        e => Err(io::Error::from_raw_os_error(e as i32)),
    }
}

/// The all-users Start menu's Programs folder and this user's (`%APPDATA%\…\Programs`), from the
/// known-folder API.
pub fn start_menu_programs() -> io::Result<[PathBuf; 2]> {
    use windows_sys::Win32::UI::Shell::{FOLDERID_CommonPrograms, FOLDERID_Programs};
    Ok([
        known_folder(&FOLDERID_CommonPrograms)?,
        known_folder(&FOLDERID_Programs)?,
    ])
}

/// Drop this process's console when it is the only process attached to it (a log-on start gets a
/// console of its own), so Board shows no console window. A terminal shared with a shell is kept.
#[allow(unsafe_code)]
pub fn detach_console_if_alone() {
    use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
    let mut pids = [0u32; 2];
    // SAFETY: `pids` holds the 2 entries passed; the call reports how many processes share the console.
    let n = unsafe { GetConsoleProcessList(pids.as_mut_ptr(), 2) };
    if n == 1 {
        // SAFETY: detaches this process from its console.
        unsafe { FreeConsole() };
    }
}

// ---- Security descriptors --------------------------------------------------------------------------

/// A security descriptor from SDDL, freed on drop. Never built from input: a SID from outside goes
/// through `ConvertStringSidToSidW` and `SetEntriesInAclW` instead, and the only SID put into a string
/// is one [`check_user_sid`] passed (only digits and dashes).
struct Descriptor(windows_sys::Win32::Security::PSECURITY_DESCRIPTOR);

impl Descriptor {
    #[allow(unsafe_code)]
    fn from_sddl(sddl: &str) -> io::Result<Self> {
        use windows_sys::Win32::Security::Authorization::{
            ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
        };
        let w = wide(sddl);
        let mut sd = null_mut();
        // SAFETY: `w` is NUL-terminated; `sd` receives a LocalAlloc'd descriptor freed on drop.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                null_mut(),
            )
        } == 0
        {
            return Err(last());
        }
        Ok(Self(sd))
    }

    /// The descriptor's DACL (null when it has none).
    #[allow(unsafe_code)]
    fn dacl(&self) -> io::Result<*mut windows_sys::Win32::Security::ACL> {
        use windows_sys::Win32::Security::GetSecurityDescriptorDacl;
        let (mut present, mut defaulted, mut acl) = (0, 0, null_mut());
        // SAFETY: a valid descriptor; the outputs are plain locals.
        if unsafe { GetSecurityDescriptorDacl(self.0, &mut present, &mut acl, &mut defaulted) } == 0
        {
            return Err(last());
        }
        Ok(acl)
    }

    /// The descriptor's SACL (null when it has none).
    #[allow(unsafe_code)]
    fn sacl(&self) -> io::Result<*mut windows_sys::Win32::Security::ACL> {
        use windows_sys::Win32::Security::GetSecurityDescriptorSacl;
        let (mut present, mut defaulted, mut acl) = (0, 0, null_mut());
        // SAFETY: a valid descriptor; the outputs are plain locals.
        if unsafe { GetSecurityDescriptorSacl(self.0, &mut present, &mut acl, &mut defaulted) } == 0
        {
            return Err(last());
        }
        Ok(acl)
    }

    /// The descriptor's owner SID.
    #[allow(unsafe_code)]
    fn owner(&self) -> io::Result<windows_sys::Win32::Security::PSID> {
        use windows_sys::Win32::Security::GetSecurityDescriptorOwner;
        let (mut owner, mut defaulted) = (null_mut(), 0);
        // SAFETY: a valid descriptor; the outputs are plain locals.
        if unsafe { GetSecurityDescriptorOwner(self.0, &mut owner, &mut defaulted) } == 0 {
            return Err(last());
        }
        Ok(owner)
    }
}

impl Drop for Descriptor {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: frees the descriptor ConvertStringSecurityDescriptorToSecurityDescriptorW allocated.
        unsafe { LocalFree(self.0) };
    }
}

fn check_user_sid(sid: &str) -> io::Result<()> {
    if crate::is_user_sid(sid) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a user account SID (S-1-5-21-...)",
        ))
    }
}

/// The SID string of an account name (`.\name`, `name` or `DOMAIN\name`), from `LookupAccountNameW`.
#[allow(unsafe_code)]
pub fn account_sid(account: &str) -> io::Result<String> {
    use windows_sys::Win32::Security::LookupAccountNameW;
    if !crate::is_clean_account(account) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the account name is empty, too long, or has a quote or a control character",
        ));
    }
    // `.\name` means this computer; the bare name is looked up on this computer first.
    let w = wide(account.strip_prefix(r".\").unwrap_or(account));
    let (mut sid_len, mut dom_len, mut kind) = (0u32, 0u32, 0);
    // SAFETY: a size query with null buffers; the lengths receive the sizes needed.
    unsafe {
        LookupAccountNameW(
            null(),
            w.as_ptr(),
            null_mut(),
            &mut sid_len,
            null_mut(),
            &mut dom_len,
            &mut kind,
        )
    };
    if sid_len == 0 {
        return Err(last());
    }
    let mut sid = vec![0u8; sid_len as usize];
    let mut dom = vec![0u16; dom_len.max(1) as usize];
    // SAFETY: the buffers have the sizes passed.
    if unsafe {
        LookupAccountNameW(
            null(),
            w.as_ptr(),
            sid.as_mut_ptr().cast(),
            &mut sid_len,
            dom.as_mut_ptr(),
            &mut dom_len,
            &mut kind,
        )
    } == 0
    {
        return Err(last());
    }
    crate::imp::sid_string(sid.as_mut_ptr().cast())
}

// ---- The install folder ----------------------------------------------------------------------------

/// `%ProgramFiles%\News` and its files, from the known-folder API (not the environment, which the
/// user controls).
pub fn install_paths() -> io::Result<crate::InstallPaths> {
    known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_ProgramFiles)
        .map(|d| crate::InstallPaths::under(&d))
}

/// A known folder's path, from the known-folder API (not the environment, which the user controls).
#[allow(unsafe_code)]
fn known_folder(id: &windows_sys::core::GUID) -> io::Result<PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    let mut p: *mut u16 = null_mut();
    // SAFETY: a known folder id; `p` receives a CoTaskMemAlloc'd string freed below.
    let hr = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT as u32, null_mut(), &mut p) };
    let dir = if hr >= 0 && !p.is_null() {
        let mut n = 0;
        // SAFETY: `p` is a NUL-terminated string from the call above; we stop at the NUL.
        while unsafe { *p.add(n) } != 0 {
            n += 1;
        }
        // SAFETY: `n` units were just read from `p`.
        let s = unsafe { std::slice::from_raw_parts(p, n) };
        Ok(PathBuf::from(std::ffi::OsString::from_wide(s)))
    } else {
        Err(io::Error::from_raw_os_error(hr))
    };
    // SAFETY: frees the string (the API asks for this even on failure; null is allowed).
    unsafe { CoTaskMemFree(p.cast()) };
    dir
}

// ---- Board's Start menu shortcut -------------------------------------------------------------------

/// The shortcut's file name in the all-users Start menu.
pub const SHORTCUT_NAME: &str = "News Board.lnk";

/// Creates (or with `None`, removes) "News Board" in the all-users Start menu
/// (`%ProgramData%\Microsoft\Windows\Start Menu\Programs`), which only administrators can write, pointing
/// at `exe board`. Needs an elevated process. Windows makes a .lnk through COM (IShellLink), which
/// windows-sys doesn't wrap, so Windows PowerShell does it, found through the known-folder API, with an
/// empty environment (no user PSModulePath or profile can load code into this elevated child) and only
/// .NET calls (no cmdlets, so no modules load). The paths reach it as variables, never inside the script.
pub fn set_start_menu_shortcut(exe: Option<&std::path::Path>) -> io::Result<()> {
    use windows_sys::Win32::UI::Shell::{FOLDERID_CommonPrograms, FOLDERID_System};
    let lnk = known_folder(&FOLDERID_CommonPrograms)?.join(SHORTCUT_NAME);
    let Some(exe) = exe else {
        return match std::fs::remove_file(&lnk) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    write_shortcut(&known_folder(&FOLDERID_System)?, &lnk, exe)
}

/// Writes `lnk` pointing at `exe board`, through Windows PowerShell under `system` (see above).
fn write_shortcut(
    system: &std::path::Path,
    lnk: &std::path::Path,
    exe: &std::path::Path,
) -> io::Result<()> {
    let powershell = system.join(r"WindowsPowerShell\v1.0\powershell.exe");
    const SCRIPT: &str = "$ErrorActionPreference = 'Stop'; \
        $w = [Activator]::CreateInstance([Type]::GetTypeFromProgID('WScript.Shell')); \
        $s = $w.CreateShortcut($env:NEWS_LNK); \
        $s.TargetPath = $env:NEWS_EXE; \
        $s.Arguments = 'board'; \
        $s.WorkingDirectory = [IO.Path]::GetDirectoryName($env:NEWS_EXE); \
        $s.IconLocation = $env:NEWS_EXE + ',0'; \
        $s.Description = 'News Board: runs, approvals and settings for the Bureau service'; \
        $s.Save()";
    let root = system
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    let out = std::process::Command::new(&powershell)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
        ])
        .args(["-Command", SCRIPT])
        .env_clear()
        .env("SystemRoot", &root)
        .env("NEWS_LNK", lnk)
        .env("NEWS_EXE", exe)
        .output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "Windows PowerShell could not write {}: {}",
            lnk.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

/// Give `path` an access list only administrators can write: owner Administrators and a protected
/// DACL (nothing inherited from above) of SYSTEM and Administrators full control, Users read and
/// execute. On the folder the entries are inherited by its files. Needs an elevated process.
#[allow(unsafe_code)]
pub fn make_admin_only(path: &Path, dir: bool) -> io::Result<()> {
    use windows_sys::Win32::Security::Authorization::{SE_FILE_OBJECT, SetNamedSecurityInfoW};
    use windows_sys::Win32::Security::{
        DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    };
    let sd = Descriptor::from_sddl(if dir {
        "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)"
    } else {
        "O:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;0x1200a9;;;BU)"
    })?;
    let (owner, dacl) = (sd.owner()?, sd.dacl()?);
    let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `name` is NUL-terminated; the owner and DACL point into `sd`, alive for the call.
    let st = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION
                | DACL_SECURITY_INFORMATION
                | PROTECTED_DACL_SECURITY_INFORMATION,
            owner,
            null_mut(),
            dacl,
            null(),
        )
    };
    if st != 0 {
        return Err(io::Error::from_raw_os_error(st as i32));
    }
    Ok(())
}

/// The SDDL of [`make_admin_only`] for a folder.
const ADMIN_ONLY_DIR: &str = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)";

/// [`make_admin_only`] for folder `path` and everything in it: `path` gets the admin-only access
/// list, and every file and folder below gets owner Administrators and only the entries it inherits
/// (explicit and protected lists are reset), so nothing the user created there before keeps the
/// owner's right to change its access list. Links below are reset themselves, never followed. The
/// service's `work/`: the user's unelevated processes (Administrators deny-only) read it but cannot
/// create, change or delete anything in it. Needs an elevated process.
#[allow(unsafe_code)]
pub fn make_tree_admin_only(path: &Path) -> io::Result<()> {
    use windows_sys::Win32::Security::Authorization::{
        ProgressInvokeNever, SE_FILE_OBJECT, TREE_SEC_INFO_RESET, TreeSetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::{
        DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    };
    let sd = Descriptor::from_sddl(ADMIN_ONLY_DIR)?;
    let (owner, dacl) = (sd.owner()?, sd.dacl()?);
    let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `name` is NUL-terminated; the owner and DACL point into `sd`, alive for the call; no
    // progress callback.
    let st = unsafe {
        TreeSetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION
                | DACL_SECURITY_INFORMATION
                | PROTECTED_DACL_SECURITY_INFORMATION,
            owner,
            null_mut(),
            dacl,
            null(),
            TREE_SEC_INFO_RESET,
            None,
            ProgressInvokeNever,
            null(),
        )
    };
    if st != 0 {
        return Err(io::Error::from_raw_os_error(st as i32));
    }
    Ok(())
}

/// Make the held `work` the elevated service's: [`make_tree_admin_only`], then every link (reparse
/// point) below it is removed, never followed (the reset changes a link's own access list but
/// leaves it in place, still pointing elsewhere), and everything left must be owned by
/// Administrators; anything else (planted while the reset ran) is an error. Needs an elevated
/// process; `work` must be held ([`crate::hold_work`]) so it cannot be swapped meanwhile.
pub fn secure_work(work: &Path) -> io::Result<()> {
    make_tree_admin_only(work)?;
    remove_links_below(work)
}

fn remove_links_below(dir: &Path) -> io::Result<()> {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let attrs = std::fs::symlink_metadata(&path)?.file_attributes();
        if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            // The link itself goes, as a folder or a file; its target is never touched.
            if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
                std::fs::remove_dir(&path)?;
            } else {
                std::fs::remove_file(&path)?;
            }
            continue;
        }
        if !owned_by_admins(&path)? {
            return Err(io::Error::other(format!(
                "{} is not owned by Administrators after the reset; delete it",
                path.display()
            )));
        }
        if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
            remove_links_below(&path)?;
        }
    }
    Ok(())
}

/// Whether `path` (not a link) is owned by BUILTIN\Administrators.
#[allow(unsafe_code)]
fn owned_by_admins(path: &Path) -> io::Result<bool> {
    use windows_sys::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
    use windows_sys::Win32::Security::{
        IsWellKnownSid, OWNER_SECURITY_INFORMATION, WinBuiltinAdministratorsSid,
    };
    let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let (mut owner, mut sd) = (null_mut(), null_mut());
    // SAFETY: `name` is NUL-terminated; `owner` points into `sd`, which is freed below.
    let st = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut sd,
        )
    };
    if st != 0 {
        return Err(io::Error::from_raw_os_error(st as i32));
    }
    // SAFETY: `owner` is a valid SID inside `sd`, still allocated.
    let admins = unsafe { IsWellKnownSid(owner, WinBuiltinAdministratorsSid) } != 0;
    // SAFETY: frees the descriptor the call allocated, once.
    unsafe { LocalFree(sd) };
    Ok(admins)
}

/// Give folder `path` a protected access list of SYSTEM and Administrators full control and the user
/// `sid` modify, inherited by what is created in it: the folder a restricted child (Administrators
/// deny-only) must write, inside a parent it cannot. `sid` must be a user account's SID.
pub fn allow_user_write(path: &Path, sid: &str) -> io::Result<()> {
    check_user_sid(sid)?;
    // `sid` matched `^S-1-5-21(-\d{1,10}){4}$` above, so it cannot change the descriptor's meaning.
    let sd = Descriptor::from_sddl(&format!(
        "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1301bf;;;{sid})"
    ))?;
    set_dacl(path, &sd)
}

/// Write `bytes` to a new file `path` that only SYSTEM and Administrators can open (not Users): what
/// was there is removed, the file is created unshared, so nothing else can open it, and its access
/// list is set before anything is written. For the service's database settings, which hold a
/// password. Needs an elevated process.
pub fn write_admin_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(path)?;
    let sd = Descriptor::from_sddl("O:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)")?;
    set_owner_and_dacl(path, &sd)?;
    file.write_all(bytes)
}

/// Create folder `path` if it is missing and give it owner Administrators and a protected access list
/// of SYSTEM and Administrators only, inherited by what is created in it: no one else can list, read
/// or write it (the vault). A link under that name is refused, never followed. Needs an elevated
/// process.
pub fn make_private_dir(path: &Path) -> io::Result<()> {
    match std::fs::create_dir(path) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    // Held while the list is set, so the folder cannot be swapped for a link in between.
    let _held = crate::startup::open_folder(path)?;
    let sd = Descriptor::from_sddl("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)")?;
    set_owner_and_dacl(path, &sd)
}

/// `path`'s owner and DACL as SDDL (`O:BAD:P(A;;FA;;;SY)...`): for tests that check an access list.
#[allow(unsafe_code)]
pub fn dacl_sddl(path: &Path) -> io::Result<String> {
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW,
        SDDL_REVISION_1, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION};
    let info = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut sd = null_mut();
    // SAFETY: `name` is NUL-terminated; `sd` receives a LocalAlloc'd descriptor freed below.
    let st = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            info,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut sd,
        )
    };
    if st != 0 {
        return Err(io::Error::from_raw_os_error(st as i32));
    }
    let (mut text, mut len) = (null_mut(), 0u32);
    // SAFETY: `sd` is valid; `text` receives a LocalAlloc'd string of `len` units freed below.
    let ok = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            info,
            &mut text,
            &mut len,
        )
    };
    let out = if ok == 0 {
        Err(last())
    } else {
        // SAFETY: `text` holds `len` UTF-16 units including the NUL.
        let units = unsafe { std::slice::from_raw_parts(text, len as usize) };
        let s = String::from_utf16_lossy(units)
            .trim_end_matches(char::from(0))
            .to_owned();
        // SAFETY: frees the string the call allocated, once.
        unsafe { LocalFree(text.cast()) };
        Ok(s)
    };
    // SAFETY: frees the descriptor GetNamedSecurityInfoW allocated, once.
    unsafe { LocalFree(sd) };
    out
}

/// Set `path`'s DACL (protected) from `sd`.
fn set_dacl(path: &Path, sd: &Descriptor) -> io::Result<()> {
    set_security(path, sd, false)
}

/// Set `path`'s owner and DACL (protected) from `sd`.
fn set_owner_and_dacl(path: &Path, sd: &Descriptor) -> io::Result<()> {
    set_security(path, sd, true)
}

#[allow(unsafe_code)]
fn set_security(path: &Path, sd: &Descriptor, owner: bool) -> io::Result<()> {
    use windows_sys::Win32::Security::Authorization::{SE_FILE_OBJECT, SetNamedSecurityInfoW};
    use windows_sys::Win32::Security::{
        DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    };
    let dacl = sd.dacl()?;
    let (info, owner) = if owner {
        (OWNER_SECURITY_INFORMATION, sd.owner()?)
    } else {
        (0, null_mut())
    };
    let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `name` is NUL-terminated; the owner (or null, when not set) and DACL point into `sd`,
    // alive for the call.
    let st = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            info | DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            owner,
            null_mut(),
            dacl,
            null(),
        )
    };
    if st != 0 {
        return Err(io::Error::from_raw_os_error(st as i32));
    }
    Ok(())
}

/// Give folder `path` a Low mandatory label, inherited by what is created in it (`S:(ML;OICI;NW;;;LW)`),
/// so a Low-integrity `claude -p` can write there and nowhere else (ADR 0008 §8.2). Its DACL is kept.
#[allow(unsafe_code)]
pub fn label_low(path: &Path) -> io::Result<()> {
    use windows_sys::Win32::Security::Authorization::{SE_FILE_OBJECT, SetNamedSecurityInfoW};
    use windows_sys::Win32::Security::LABEL_SECURITY_INFORMATION;
    let sd = Descriptor::from_sddl("S:(ML;OICI;NW;;;LW)")?;
    let sacl = sd.sacl()?;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `name` is NUL-terminated; the SACL points into `sd`, alive for the call.
    let st = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null(),
            sacl,
        )
    };
    if st != 0 {
        return Err(io::Error::from_raw_os_error(st as i32));
    }
    Ok(())
}

// ---- The service's access list ---------------------------------------------------------------------

/// Let `sid` query, start and stop the service without elevation, so Board's "Start service" works.
/// Replaces the service's DACL with the usual one (SYSTEM, administrators, interactive read) plus one
/// entry for this user, added with `SetEntriesInAclW` (the SID is never put into an SDDL string).
/// Needs an elevated process.
#[allow(unsafe_code)]
pub fn allow_user_to_control(service: &str, sid: &str) -> io::Result<()> {
    use windows_sys::Win32::Security::Authorization::{
        EXPLICIT_ACCESS_W, NO_MULTIPLE_TRUSTEE, SET_ACCESS, SetEntriesInAclW, TRUSTEE_IS_SID,
        TRUSTEE_IS_USER, TRUSTEE_W,
    };
    use windows_sys::Win32::Security::{
        InitializeSecurityDescriptor, NO_INHERITANCE, SECURITY_DESCRIPTOR,
        SetSecurityDescriptorDacl,
    };
    use windows_sys::Win32::System::Services::{
        CloseServiceHandle, OpenSCManagerW, OpenServiceW, SetServiceObjectSecurity,
    };
    const WRITE_DAC: u32 = 0x0004_0000;
    const SC_MANAGER_CONNECT: u32 = 0x0001;
    const DACL_SECURITY_INFORMATION: u32 = 4;
    // QUERY_STATUS, START, STOP, PAUSE_CONTINUE, INTERROGATE and READ_CONTROL (`LCRPWPDTLORC`).
    const USER_RIGHTS: u32 = 0x0004 | 0x0010 | 0x0020 | 0x0040 | 0x0080 | 0x0002_0000;
    check_user_sid(sid)?;
    let base = Descriptor::from_sddl(
        "D:(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWLOCRRC;;;IU)",
    )?;
    let base_dacl = base.dacl()?;
    let w = wide(sid);
    let mut psid = null_mut();
    // SAFETY: `w` is NUL-terminated; `psid` receives a LocalAlloc'd SID freed below.
    if unsafe { ConvertStringSidToSidW(w.as_ptr(), &mut psid) } == 0 {
        return Err(last());
    }
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: USER_RIGHTS,
        grfAccessMode: SET_ACCESS,
        grfInheritance: NO_INHERITANCE,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_USER,
            ptstrName: psid.cast(),
        },
    };
    let mut acl = null_mut();
    // SAFETY: one entry whose SID is alive; `base_dacl` belongs to `base`; `acl` receives a
    // LocalAlloc'd ACL freed below.
    let st = unsafe { SetEntriesInAclW(1, &entry, base_dacl, &mut acl) };
    let result = if st != 0 {
        Err(io::Error::from_raw_os_error(st as i32))
    } else {
        // SAFETY: a zeroed SECURITY_DESCRIPTOR is initialised by the call below.
        let mut sd: SECURITY_DESCRIPTOR = unsafe { std::mem::zeroed() };
        let psd = std::ptr::from_mut(&mut sd).cast();
        // SAFETY: `psd` points at `sd`, alive for the rest of this block; `acl` is valid.
        let ok = unsafe {
            InitializeSecurityDescriptor(psd, 1) != 0
                && SetSecurityDescriptorDacl(psd, 1, acl, 0) != 0
        };
        if !ok {
            Err(last())
        } else {
            // SAFETY: local machine, connect access.
            let scm = unsafe { OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT) };
            if scm.is_null() {
                Err(last())
            } else {
                let name = wide(service);
                // SAFETY: `scm` is open; `name` is NUL-terminated.
                let svc = unsafe { OpenServiceW(scm, name.as_ptr(), WRITE_DAC) };
                let r = if svc.is_null() {
                    Err(last())
                } else {
                    // SAFETY: `svc` is open with WRITE_DAC; `psd` is a valid descriptor.
                    let ok =
                        unsafe { SetServiceObjectSecurity(svc, DACL_SECURITY_INFORMATION, psd) };
                    let r = if ok == 0 { Err(last()) } else { Ok(()) };
                    // SAFETY: closes the service handle opened above.
                    unsafe { CloseServiceHandle(svc) };
                    r
                };
                // SAFETY: closes the manager handle opened above.
                unsafe { CloseServiceHandle(scm) };
                r
            }
        }
    };
    // SAFETY: frees the ACL (null when SetEntriesInAclW failed) and the SID allocated above, once.
    unsafe {
        LocalFree(acl.cast());
        LocalFree(psid);
    }
    result
}

/// Let `sid` open this process with `PROCESS_QUERY_LIMITED_INFORMATION` only, so Board (unelevated,
/// same account) can read the image path of the process serving the Hotline and check it is the
/// installed news.exe. A service's process gets the default access list of its token, which names
/// SYSTEM, administrators and the logon session but not the account's own SID.
#[allow(unsafe_code)]
pub fn let_user_identify_this_process(sid: &str) -> io::Result<()> {
    use windows_sys::Win32::Security::Authorization::{
        EXPLICIT_ACCESS_W, GRANT_ACCESS, GetSecurityInfo, NO_MULTIPLE_TRUSTEE, SE_KERNEL_OBJECT,
        SetEntriesInAclW, SetSecurityInfo, TRUSTEE_IS_SID, TRUSTEE_IS_USER, TRUSTEE_W,
    };
    use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, NO_INHERITANCE};
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    check_user_sid(sid)?;
    let w = wide(sid);
    let mut psid = null_mut();
    // SAFETY: `w` is NUL-terminated; `psid` receives a LocalAlloc'd SID freed below.
    if unsafe { ConvertStringSidToSidW(w.as_ptr(), &mut psid) } == 0 {
        return Err(last());
    }
    let mut dacl = null_mut();
    let mut sd = null_mut();
    // SAFETY: the pseudo-handle of this process (full access); `dacl` points into `sd`, which
    // receives a LocalAlloc'd descriptor freed below.
    let st = unsafe {
        GetSecurityInfo(
            GetCurrentProcess(),
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut dacl,
            null_mut(),
            &mut sd,
        )
    };
    let mut acl = null_mut();
    let result = if st != 0 {
        Err(io::Error::from_raw_os_error(st as i32))
    } else {
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: PROCESS_QUERY_LIMITED_INFORMATION,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: NO_INHERITANCE,
            Trustee: TRUSTEE_W {
                pMultipleTrustee: null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_USER,
                ptstrName: psid.cast(),
            },
        };
        // SAFETY: one entry whose SID is alive; `dacl` belongs to `sd`; `acl` receives a
        // LocalAlloc'd ACL freed below.
        let st = unsafe { SetEntriesInAclW(1, &entry, dacl, &mut acl) };
        if st != 0 {
            Err(io::Error::from_raw_os_error(st as i32))
        } else {
            // SAFETY: this process's pseudo-handle has WRITE_DAC; `acl` is a valid ACL.
            let st = unsafe {
                SetSecurityInfo(
                    GetCurrentProcess(),
                    SE_KERNEL_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    null_mut(),
                    null_mut(),
                    acl,
                    null(),
                )
            };
            if st != 0 {
                Err(io::Error::from_raw_os_error(st as i32))
            } else {
                Ok(())
            }
        }
    };
    // SAFETY: frees what the calls above allocated (each null when its call failed), once.
    unsafe {
        LocalFree(acl.cast());
        LocalFree(sd);
        LocalFree(psid);
    }
    result
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_board_shortcut_points_at_the_exe_with_board() {
        use windows_sys::Win32::UI::Shell::FOLDERID_System;
        let dir = std::env::temp_dir().join(format!("news-lnk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lnk = dir.join(SHORTCUT_NAME);
        let exe = Path::new(r"C:\Program Files\News\news.exe");
        write_shortcut(&known_folder(&FOLDERID_System).unwrap(), &lnk, exe).unwrap();
        let bytes = std::fs::read(&lnk).unwrap();
        // A shell link starts with its header size, 0x4C, and holds the argument as UTF-16.
        assert_eq!(bytes[0], 0x4C);
        // At any byte offset: the string need not start on an even one.
        let board: Vec<u8> = "board".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(bytes.windows(board.len()).any(|w| w == board));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn this_process_can_be_made_identifiable_by_its_own_user() {
        let sid = crate::current_user_sid().unwrap();
        let_user_identify_this_process(&sid).unwrap();
        assert!(
            let_user_identify_this_process("S-1-5-18").is_err(),
            "only a user SID"
        );
    }

    #[test]
    fn our_own_account_resolves_to_our_own_sid() {
        let me = crate::current_user_sid().unwrap();
        let user = std::env::var("USERNAME").unwrap();
        assert_eq!(account_sid(&user).unwrap(), me);
        assert_eq!(account_sid(&format!(r".\{user}")).unwrap(), me);
        assert!(account_sid("a\"b").is_err());
        assert!(account_sid("no-such-account-7f3a9c").is_err());
    }

    #[test]
    fn a_sid_that_is_not_a_user_account_never_reaches_an_access_list() {
        for bad in ["S-1-1-0", "S-1-5-21-1-2-3-4)(A;;GA;;;WD)", "WD"] {
            let e = allow_user_to_control(crate::SERVICE_NAME, bad).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{bad}");
            assert_eq!(
                grant_service_logon(bad).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
        }
    }

    #[test]
    fn the_install_folder_is_under_program_files() {
        let p = install_paths().unwrap();
        assert!(p.dir.ends_with("News"), "{}", p.dir.display());
        assert!(p.dir.parent().unwrap().exists());
    }
}
