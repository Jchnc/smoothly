//! Films of the screen, written by what Windows has for that.
use crate::image::Pixels;
use crate::screen::{Area, Camera};
use crate::Post;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;

/// Pictures a second.
const RATE: u32 = 30;

/// One that is finished.
pub struct Made {
    pub file: PathBuf,
    pub seconds: i64,
    pub bytes: u64,
    /// A small picture of how it begins.
    pub small: Option<Pixels>,
}
/// One that is being made. It ends when this goes.
pub struct Film(Arc<AtomicBool>);
impl Drop for Film {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

/// How many are being made, or finished.
static BUSY: AtomicUsize = AtomicUsize::new(0);
/// The program ends, and every film with it.
static ENDS: AtomicBool = AtomicBool::new(false);

/// End all films and wait until they are whole, but no longer than that. For the end of the program: half a film plays nowhere.
pub fn end_all(time: Duration) {
    ENDS.store(true, SeqCst);
    let since = Instant::now();
    while BUSY.load(SeqCst) > 0 && since.elapsed() < time {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Film a part of the desktop. `done` hears of the film once it is finished, or that there is none.
pub fn start(a: Area, to: PathBuf, done: Post<Option<Made>>) -> Film {
    let over = Arc::new(AtomicBool::new(false));
    let end = over.clone();
    crate::util::thread("film", move || {
        BUSY.fetch_add(1, SeqCst);
        let made = crate::util::shield(Err(Error::from(windows::Win32::Foundation::E_FAIL)), || unsafe { make(a, &to, &end) });
        if let Err(e) = &made {
            eprintln!("film: {e}");
            // Half a film plays nowhere.
            let _ = std::fs::remove_file(&to);
        }
        BUSY.fetch_sub(1, SeqCst);
        done(made.ok().map(|(time, small)| Made { seconds: (time.as_secs_f64().round() as i64).max(1), bytes: std::fs::metadata(&to).map_or(0, |m| m.len()), small, file: to }));
    });
    Film(over)
}

/// Two numbers in one, as Media Foundation has sizes and rates.
fn both(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}
unsafe fn picture(kind: GUID, w: u32, h: u32) -> Result<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, &kind)?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, both(w, h))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, both(RATE, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, both(1, 1))?;
        Ok(t)
    }
}
unsafe fn make(a: Area, to: &std::path::Path, end: &AtomicBool) -> Result<(Duration, Option<Pixels>)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let made = write(a, to, end);
        let _ = MFShutdown();
        made
    }
}
unsafe fn write(a: Area, to: &std::path::Path, end: &AtomicBool) -> Result<(Duration, Option<Pixels>)> {
    unsafe {
        // The format wants even sizes.
        let (w, h) = (a.w & !1, a.h & !1);
        let camera = Camera::new(w, h).ok_or(Error::from(windows::Win32::Foundation::E_INVALIDARG))?;
        let mut with = None;
        MFCreateAttributes(&mut with, 1)?;
        if let Some(with) = &with {
            with.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        }
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(to.as_os_str()), None, with.as_ref())?;
        let (wu, hu) = (w as u32, h as u32);
        let out = picture(MFVideoFormat_H264, wu, hu)?;
        out.SetUINT32(&MF_MT_AVG_BITRATE, (wu * hu * 4).clamp(3_000_000, 24_000_000))?;
        let stream = writer.AddStream(&out)?;
        let seen = picture(MFVideoFormat_RGB32, wu, hu)?;
        seen.SetUINT32(&MF_MT_DEFAULT_STRIDE, wu * 4)?;
        writer.SetInputMediaType(stream, &seen, None)?;
        writer.BeginWriting()?;
        let each = Duration::from_secs(1) / RATE;
        let since = Instant::now();
        let mut next = since;
        let mut small = None;
        while !end.load(Relaxed) && !ENDS.load(Relaxed) {
            camera.look(a.x, a.y, true);
            let bytes = camera.bytes();
            if small.is_none() {
                let k = (320.0 / w.max(h) as f32).min(1.0);
                small = Some(camera.pixels().shrink((w as f32 * k) as u32, (h as f32 * k) as u32));
            }
            let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
            let mut at = std::ptr::null_mut();
            buffer.Lock(&mut at, None, None)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            // By the clock: a computer that has too much to do leaves pictures out, but the film is no faster for it.
            sample.SetSampleTime((since.elapsed().as_nanos() / 100) as i64)?;
            sample.SetSampleDuration((each.as_nanos() / 100) as i64)?;
            writer.WriteSample(stream, &sample)?;
            next = (next + each).max(Instant::now());
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        }
        let time = since.elapsed();
        writer.Finalize()?;
        Ok((time, small))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "films a corner of the real screen for a second"]
    fn a_film_can_be_played() {
        let to = std::env::temp_dir().join("smoothly-film-test.mp4");
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let film = start(Area::new(0, 0, 321, 200), to.clone(), Arc::new(move |f| drop(tx.lock().unwrap().send(f))));
        std::thread::sleep(Duration::from_millis(1200));
        drop(film);
        let made = rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
        assert!(made.file == to && made.seconds == 1 && made.bytes > 1000 && made.small.is_some_and(|s| s.w == 320));
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(to.as_os_str()), None).unwrap();
            let kind = reader.GetNativeMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0).unwrap();
            assert_eq!(kind.GetUINT64(&MF_MT_FRAME_SIZE).unwrap(), both(320, 200));
            let long = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).unwrap();
            let seconds = u64::try_from(&long).unwrap() as f64 / 1e7;
            assert!((0.4..2.0).contains(&seconds), "{seconds}");
        }
        let _ = std::fs::remove_file(to);
    }
}
