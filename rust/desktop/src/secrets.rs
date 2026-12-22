//! Seals provider keys with Windows DPAPI, bound to the signed-in user.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};

fn transform(input: &[u8], seal: bool) -> Option<Vec<u8>> {
    let source = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(input.len()).ok()?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: `source` points at `input` for the length given, the API only reads
    // it, every optional argument is null, and `output` is a valid out pointer.
    let ok = unsafe {
        if seal {
            CryptProtectData(
                &source,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &source,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: on success `output` holds `cbData` bytes allocated by the API,
    // which are copied out and then freed once with `LocalFree`.
    unsafe {
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Some(bytes)
    }
}

/// `seal` turns text into base64 ciphertext; `open` reverses it.
pub fn run(operation: &str, data: &str) -> Option<String> {
    match operation {
        "seal" => transform(data.as_bytes(), true).map(|bytes| STANDARD.encode(bytes)),
        "open" => String::from_utf8(transform(&STANDARD.decode(data).ok()?, false)?).ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_text_opens_and_is_not_readable() {
        let sealed = run("seal", "sk-secret-value").unwrap();
        assert!(!sealed.contains("secret"));
        assert_eq!(run("open", &sealed).as_deref(), Some("sk-secret-value"));
        assert_eq!(run("open", "bm90IHNlYWxlZA=="), None);
    }
}
