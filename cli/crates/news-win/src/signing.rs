//! Signed-client trust (ADR 0019 §5, §6.2): open a client's image without following a final link,
//! check its embedded Authenticode signature on that same handle, and make the Board signing
//! certificate (key generated in memory, never on disk).

use crate::{Authenticode, OpenedImage, SigningCert};
use std::ffi::c_void;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Security::Cryptography::*;
use windows_sys::Win32::Security::WinTrust::*;
use zeroize::Zeroizing;

fn last() -> io::Error {
    io::Error::last_os_error()
}

fn hr(code: i32) -> io::Result<()> {
    if code < 0 {
        Err(io::Error::from_raw_os_error(code))
    } else {
        Ok(())
    }
}

/// Open `path` for the Board check: read access, shared for reading only (no writer can hold it or
/// open it while we do), the final component opened as itself (`FILE_FLAG_OPEN_REPARSE_POINT`), and
/// its final path and file id read from the handle.
#[allow(unsafe_code)]
pub fn open_image(path: &Path) -> io::Result<OpenedImage> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ID_INFO, FileIdInfo, GetFileInformationByHandleEx,
    };
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let is_link = file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    let final_path = crate::final_path(&file)?;
    // SAFETY: a zeroed FILE_ID_INFO is valid; the call fills it.
    let mut id: FILE_ID_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: a handle we own; `id` is a FILE_ID_INFO of the size passed.
    if unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle() as HANDLE,
            FileIdInfo,
            std::ptr::from_mut(&mut id).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    } == 0
    {
        return Err(last());
    }
    Ok(OpenedImage {
        file,
        final_path,
        is_link,
        volume: id.VolumeSerialNumber,
        file_id: u128::from_le_bytes(id.FileId.Identifier),
    })
}

/// `WinVerifyTrust` (generic verify v2, no UI, no revocation, no network) on the open handle of
/// `image`, with the count of secondary signatures and the first signer's leaf certificate taken from
/// the provider data of that same call. The caller decides what the result means.
#[allow(unsafe_code)]
pub fn authenticode(image: &OpenedImage) -> io::Result<Authenticode> {
    let path: Vec<u16> = image.final_path.as_os_str().encode_wide_nul();
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: path.as_ptr(),
        hFile: image.file.as_raw_handle() as HANDLE,
        pgKnownSubject: null_mut(),
    };
    let mut settings = WINTRUST_SIGNATURE_SETTINGS {
        cbStruct: size_of::<WINTRUST_SIGNATURE_SETTINGS>() as u32,
        dwIndex: 0,
        dwFlags: WSS_VERIFY_SPECIFIC | WSS_GET_SECONDARY_SIG_COUNT,
        cSecondarySigs: 0,
        dwVerifiedSigIndex: 0,
        pCryptoPolicy: null_mut(),
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        pPolicyCallbackData: null_mut(),
        pSIPClientData: null_mut(),
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        hWVTStateData: null_mut(),
        pwszURLReference: null_mut(),
        dwProvFlags: WTD_REVOCATION_CHECK_NONE | WTD_CACHE_ONLY_URL_RETRIEVAL,
        dwUIContext: WTD_UICONTEXT_EXECUTE,
        pSignatureSettings: &mut settings,
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: every pointer in `data` points at locals that outlive both calls; no window.
    let status = unsafe {
        WinVerifyTrust(
            null_mut(),
            &mut action,
            std::ptr::from_mut(&mut data).cast(),
        )
    };
    let mut leaf = None;
    if !data.hWVTStateData.is_null() {
        // SAFETY: the state handle the verify call returned; the provider data, its signer and its
        // chain live until the close below, and the leaf's bytes are copied before then.
        unsafe {
            let prov = WTHelperProvDataFromStateData(data.hWVTStateData);
            if !prov.is_null() {
                let signer = WTHelperGetProvSignerFromChain(prov, 0, 0, 0);
                if !signer.is_null() && (*signer).csCertChain > 0 {
                    let cert = (*(*signer).pasCertChain).pCert;
                    if !cert.is_null() {
                        leaf = Some(
                            std::slice::from_raw_parts(
                                (*cert).pbCertEncoded,
                                (*cert).cbCertEncoded as usize,
                            )
                            .to_vec(),
                        );
                    }
                }
            }
        }
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        // SAFETY: closes the state of the call above, once.
        unsafe {
            WinVerifyTrust(
                null_mut(),
                &mut action,
                std::ptr::from_mut(&mut data).cast(),
            )
        };
    }
    Ok(Authenticode {
        status,
        signatures: 1 + settings.cSecondarySigs,
        leaf,
    })
}

