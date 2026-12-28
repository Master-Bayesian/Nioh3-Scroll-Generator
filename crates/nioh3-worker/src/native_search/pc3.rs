//! Independent, process-lifetime PC3 ABI v3 bindings.
use super::PivotMatch;
use std::{
    mem::{offset_of, size_of},
    path::Path,
};

const ABI: u32 = 3;
const CALAMITY_PATH_REVEAL: u32 = 1 << 4;
const FULL_PROJECTION: u32 = 1 << 5;
#[cfg(windows)]
const CUDA_PC3_SHA256: &str = "277db435023d37cd1bdedd6ce33fdeee267fd1474e4f544e5e1c48c9b48738fb";
pub const WINDOW_TRIALS: u64 = 262_144;
/// Keep each synchronized D3D readback within the original PC3 trial budget.
/// The native helper also bounds direct ABI callers and explicit seed lists.
pub const DIRECTCOMPUTE_TRIALS: u64 = 16_384;
const EVALUATION_FAULT: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Cuda = 1,
    DirectCompute = 2,
}

impl Backend {
    pub fn window_trials(self) -> u64 {
        match self {
            Self::Cuda => WINDOW_TRIALS,
            Self::DirectCompute => DIRECTCOMPUTE_TRIALS,
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct Caps {
    struct_bytes: u32,
    backend: u32,
    revision_bits: u32,
    feature_bits: u32,
    max_enemy_rows: u32,
    max_rule_rows: u32,
    max_window_trials: u32,
    reserved: u32,
}

#[repr(C)]
struct Window {
    struct_bytes: u32,
    vendor: u32,
    start: u64,
    stop: u64,
    capacity: u32,
    reserved: u32,
}

#[repr(C)]
#[derive(Clone, Default)]
struct Hit {
    seed: u32,
    offset: u32,
}

#[repr(C)]
#[derive(Debug, Default)]
pub struct PageInfo {
    struct_bytes: u32,
    backend: u32,
    native_stage: u32,
    native_code: u32,
    pub total_hits: u64,
    pub scanned_trials: u64,
    pub natural_count: u64,
    grace_attempt_terrain_count: u64,
    effect_count: u64,
    enemy_rule_count: u64,
    occurrence_count: u64,
    fault_flat_plus_one: u64,
}

const _: () = {
    assert!(size_of::<Caps>() == 32);
    assert!(size_of::<Window>() == 32 && offset_of!(Window, start) == 8);
    assert!(size_of::<Hit>() == 8);
    assert!(size_of::<PageInfo>() == 80 && offset_of!(PageInfo, fault_flat_plus_one) == 72);
};

type Collect = unsafe extern "C" fn(*const u32, u32, *const Window, *mut Hit, *mut PageInfo) -> u32;
type Filter =
    unsafe extern "C" fn(*const u32, u32, u32, *const u32, u32, *mut u32, *mut PageInfo) -> u32;

pub struct Device {
    backend: Backend,
    feature_bits: u32,
    vendor: u32,
    collect: Collect,
    filter: Filter,
    #[cfg(test)]
    collect_override: Option<CollectOverride>,
}

#[cfg(test)]
type CollectOverride = Box<dyn Fn(u64, u64) -> Option<(u32, u32, u64)> + Send + Sync>;

pub enum Page {
    Complete(Vec<PivotMatch>, PageInfo),
    Overflow(PageInfo),
}

#[derive(Debug)]
pub struct DispatchError {
    pub message: String,
    pub evaluation_fault: Option<Box<EvaluationFault>>,
}

#[derive(Debug)]
pub struct EvaluationFault {
    pub trial: Option<u64>,
    info: PageInfo,
}

impl EvaluationFault {
    pub fn native_receipt(&self) -> serde_json::Value {
        let info = &self.info;
        serde_json::json!({
            "status": EVALUATION_FAULT,
            "reported_backend": info.backend,
            "native_stage": info.native_stage,
            "native_code": info.native_code,
            "fault_flat_plus_one": info.fault_flat_plus_one,
            "scanned_trials": info.scanned_trials,
            "total_hits": info.total_hits,
            "natural_count": info.natural_count,
            "grace_attempt_terrain_count": info.grace_attempt_terrain_count,
            "effect_count": info.effect_count,
            "enemy_rule_count": info.enemy_rule_count,
            "occurrence_count": info.occurrence_count,
        })
    }
}

impl Device {
    pub fn supports_calamity_path_reveal(&self) -> bool {
        self.feature_bits & CALAMITY_PATH_REVEAL != 0
    }

    pub fn supports_full_projection(&self) -> bool {
        self.feature_bits & FULL_PROJECTION != 0
    }

    pub fn load(root: &Path, cuda_override: Option<&Path>, backend: Backend) -> Option<Self> {
        let path = match backend {
            Backend::Cuda => crate::capabilities::seed_accelerator_path(root, cuda_override),
            Backend::DirectCompute => crate::capabilities::effect_preimage_path(root, None),
        };
        Self::open(&path, backend)
    }

    #[cfg(windows)]
    fn open(path: &Path, backend: Backend) -> Option<Self> {
        use std::{ffi::c_void, os::windows::ffi::OsStrExt};
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LoadLibraryW(path: *const u16) -> *mut c_void;
            fn GetProcAddress(handle: *mut c_void, name: *const u8) -> *mut c_void;
        }
        let path = path.canonicalize().ok()?;
        use sha2::{Digest, Sha256};
        let digest = match backend {
            Backend::Cuda => CUDA_PC3_SHA256,
            Backend::DirectCompute => crate::preimage::PREIMAGE_SHA256,
        };
        if format!("{:x}", Sha256::digest(std::fs::read(&path).ok()?)) != digest {
            return None;
        }
        let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        // The native device and its entry points are process-lifetime resources.
        let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
        if handle.is_null() {
            return None;
        }
        let symbol = |name: &str| {
            let suffix = if backend == Backend::DirectCompute {
                "_d3d11"
            } else {
                ""
            };
            let name = std::ffi::CString::new(format!("pc3_seed_search_{name}{suffix}")).ok()?;
            let address = unsafe { GetProcAddress(handle, name.as_ptr().cast()) };
            (!address.is_null()).then_some(address)
        };
        // SAFETY: all names and signatures are fixed by native_pc3_search_abi.h.
        unsafe {
            let version: unsafe extern "C" fn() -> u32 =
                std::mem::transmute(symbol("abi_version")?);
            if version() != ABI {
                return None;
            }
            let probe: unsafe extern "C" fn(u32, *mut Caps) -> u32 =
                std::mem::transmute(symbol("probe")?);
            let collect: Collect = std::mem::transmute(symbol("collect")?);
            let filter: Filter = std::mem::transmute(symbol("filter")?);
            let vendor = if backend == Backend::DirectCompute {
                crate::preimage::configured_vendor_id()
            } else {
                0
            };
            let mut caps = Caps {
                struct_bytes: size_of::<Caps>() as u32,
                ..Caps::default()
            };
            if probe(vendor, &mut caps) != 0
                || caps.struct_bytes != size_of::<Caps>() as u32
                || caps.backend != backend as u32
                || caps.revision_bits & 3 != 3
                || caps.feature_bits & 15 != 15
                || caps.max_enemy_rows < 4096
                || caps.max_rule_rows < 1024
                || u64::from(caps.max_window_trials) < WINDOW_TRIALS
                || caps.reserved != 0
            {
                return None;
            }
            Some(Self {
                backend,
                feature_bits: caps.feature_bits,
                vendor,
                collect,
                filter,
                #[cfg(test)]
                collect_override: None,
            })
        }
    }

    #[cfg(not(windows))]
    fn open(_: &Path, _: Backend) -> Option<Self> {
        let _ = ABI;
        None
    }

    pub fn backend(&self) -> Backend {
        self.backend
    }

    pub fn requested_vendor(&self) -> u32 {
        self.vendor
    }

    #[cfg(test)]
    pub fn override_requested_vendor(&mut self, vendor: u32) {
        self.vendor = vendor;
    }

    #[cfg(test)]
    pub fn override_collect(&mut self, inject: CollectOverride) {
        self.collect_override = Some(inject);
    }

    pub fn collect(
        &self,
        plan: &[u32],
        start: u64,
        stop: u64,
        capacity: u32,
    ) -> Result<Page, DispatchError> {
        let window = Window {
            struct_bytes: size_of::<Window>() as u32,
            vendor: self.vendor,
            start,
            stop,
            capacity,
            reserved: 0,
        };
        let mut hits = vec![Hit::default(); capacity as usize];
        let mut info = PageInfo {
            struct_bytes: size_of::<PageInfo>() as u32,
            ..PageInfo::default()
        };
        let dispatch = |info: &mut PageInfo, hits: &mut Vec<Hit>| {
            // SAFETY: buffers live across the synchronous call and match the ABI lengths.
            unsafe {
                (self.collect)(
                    plan.as_ptr(),
                    plan.len() as u32,
                    &window,
                    hits.as_mut_ptr(),
                    info,
                )
            }
        };
        #[cfg(not(test))]
        let status = dispatch(&mut info, &mut hits);
        #[cfg(test)]
        let status = match self
            .collect_override
            .as_ref()
            .and_then(|inject| inject(start, stop))
        {
            Some((status, backend, fault_flat_plus_one)) => {
                info.backend = backend;
                info.scanned_trials = stop - start;
                info.fault_flat_plus_one = fault_flat_plus_one;
                status
            }
            None => dispatch(&mut info, &mut hits),
        };
        if status > 1
            || info.backend != self.backend as u32
            || info.scanned_trials != stop - start
            || info.total_hits > info.scanned_trials
            || info.fault_flat_plus_one != 0
            || (status == 1) != (info.total_hits > u64::from(capacity))
        {
            let message = format!("PC3 {:?} collect status {status}: {info:?}", self.backend);
            let evaluation_fault = (status == EVALUATION_FAULT).then(|| {
                let trial = (info.backend == self.backend as u32
                    && info.fault_flat_plus_one > start
                    && info.fault_flat_plus_one <= stop)
                    .then_some(info.fault_flat_plus_one);
                Box::new(EvaluationFault { trial, info })
            });
            return Err(DispatchError {
                message,
                evaluation_fault,
            });
        }
        if status == 1 {
            return Ok(Page::Overflow(info));
        }
        hits.truncate(info.total_hits as usize);
        hits.sort_unstable_by_key(|hit| hit.offset);
        if hits
            .last()
            .is_some_and(|hit| u64::from(hit.offset) >= stop - start)
            || hits.windows(2).any(|pair| pair[0].offset == pair[1].offset)
        {
            return Err(DispatchError {
                message: "PC3 hit offsets exceed the decided window or repeat".into(),
                evaluation_fault: None,
            });
        }
        Ok(Page::Complete(
            hits.into_iter()
                .map(|hit| PivotMatch {
                    seed: hit.seed,
                    trial: start + u64::from(hit.offset) + 1,
                })
                .collect(),
            info,
        ))
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn filter(&self, plan: &[u32], seeds: &[u32]) -> Result<Vec<u32>, String> {
        let mut outcomes = vec![u32::MAX; seeds.len()];
        let mut info = PageInfo {
            struct_bytes: size_of::<PageInfo>() as u32,
            ..PageInfo::default()
        };
        // SAFETY: all buffers are owned by the caller for the entire synchronous call.
        let status = unsafe {
            (self.filter)(
                plan.as_ptr(),
                plan.len() as u32,
                self.vendor,
                seeds.as_ptr(),
                seeds.len() as u32,
                outcomes.as_mut_ptr(),
                &mut info,
            )
        };
        if status != 0
            || info.backend != self.backend as u32
            || info.scanned_trials != seeds.len() as u64
            || outcomes.iter().any(|&v| v > 1)
        {
            return Err(format!(
                "PC3 {:?} filter status {status}: {info:?}",
                self.backend
            ));
        }
        Ok(outcomes)
    }
}
