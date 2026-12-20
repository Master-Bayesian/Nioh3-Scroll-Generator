use super::settings::WORD_COUNT;
use std::path::Path;

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{
        ffi::OsString,
        mem::size_of,
        os::windows::ffi::{OsStrExt, OsStringExt},
        ptr::NonNull,
        sync::{
            atomic::{AtomicU32, Ordering::SeqCst},
            Mutex, OnceLock,
        },
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0},
        System::{
            Memory::{
                CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
                MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
            },
            Threading::{
                CreateMutexW, OpenProcess, QueryFullProcessImageNameW, ReleaseMutex,
                WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
    };

    const NAME: &str = r"Local\Nioh3StudioRenoDxSdrV1";
    const WRITER: &str = r"Local\Nioh3StudioRenoDxSdrV1Writer";

    #[repr(C)]
    struct Block {
        sequence: AtomicU32,
        version: AtomicU32,
        pid: AtomicU32,
        start_low: AtomicU32,
        start_high: AtomicU32,
        checksum: AtomicU32,
        acknowledged: AtomicU32,
        words: [AtomicU32; WORD_COUNT],
    }
    const _: () = assert!(size_of::<Block>() == (7 + WORD_COUNT) * 4);

    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    struct Mapping {
        _handle: Handle,
        view: MEMORY_MAPPED_VIEW_ADDRESS,
        block: NonNull<Block>,
    }
    // The view remains valid while owned, and all access uses aligned atomics.
    unsafe impl Send for Mapping {}
    impl Drop for Mapping {
        fn drop(&mut self) {
            unsafe { UnmapViewOfFile(self.view) };
        }
    }

    fn wide(value: &str) -> Vec<u16> {
        OsString::from(value).encode_wide().chain([0]).collect()
    }

    fn checksum(words: &[u32; WORD_COUNT]) -> u32 {
        words.iter().fold(2_166_136_261, |hash, word| {
            (hash ^ word).wrapping_mul(16_777_619)
        })
    }

    impl Mapping {
        fn open(name: &str) -> Option<Self> {
            let handle = unsafe {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    std::ptr::null(),
                    PAGE_READWRITE,
                    0,
                    size_of::<Block>() as u32,
                    wide(name).as_ptr(),
                )
            };
            if handle.is_null() {
                return None;
            }
            let handle = Handle(handle);
            let view =
                unsafe { MapViewOfFile(handle.0, FILE_MAP_ALL_ACCESS, 0, 0, size_of::<Block>()) };
            let block = NonNull::new(view.Value.cast())?;
            Some(Self {
                _handle: handle,
                view,
                block,
            })
        }

        fn block(&self) -> &Block {
            // A page-file mapping starts zeroed, which is valid for every field.
            unsafe { self.block.as_ref() }
        }

        fn write(&self, pid: u32, start: u64, words: &[u32; WORD_COUNT]) -> u32 {
            let block = self.block();
            let pending = block.sequence.load(SeqCst).wrapping_add(1) | 1;
            block.sequence.store(pending, SeqCst);
            block.acknowledged.store(0, SeqCst);
            block.version.store(super::super::settings::VERSION, SeqCst);
            block.pid.store(pid, SeqCst);
            block.start_low.store(start as u32, SeqCst);
            block.start_high.store((start >> 32) as u32, SeqCst);
            block.checksum.store(checksum(words), SeqCst);
            for (cell, word) in block.words.iter().zip(words) {
                cell.store(*word, SeqCst);
            }
            let complete = pending.wrapping_add(1).max(2);
            block.sequence.store(complete, SeqCst);
            complete
        }
    }

    fn instance(executable: &Path, pids: &[u32]) -> Option<(u32, u64)> {
        let [pid] = pids else { return None };
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, *pid) };
        if handle.is_null() {
            return None;
        }
        let handle = Handle(handle);
        let mut path = vec![0; 32768];
        let mut len = path.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle.0, 0, path.as_mut_ptr(), &mut len) };
        if ok == 0 {
            return None;
        }
        let running = std::fs::canonicalize(OsString::from_wide(&path[..len as usize])).ok()?;
        if !running
            .to_string_lossy()
            .eq_ignore_ascii_case(&executable.to_string_lossy())
        {
            return None;
        }
        Some((*pid, nioh3_runtime::process_creation_filetime(*pid).ok()??))
    }

    fn shared() -> &'static Mutex<Option<Mapping>> {
        static MAPPING: OnceLock<Mutex<Option<Mapping>>> = OnceLock::new();
        MAPPING.get_or_init(|| Mutex::new(None))
    }

    pub(in super::super) fn publish(
        executable: &Path,
        pids: &[u32],
        words: &[u32; WORD_COUNT],
    ) -> bool {
        let Some((pid, start)) = instance(executable, pids) else {
            return false;
        };
        let Ok(mut mapping) = shared().lock() else {
            return false;
        };
        if mapping.is_none() {
            *mapping = Mapping::open(NAME);
        }
        let Some(mapping) = mapping.as_ref() else {
            return false;
        };
        let writer = unsafe { CreateMutexW(std::ptr::null(), 0, wide(WRITER).as_ptr()) };
        if writer.is_null() {
            return false;
        }
        let writer = Handle(writer);
        if !matches!(
            unsafe { WaitForSingleObject(writer.0, 250) },
            WAIT_OBJECT_0 | WAIT_ABANDONED
        ) {
            return false;
        }
        mapping.write(pid, start, words);
        unsafe { ReleaseMutex(writer.0) };
        true
    }

    pub(in super::super) fn acknowledged(executable: &Path, pids: &[u32]) -> bool {
        let Some((pid, start)) = instance(executable, pids) else {
            return false;
        };
        let Ok(mapping) = shared().lock() else {
            return false;
        };
        let Some(mapping) = mapping.as_ref() else {
            return false;
        };
        let block = mapping.block();
        let sequence = block.sequence.load(SeqCst);
        sequence != 0
            && sequence & 1 == 0
            && block.pid.load(SeqCst) == pid
            && block.start_low.load(SeqCst) == start as u32
            && block.start_high.load(SeqCst) == (start >> 32) as u32
            && block.acknowledged.load(SeqCst) == sequence
            && block.sequence.load(SeqCst) == sequence
    }

    #[test]
    fn mapping_round_trip() {
        // The production name receives a private suffix so this test cannot touch a game.
        let name = format!("{NAME}.test.{}", uuid::Uuid::new_v4());
        let sender = Mapping::open(&name).unwrap();
        let receiver = Mapping::open(&name).unwrap();
        let words = std::array::from_fn(|i| (i as f32 * 0.25).to_bits());
        let sequence = sender.write(42, 1_u64 << 48, &words);
        let block = receiver.block();
        assert_eq!(block.sequence.load(SeqCst), sequence);
        assert_eq!(block.version.load(SeqCst), 1);
        assert_eq!(block.pid.load(SeqCst), 42);
        assert_eq!(block.start_high.load(SeqCst), 1 << 16);
        assert_eq!(block.words.each_ref().map(|word| word.load(SeqCst)), words);
        assert_eq!(block.checksum.load(SeqCst), checksum(&words));
        block.acknowledged.store(sequence, SeqCst);
        assert_eq!(sender.block().acknowledged.load(SeqCst), sequence);
    }
}

#[cfg(windows)]
pub(super) use windows::{acknowledged, publish};
#[cfg(not(windows))]
pub(super) fn publish(_: &Path, _: &[u32], _: &[u32; WORD_COUNT]) -> bool {
    false
}
#[cfg(not(windows))]
pub(super) fn acknowledged(_: &Path, _: &[u32]) -> bool {
    false
}