trait WideNul {
    fn encode_wide_nul(&self) -> Vec<u16>;
}

impl WideNul for std::ffi::OsStr {
    fn encode_wide_nul(&self) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        self.encode_wide().chain(Some(0)).collect()
    }
}

/// The extensions of a code-signing leaf, DER-encoded as `New-SelfSignedCertificate` writes them for
/// MSIX: key usage digitalSignature (critical), extended key usage code signing, basic constraints
/// CA=false.
const EXTENSIONS: [(&std::ffi::CStr, bool, &[u8]); 3] = [
    (c"2.5.29.15", true, &[0x03, 0x02, 0x07, 0x80]),
    (
        c"2.5.29.37",
        false,
        &[
            0x30, 0x0a, 0x06, 0x08, 0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x03,
        ],
    ),
    (c"2.5.29.19", false, &[0x30, 0x00]),
];

struct Store(HCERTSTORE);
impl Drop for Store {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: a store this code opened, closed once.
        unsafe { CertCloseStore(self.0, 0) };
    }
}

struct Cert(*const CERT_CONTEXT);
impl Drop for Cert {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: a context this code owns, freed once.
        unsafe { CertFreeCertificateContext(self.0) };
    }
}

struct Ncrypt(usize);
impl Drop for Ncrypt {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: a provider or key handle this code opened, freed once.
            unsafe { NCryptFreeObject(self.0) };
        }
    }
}

