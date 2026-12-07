//! Opaque C ABI: Eigen objects never cross backend boundaries.
use serde::{Deserialize, Serialize};
use std::{
    ffi::{c_void, CString},
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering},
        Mutex, OnceLock,
    },
};
use stempilot_core::Result;
type Callback = extern "C" fn(f32, *mut c_void) -> i32;
type Open = unsafe extern "C" fn(*const std::ffi::c_char) -> *mut c_void;
type Close = unsafe extern "C" fn(*mut c_void);
type CloneWorker = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type Segment =
    unsafe extern "C" fn(*mut c_void, *const f32, i32, *mut f32, Callback, *mut c_void) -> i32;
extern "C" {
    fn stempilot_demucs_open(p: *const std::ffi::c_char) -> *mut c_void;
    fn stempilot_demucs_close(p: *mut c_void);
    fn stempilot_demucs_clone(p: *mut c_void) -> *mut c_void;
    fn stempilot_demucs_segment(
        p: *mut c_void,
        i: *const f32,
        n: i32,
        o: *mut f32,
        cb: Callback,
        c: *mut c_void,
    ) -> i32;
}
#[cfg(target_arch = "x86_64")]
extern "C" {
    fn stempilot_avx2_open(p: *const std::ffi::c_char) -> *mut c_void;
    fn stempilot_avx2_close(p: *mut c_void);
    fn stempilot_avx2_clone(p: *mut c_void) -> *mut c_void;
    fn stempilot_avx2_segment(
        p: *mut c_void,
        i: *const f32,
        n: i32,
        o: *mut f32,
        cb: Callback,
        c: *mut c_void,
    ) -> i32;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum KernelChoice {
    #[default]
    Auto,
    Portable,
    Avx2,
}
#[derive(Clone, Copy)]
struct Api {
    open: Open,
    close: Close,
    clone_worker: CloneWorker,
    segment: Segment,
}
pub fn resolve(choice: KernelChoice) -> Result<KernelChoice> {
    resolve_features(choice, &crate::hardware::cpu_features())
}
fn resolve_features(
    choice: KernelChoice,
    f: &crate::hardware::CpuFeatures,
) -> Result<KernelChoice> {
    match choice {
        KernelChoice::Portable => Ok(KernelChoice::Portable),
        KernelChoice::Avx2 if !(f.avx2 && f.fma) => {
            Err("AVX2/FMA indisponível nesta CPU; use Auto ou Portable".into())
        }
        KernelChoice::Avx2 => Ok(KernelChoice::Avx2),
        KernelChoice::Auto => Ok(if f.avx2 && f.fma {
            KernelChoice::Avx2
        } else {
            KernelChoice::Portable
        }),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsupported_simd_uses_portable_and_never_executes_avx() {
        let mut f = crate::hardware::CpuFeatures::default();
        assert_eq!(
            resolve_features(KernelChoice::Auto, &f).unwrap(),
            KernelChoice::Portable
        );
        assert!(resolve_features(KernelChoice::Avx2, &f).is_err());
        f.avx2 = true;
        assert!(resolve_features(KernelChoice::Avx2, &f).is_err());
        f.fma = true;
        assert_eq!(
            resolve_features(KernelChoice::Auto, &f).unwrap(),
            KernelChoice::Avx2
        );
    }
}
pub fn name(choice: KernelChoice) -> &'static str {
    if choice == KernelChoice::Avx2 {
        "CPU · Eigen AVX2/FMA"
    } else {
        "CPU · Eigen portable"
    }
}
fn api(choice: KernelChoice) -> Result<Api> {
    let choice = resolve(choice)?;
    #[cfg(target_arch = "x86_64")]
    if choice == KernelChoice::Avx2 {
        return Ok(Api {
            open: stempilot_avx2_open,
            close: stempilot_avx2_close,
            clone_worker: stempilot_avx2_clone,
            segment: stempilot_avx2_segment,
        });
    }
    Ok(Api {
        open: stempilot_demucs_open,
        close: stempilot_demucs_close,
        clone_worker: stempilot_demucs_clone,
        segment: stempilot_demucs_segment,
    })
}
pub(crate) struct Engine {
    ptr: *mut c_void,
    api: Api,
}
// A worker owns its mutable workspace. Model weights are shared_ptr<const Model>.
// No pointer is dereferenced by two workers, or across SIMD backends.
unsafe impl Send for Engine {}
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { (self.api.close)(self.ptr) }
    }
}
impl Engine {
    fn open(path: &Path, choice: KernelChoice) -> Result<Self> {
        let api = api(choice)?;
        let path =
            CString::new(path.to_string_lossy().as_bytes()).map_err(|_| "Caminho inválido")?;
        let ptr = unsafe { (api.open)(path.as_ptr()) };
        if ptr.is_null() {
            return Err("Não foi possível carregar o modelo; verifique memória disponível".into());
        }
        Ok(Self { ptr, api })
    }
    fn fork(&self) -> Result<Self> {
        let ptr = unsafe { (self.api.clone_worker)(self.ptr) };
        if ptr.is_null() {
            Err("Memória insuficiente para outro worker".into())
        } else {
            Ok(Self { ptr, api: self.api })
        }
    }
    pub(crate) fn infer(
        &mut self,
        input: &[f32],
        output: &mut [f32],
        cancel: &AtomicBool,
        progress: &AtomicU32,
    ) -> Result<()> {
        let n = input.len() / 2;
        if n == 0 || n > crate::SEGMENT || input.len() != n * 2 || output.len() != n * 8 {
            return Err("Dimensão de segmento inválida".into());
        }
        let mut context = Context { cancel, progress };
        let code = unsafe {
            (self.api.segment)(
                self.ptr,
                input.as_ptr(),
                n as i32,
                output.as_mut_ptr(),
                callback,
                (&mut context as *mut Context<'_>).cast(),
            )
        };
        match code {
            0 => Ok(()),
            1 => Err("Separação cancelada".into()),
            2 => Err("Memória insuficiente na inferência".into()),
            _ => Err("O motor não produziu áudio válido".into()),
        }
    }
}
struct Context<'a> {
    cancel: &'a AtomicBool,
    progress: &'a AtomicU32,
}
extern "C" fn callback(value: f32, ptr: *mut c_void) -> i32 {
    let c = unsafe { &*(ptr as *const Context<'_>) };
    c.progress
        .store(value.clamp(0., 1.).to_bits(), Ordering::Relaxed);
    c.cancel.load(Ordering::Relaxed) as i32
}
pub(crate) struct Pool {
    pub engines: Vec<Engine>,
    pub key: String,
}
static POOL: OnceLock<Mutex<Option<Pool>>> = OnceLock::new();
static STATE: AtomicU8 = AtomicU8::new(0);
pub fn lifecycle() -> &'static str {
    match STATE.load(Ordering::Relaxed) {
        1 => "loading",
        2 => "ready",
        3 => "processing",
        _ => "unloaded",
    }
}
pub fn unload() -> Result<()> {
    let mut p = POOL
        .get_or_init(|| Mutex::new(None))
        .try_lock()
        .map_err(|_| "Motor em uso")?;
    *p = None;
    STATE.store(0, Ordering::Relaxed);
    Ok(())
}
pub(crate) fn with_pool<T>(
    path: &Path,
    choice: KernelChoice,
    workers: usize,
    run: impl FnOnce(&mut Pool, bool, f64) -> Result<T>,
) -> Result<T> {
    let mut guard = POOL
        .get_or_init(|| Mutex::new(None))
        .try_lock()
        .map_err(|_| "Motor de separação já está em uso")?;
    let start = std::time::Instant::now();
    let resolved = resolve(choice)?;
    let key = format!("{}:{resolved:?}", crate::MODEL_SHA256);
    let warm = guard.as_ref().is_some_and(|p| p.key == key);
    if !warm {
        *guard = None;
        STATE.store(1, Ordering::Relaxed);
        match Engine::open(path, resolved) {
            Ok(e) => {
                *guard = Some(Pool {
                    engines: vec![e],
                    key,
                })
            }
            Err(e) => {
                STATE.store(0, Ordering::Relaxed);
                return Err(e);
            }
        }
    }
    let p = guard.as_mut().unwrap();
    while p.engines.len() < workers {
        match p.engines[0].fork() {
            Ok(e) => p.engines.push(e),
            Err(e) => {
                STATE.store(2, Ordering::Relaxed);
                return Err(e);
            }
        }
    }
    p.engines.truncate(workers);
    STATE.store(3, Ordering::Relaxed);
    let result = run(p, warm, start.elapsed().as_secs_f64() * 1000.);
    // Keep one warm workspace + immutable model, release inactive parallel buffers.
    p.engines.truncate(1);
    if crate::hardware::detect()
        .memory_available_mb
        .is_some_and(|m| m < 1024)
    {
        *guard = None;
        STATE.store(0, Ordering::Relaxed);
    } else {
        STATE.store(2, Ordering::Relaxed);
    }
    result
}
