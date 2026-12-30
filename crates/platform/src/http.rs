//! One question to a web server at a time, encrypted, with the means of Windows.
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Networking::WinHttp::*;

/// Closed when it goes out of sight.
struct Handle(*mut core::ffi::c_void);
impl Handle {
    fn new(h: *mut core::ffi::c_void) -> Result<Handle> {
        if h.is_null() {
            return Err(Error::from_thread());
        }
        Ok(Handle(h))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}
fn wrong(m: impl Into<String>) -> Error {
    Error::new(E_FAIL, m.into())
}
/// `https://host/path` in two. Nothing else is asked for.
fn split(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let at = rest.find('/')?;
    let (host, path) = rest.split_at(at);
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-');
    (!host.is_empty() && host.bytes().all(plain)).then_some((host, path))
}

/// What a server says to a question.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub status: u32,
    /// So many seconds it wants to be left alone.
    pub wait: Option<u64>,
    pub body: Vec<u8>,
}
/// What is at that address, as long as it is no more than `most` bytes. Follows to where it is sent, but never out of
/// the encryption. Blocks; not for the interface.
pub fn get(url: &str, most: u64) -> Result<Vec<u8>> {
    // Says no more about who asks than it has to: a request without a name is turned away.
    let a = ask(url, "Smoothly", most)?;
    if a.status != 200 {
        return Err(wrong(format!("the server answers {}", a.status)));
    }
    Ok(a.body)
}
/// The same, whatever the server says. `name` is that of the program, for services that want to know it.
pub fn ask(url: &str, name: &str, most: u64) -> Result<Answer> {
    let (host, path) = split(url).ok_or_else(|| wrong("not an address that is asked for"))?;
    unsafe {
        let session = Handle::new(WinHttpOpen(&HSTRING::from(name), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000)?;
        let server = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let ask = Handle::new(WinHttpOpenRequest(server.0, w!("GET"), &HSTRING::from(path), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(ask.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(ask.0, std::ptr::null_mut())?;
        let number = |what: u32| {
            let (mut n, mut size) = (0u32, 4u32);
            WinHttpQueryHeaders(ask.0, what | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut n as *mut _ as _), &mut size, std::ptr::null_mut()).map(|()| n)
        };
        let mut out = Answer { status: number(WINHTTP_QUERY_STATUS_CODE)?, wait: number(WINHTTP_QUERY_RETRY_AFTER).ok().map(u64::from), body: vec![] };
        let mut piece = vec![0u8; 64 << 10];
        loop {
            let mut n = 0;
            WinHttpReadData(ask.0, piece.as_mut_ptr() as _, piece.len() as u32, &mut n)?;
            if n == 0 {
                return Ok(out);
            }
            out.body.extend_from_slice(&piece[..n as usize]);
            if out.body.len() as u64 > most {
                return Err(wrong("more than was expected"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_encrypted_addresses_are_asked() {
        assert_eq!(split("https://api.github.com/repos/a/b?c=1"), Some(("api.github.com", "/repos/a/b?c=1")));
        assert!(["http://a.b/c", "https://a.b", "https:///c", "https://user@a.b/c", "https://a.b:8/c", "file:///c"].iter().all(|u| split(u).is_none()));
    }
    #[test]
    #[ignore = "asks a real server"]
    fn it_reads_a_page_and_stops_at_too_much() {
        assert!(get("https://api.github.com/zen", 4096).is_ok_and(|b| !b.is_empty()));
        assert!(get("https://api.github.com/zen", 2).is_err());
        assert!(get("https://api.github.com/nothing-here", 4096).is_err());
    }
}