/// A new self-signed code-signing certificate for `subject_der` (an encoded X.500 name): an RSA 3072
/// key made in memory by the Microsoft Software Key Storage Provider without a name (ephemeral: never
/// persisted), SHA-256 signature, valid three years, exported once as an encrypted PKCS #12 with a
/// random password. Nothing touches the disk.
#[allow(unsafe_code)]
pub fn new_code_signing_cert(subject_der: &[u8]) -> io::Result<SigningCert> {
    let mut prov = Ncrypt(0);
    // SAFETY: `prov.0` receives a provider handle freed on drop.
    hr(unsafe { NCryptOpenStorageProvider(&mut prov.0, MS_KEY_STORAGE_PROVIDER, 0) })?;
    // Declared after `prov`, so it is freed first.
    let mut key = Ncrypt(0);
    // SAFETY: no key name, so the key is ephemeral; `key.0` receives a handle freed on drop.
    hr(unsafe {
        NCryptCreatePersistedKey(prov.0, &mut key.0, BCRYPT_RSA_ALGORITHM, null(), 0, 0)
    })?;
    let bits: u32 = 3072;
    let export: u32 = NCRYPT_ALLOW_EXPORT_FLAG | NCRYPT_ALLOW_PLAINTEXT_EXPORT_FLAG;
    for (name, value) in [
        (NCRYPT_LENGTH_PROPERTY, bits),
        (NCRYPT_EXPORT_POLICY_PROPERTY, export),
    ] {
        // SAFETY: a u32 property of the size passed, on a key not yet finalised.
        hr(unsafe {
            NCryptSetProperty(
                key.0,
                name,
                std::ptr::from_ref(&value).cast(),
                4,
                NCRYPT_SILENT_FLAG,
            )
        })?;
    }
    // SAFETY: finalises the key handle above.
    hr(unsafe { NCryptFinalizeKey(key.0, NCRYPT_SILENT_FLAG) })?;

    let subject = CRYPT_INTEGER_BLOB {
        cbData: subject_der.len() as u32,
        pbData: subject_der.as_ptr().cast_mut(),
    };
    let mut ext: Vec<CERT_EXTENSION> = EXTENSIONS
        .iter()
        .map(|(oid, critical, der)| CERT_EXTENSION {
            pszObjId: oid.as_ptr().cast::<u8>().cast_mut(),
            fCritical: i32::from(*critical),
            Value: CRYPT_INTEGER_BLOB {
                cbData: der.len() as u32,
                pbData: der.as_ptr().cast_mut(),
            },
        })
        .collect();
    let exts = CERT_EXTENSIONS {
        cExtension: ext.len() as u32,
        rgExtension: ext.as_mut_ptr(),
    };
    let alg = CRYPT_ALGORITHM_IDENTIFIER {
        pszObjId: c"1.2.840.113549.1.1.11".as_ptr().cast::<u8>().cast_mut(),
        Parameters: CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        },
    };
    let end = years_from_now(3);
    // SAFETY: every pointer refers to locals alive for the call; NO_KEY_INFO because the key has no
    // name to record (the key handle is attached in the memory store below instead).
    let cert = Cert(unsafe {
        CertCreateSelfSignCertificate(
            key.0,
            &subject,
            CERT_CREATE_SELFSIGN_NO_KEY_INFO,
            null(),
            &alg,
            null(),
            &end,
            &exts,
        )
    });
    if cert.0.is_null() {
        return Err(last());
    }
    // SAFETY: `cert.0` is a valid context; its encoded bytes live as long as it does.
    let der = unsafe {
        std::slice::from_raw_parts((*cert.0).pbCertEncoded, (*cert.0).cbCertEncoded as usize)
    }
    .to_vec();
    let mut sha1 = [0u8; 20];
    let mut n = 20u32;
    // SAFETY: `sha1` holds `n` bytes.
    if unsafe {
        CertGetCertificateContextProperty(
            cert.0,
            CERT_SHA1_HASH_PROP_ID,
            sha1.as_mut_ptr().cast(),
            &mut n,
        )
    } == 0
    {
        return Err(last());
    }

    // SAFETY: an in-memory store, closed on drop.
    let mem = Store(unsafe { CertOpenStore(CERT_STORE_PROV_MEMORY, 0, 0, 0, null()) });
    if mem.0.is_null() {
        return Err(last());
    }
    let mut held: *mut CERT_CONTEXT = null_mut();
    // SAFETY: both valid; `held` receives the store's own context, freed below.
    if unsafe { CertAddCertificateContextToStore(mem.0, cert.0, CERT_STORE_ADD_NEW, &mut held) }
        == 0
    {
        return Err(last());
    }
    let held = Cert(held);
    // The key context is how the export finds the private key; NO_CRYPT_RELEASE keeps the handle
    // ours (`key` frees it on drop).
    let ctx = CERT_KEY_CONTEXT {
        cbSize: size_of::<CERT_KEY_CONTEXT>() as u32,
        Anonymous: CERT_KEY_CONTEXT_0 { hNCryptKey: key.0 },
        dwKeySpec: CERT_NCRYPT_KEY_SPEC,
    };
    // SAFETY: the store's context and a key context of a finalised key alive until the export ends.
    if unsafe {
        CertSetCertificateContextProperty(
            held.0,
            CERT_KEY_CONTEXT_PROP_ID,
            CERT_STORE_NO_CRYPT_RELEASE_FLAG,
            std::ptr::from_ref(&ctx).cast(),
        )
    } == 0
    {
        return Err(last());
    }
    let password = random_password()?;
    let wpass: Zeroizing<Vec<u16>> =
        Zeroizing::new(password.encode_utf16().chain(Some(0)).collect());
    let mut blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // REPORT_NO_PRIVATE_KEY (not in windows-sys): fail rather than export a PFX without the key.
    const REPORT_NO_PRIVATE_KEY: u32 = 1;
    let flags = EXPORT_PRIVATE_KEYS
        | REPORT_NO_PRIVATE_KEY
        | REPORT_NOT_ABLE_TO_EXPORT_PRIVATE_KEY
        | PKCS12_EXPORT_PBES2_PARAMS;
    let pbes2 = PKCS12_PBES2_EXPORT_PARAMS {
        dwSize: size_of::<PKCS12_PBES2_EXPORT_PARAMS>() as u32,
        hNcryptDescriptor: null_mut(),
        pwszPbes2Alg: PKCS12_PBES2_ALG_AES256_SHA256.cast_mut(),
    };
    let para: *const c_void = std::ptr::from_ref(&pbes2).cast();
    // SAFETY: a size query (`pbData` null), then the export into a buffer of that size.
    if unsafe { PFXExportCertStoreEx(mem.0, &mut blob, wpass.as_ptr(), para, flags) } == 0 {
        return Err(last());
    }
    let mut pfx = Zeroizing::new(vec![0u8; blob.cbData as usize]);
    blob.pbData = pfx.as_mut_ptr();
    // SAFETY: `pfx` holds `blob.cbData` bytes.
    if unsafe { PFXExportCertStoreEx(mem.0, &mut blob, wpass.as_ptr(), para, flags) } == 0 {
        return Err(last());
    }
    pfx.truncate(blob.cbData as usize);
    drop(held);
    drop(mem);
    Ok(SigningCert {
        der,
        sha1,
        pfx,
        password,
    })
}

