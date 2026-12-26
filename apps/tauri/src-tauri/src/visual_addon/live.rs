use super::settings::WORD_COUNT;
use std::path::Path;

#[derive(Clone, Copy)]
pub(super) struct Expected {
    generation: u32,
    pid: u32,
    birth: u64,
}

#[derive(Default)]
pub(super) enum LatestPublish {
    #[default]
    None,
    SavedOnly,
    Published(Expected),
}

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    Idle,
    SavedOnly,
    Pending,
    Acknowledged,
}

impl LatestPublish {
    pub(super) fn record(&mut self, expected: Option<Expected>) {
        *self = expected.map_or(Self::SavedOnly, Self::Published);
    }

    pub(super) fn status(&self, acknowledged: impl FnOnce(Expected) -> bool) -> Status {
        match *self {
            Self::None => Status::Idle,
            Self::SavedOnly => Status::SavedOnly,
            Self::Published(expected) if acknowledged(expected) => Status::Acknowledged,
            Self::Published(_) => Status::Pending,
        }
    }
}

#[cfg(any(windows, test))]
pub(super) fn finish_enumeration(ids: Vec<u32>, error: u32) -> Result<Vec<u32>, String> {
    // ERROR_NO_MORE_FILES is the sole documented normal end, including an empty snapshot.
    #[cfg(windows)]
    use windows_sys::Win32::Foundation::ERROR_NO_MORE_FILES;
    #[cfg(not(windows))]
    const ERROR_NO_MORE_FILES: u32 = 18;
    if error == ERROR_NO_MORE_FILES {
        Ok(ids)
    } else {
        Err(super::invalid("VISUAL_GAME_STATE_UNKNOWN"))
    }
}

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
        Foundation::{
            CloseHandle, GetLastError, FILETIME, HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED,
            WAIT_OBJECT_0,
        },
        System::{
            Memory::{
                CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
                MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
            },
            Threading::{
                CreateMutexW, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
                ReleaseMutex, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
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

    // The host's windows-sys feature set omits Diagnostics::ToolHelp.
    // Keep the SDK PROCESSENTRY32W layout local to this read-only probe.
    #[repr(C)]
    struct ProcessEntry {
        size: u32,
        usage: u32,
        pid: u32,
        heap_id: usize,
        module_id: u32,
        threads: u32,
        parent_pid: u32,
        base_priority: i32,
        flags: u32,
        image: [u16; 260],
    }

    const _: () = {
        assert!(
            size_of::<ProcessEntry>()
                == if cfg!(target_pointer_width = "64") {
                    568
                } else {
                    556
                }
        );
    };

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> HANDLE;
        fn Process32FirstW(snapshot: HANDLE, entry: *mut ProcessEntry) -> i32;
        fn Process32NextW(snapshot: HANDLE, entry: *mut ProcessEntry) -> i32;
    }

    pub(in super::super) fn process_ids() -> Result<Vec<u32>, String> {
        const TH32CS_SNAPPROCESS: u32 = 2;
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(super::super::invalid("VISUAL_GAME_STATE_UNKNOWN"));
        }
        let snapshot = Handle(snapshot);
        let mut ids = Vec::new();
        // Only dwSize is an input. All remaining fields are integer outputs.
        let mut entry: ProcessEntry = unsafe { std::mem::zeroed() };
        entry.size = size_of::<ProcessEntry>() as u32;
        let mut ok = unsafe { Process32FirstW(snapshot.0, &mut entry) };
        while ok != 0 {
            let end = entry
                .image
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(entry.image.len());
            if String::from_utf16_lossy(&entry.image[..end])
                .eq_ignore_ascii_case(nioh3_runtime::GAME_IMAGE_NAME)
            {
                ids.push(entry.pid);
            }
            ok = unsafe { Process32NextW(snapshot.0, &mut entry) };
        }
        // Read before closing the snapshot or making any other Win32 call.
        let terminal = unsafe { GetLastError() };
        finish_enumeration(ids, terminal)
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
        let [mut birth, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
        let ok =
            unsafe { GetProcessTimes(handle.0, &mut birth, &mut exit, &mut kernel, &mut user) };
        (ok != 0).then_some((
            *pid,
            u64::from(birth.dwHighDateTime) << 32 | u64::from(birth.dwLowDateTime),
        ))
    }

    fn shared() -> &'static Mutex<Option<Mapping>> {
        static MAPPING: OnceLock<Mutex<Option<Mapping>>> = OnceLock::new();
        MAPPING.get_or_init(|| Mutex::new(None))
    }

    pub(in super::super) fn publish(
        executable: &Path,
        pids: &[u32],
        words: &[u32; WORD_COUNT],
    ) -> Option<Expected> {
        let (pid, birth) = instance(executable, pids)?;
        let mut mapping = shared().lock().ok()?;
        if mapping.is_none() {
            *mapping = Mapping::open(NAME);
        }
        let mapping = mapping.as_ref()?;
        write_with_mutex(mapping, WRITER, 250, pid, birth, words)
    }

    fn write_with_mutex(
        mapping: &Mapping,
        writer_name: &str,
        timeout_ms: u32,
        pid: u32,
        birth: u64,
        words: &[u32; WORD_COUNT],
    ) -> Option<Expected> {
        let writer = unsafe { CreateMutexW(std::ptr::null(), 0, wide(writer_name).as_ptr()) };
        if writer.is_null() {
            return None;
        }
        let writer = Handle(writer);
        if !matches!(
            unsafe { WaitForSingleObject(writer.0, timeout_ms) },
            WAIT_OBJECT_0 | WAIT_ABANDONED
        ) {
            return None;
        }
        let generation = mapping.write(pid, birth, words);
        unsafe { ReleaseMutex(writer.0) };
        Some(Expected {
            generation,
            pid,
            birth,
        })
    }

    pub(in super::super) fn acknowledged(
        executable: &Path,
        pids: &[u32],
        expected: Expected,
    ) -> bool {
        if instance(executable, pids) != Some((expected.pid, expected.birth)) {
            return false;
        }
        let Ok(mapping) = shared().lock() else {
            return false;
        };
        let Some(mapping) = mapping.as_ref() else {
            return false;
        };
        block_acknowledged(mapping.block(), expected)
    }

    fn block_acknowledged(block: &Block, expected: Expected) -> bool {
        let sequence = block.sequence.load(SeqCst);
        sequence != 0
            && sequence & 1 == 0
            // Serial number comparison across the 32-bit sequence wrap.
            && sequence.wrapping_sub(expected.generation) < (1 << 31)
            && block.version.load(SeqCst) == super::super::settings::VERSION
            && block.pid.load(SeqCst) == expected.pid
            && block.start_low.load(SeqCst) == expected.birth as u32
            && block.start_high.load(SeqCst) == (expected.birth >> 32) as u32
            && block.acknowledged.load(SeqCst) == sequence
            && block.sequence.load(SeqCst) == sequence
    }

    #[test]
    fn writer_timeout_after_previous_ack_keeps_latest_settings_saved_only() {
        let name = format!("{NAME}.test.{}", uuid::Uuid::new_v4());
        let writer_name = format!("{name}.writer");
        let mapping = Mapping::open(&name).unwrap();
        let mut latest = LatestPublish::default();
        let a = write_with_mutex(&mapping, &writer_name, 0, 42, 123, &[1; WORD_COUNT]).unwrap();
        latest.record(Some(a));
        let block = mapping.block();
        block.acknowledged.store(a.generation, SeqCst);
        let status =
            |latest: &LatestPublish| latest.status(|expected| block_acknowledged(block, expected));
        assert_eq!(status(&latest), Status::Acknowledged);

        let writer = unsafe { CreateMutexW(std::ptr::null(), 1, wide(&writer_name).as_ptr()) };
        assert!(!writer.is_null());
        let writer = Handle(writer);
        let failed = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let sender = Mapping::open(&name).unwrap();
                    write_with_mutex(&sender, &writer_name, 0, 42, 123, &[2; WORD_COUNT])
                })
                .join()
                .unwrap()
        });
        unsafe { ReleaseMutex(writer.0) };
        assert!(failed.is_none());
        latest.record(failed);
        assert_eq!(status(&latest), Status::SavedOnly);
        assert!(block_acknowledged(block, a));

        let c = write_with_mutex(&mapping, &writer_name, 0, 42, 123, &[3; WORD_COUNT]).unwrap();
        latest.record(Some(c));
        assert_eq!(status(&latest), Status::Pending);
        block.acknowledged.store(c.generation, SeqCst);
        assert_eq!(status(&latest), Status::Acknowledged);
        assert!(!block_acknowledged(
            block,
            Expected {
                generation: c.generation + 2,
                ..c
            }
        ));
        assert!(!block_acknowledged(block, Expected { birth: 456, ..c }));
        assert!(block_acknowledged(block, a));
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
pub(super) use windows::{acknowledged, process_ids, publish};
#[cfg(not(windows))]
pub(super) fn publish(_: &Path, _: &[u32], _: &[u32; WORD_COUNT]) -> Option<Expected> {
    None
}
#[cfg(not(windows))]
pub(super) fn acknowledged(_: &Path, _: &[u32], _: Expected) -> bool {
    false
}