/// 32 random bytes from the system RNG, as 64 hex digits.
#[allow(unsafe_code)]
fn random_password() -> io::Result<Zeroizing<String>> {
    use std::fmt::Write;
    let mut raw = Zeroizing::new([0u8; 32]);
    // SAFETY: `raw` holds the 32 bytes asked for; the system-preferred RNG needs no handle.
    let st = unsafe {
        BCryptGenRandom(
            null_mut(),
            raw.as_mut_ptr(),
            raw.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if st < 0 {
        return Err(io::Error::other(format!("BCryptGenRandom failed: {st:#x}")));
    }
    let mut s = Zeroizing::new(String::with_capacity(64));
    for b in raw.iter() {
        let _ = write!(s, "{b:02x}");
    }
    Ok(s)
}

/// Now plus `years`, in UTC (29 February becomes the 28th).
#[allow(unsafe_code)]
fn years_from_now(years: u16) -> windows_sys::Win32::Foundation::SYSTEMTIME {
    use windows_sys::Win32::System::SystemInformation::GetSystemTime;
    // SAFETY: a zeroed SYSTEMTIME is valid; the call fills it.
    let mut t = unsafe { std::mem::zeroed() };
    // SAFETY: `t` is a SYSTEMTIME.
    unsafe { GetSystemTime(&mut t) };
    t.wYear += years;
    if t.wMonth == 2 && t.wDay == 29 {
        t.wDay = 28;
    }
    t.wDayOfWeek = 0;
    t
}

/// Add the certificate `der` (public part only) to `LocalMachine\TrustedPeople`, so Windows will
/// sideload packages it signs; an identical one already there is kept. Needs an elevated process.
#[allow(unsafe_code)]
pub fn trust_in_machine_people(der: &[u8]) -> io::Result<()> {
    let name: Vec<u16> = "TrustedPeople".encode_utf16().chain(Some(0)).collect();
    // SAFETY: the machine's TrustedPeople system store, opened existing, closed on drop.
    let store = Store(unsafe {
        CertOpenStore(
            CERT_STORE_PROV_SYSTEM_W,
            0,
            0,
            CERT_SYSTEM_STORE_LOCAL_MACHINE | CERT_STORE_OPEN_EXISTING_FLAG,
            name.as_ptr().cast(),
        )
    });
    if store.0.is_null() {
        return Err(last());
    }
    // SAFETY: `der` is `len` bytes; no context is returned.
    if unsafe {
        CertAddEncodedCertificateToStore(
            store.0,
            X509_ASN_ENCODING,
            der.as_ptr(),
            der.len() as u32,
            CERT_STORE_ADD_USE_EXISTING,
            null_mut(),
        )
    } == 0
    {
        return Err(last());
    }
    Ok(())
}
