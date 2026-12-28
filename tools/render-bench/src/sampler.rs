//! A suspend-and-unwind sampling profiler for one thread (x64 Windows).
//!
//! While the target is suspended nothing here allocates: it may hold the heap
//! lock. Frames go into a fixed array and are pushed after `ResumeThread`.

use std::collections::{HashMap, HashSet};
use std::os::windows::ffi::OsStrExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext, RtlLookupFunctionEntry, RtlVirtualUnwind,
    SYMBOL_INFO, SymAddrIncludeInlineTrace, SymFromAddr, SymFromInlineContext, SymInitialize,
    SymQueryInlineTrace, SymSetOptions,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread,
    THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
};

const MAX_FRAMES: usize = 160;

pub struct Sampler {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<Vec<Vec<u64>>>,
}

struct SendHandle(HANDLE);
unsafe impl Send for SendHandle {}

impl Sampler {
    pub fn start() -> Self {
        let tid = unsafe { GetCurrentThreadId() };
        let h = unsafe {
            OpenThread(
                THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
                0,
                tid,
            )
        };
        assert!(!h.is_null(), "OpenThread failed");
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let th = SendHandle(h);
        let handle = std::thread::spawn(move || {
            let th = th;
            let mut out = Vec::with_capacity(1 << 16);
            let mut frames = [0u64; MAX_FRAMES];
            while !s2.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_micros(500));
                let n = unsafe { capture(th.0, &mut frames) };
                if n > 0 {
                    out.push(frames[..n].to_vec());
                }
            }
            unsafe { CloseHandle(th.0) };
            out
        });
        Self { stop, handle }
    }

    pub fn finish_and_report(self) {
        self.stop.store(true, Ordering::Relaxed);
        let samples = self.handle.join().expect("sampler");
        report(&samples);
    }
}

#[repr(C, align(16))]
struct AlignedCtx(CONTEXT);

unsafe fn capture(h: HANDLE, frames: &mut [u64; MAX_FRAMES]) -> usize {
    unsafe {
        if SuspendThread(h) == u32::MAX {
            return 0;
        }
        let mut c: AlignedCtx = std::mem::zeroed();
        c.0.ContextFlags = CONTEXT_FULL_AMD64;
        let mut n = 0;
        if GetThreadContext(h, &mut c.0) != 0 {
            let ctx = &mut c.0;
            while n < MAX_FRAMES && ctx.Rip != 0 {
                frames[n] = ctx.Rip;
                n += 1;
                let mut base = 0u64;
                let f = RtlLookupFunctionEntry(ctx.Rip, &mut base, std::ptr::null_mut());
                if f.is_null() {
                    if ctx.Rsp == 0 {
                        break;
                    }
                    ctx.Rip = *(ctx.Rsp as *const u64);
                    ctx.Rsp += 8;
                } else {
                    let mut hd = std::ptr::null_mut();
                    let mut ef = 0u64;
                    RtlVirtualUnwind(
                        0,
                        base,
                        ctx.Rip,
                        f,
                        ctx,
                        &mut hd,
                        &mut ef,
                        std::ptr::null_mut(),
                    );
                }
            }
        }
        ResumeThread(h);
        n
    }
}

/// Expanded names for one address, innermost (inlined) first.
fn names_at(proc_: HANDLE, addr: u64, cache: &mut HashMap<u64, Vec<String>>) -> Vec<String> {
    if let Some(v) = cache.get(&addr) {
        return v.clone();
    }
    let mut v = Vec::new();
    unsafe {
        let mut buf = vec![0u8; std::mem::size_of::<SYMBOL_INFO>() + 1024];
        let sym = buf.as_mut_ptr().cast::<SYMBOL_INFO>();
        let reset = |sym: *mut SYMBOL_INFO| {
            (*sym).SizeOfStruct = std::mem::size_of::<SYMBOL_INFO>() as u32;
            (*sym).MaxNameLen = 1000;
        };
        let name = |sym: *const SYMBOL_INFO| {
            let p = (*sym).Name.as_ptr().cast::<u8>();
            let len = ((*sym).NameLen as usize).min(1000);
            String::from_utf8_lossy(std::slice::from_raw_parts(p, len)).into_owned()
        };
        let n_inline = SymAddrIncludeInlineTrace(proc_, addr);
        let (mut ctx, mut idx) = (0u32, 0u32);
        if n_inline > 0 && SymQueryInlineTrace(proc_, addr, 0, addr, addr, &mut ctx, &mut idx) != 0
        {
            for i in 0..n_inline {
                reset(sym);
                let mut d = 0u64;
                if SymFromInlineContext(proc_, addr, ctx + i, &mut d, sym) != 0 {
                    v.push(name(sym));
                }
            }
        }
        reset(sym);
        let mut d = 0u64;
        if SymFromAddr(proc_, addr, &mut d, sym) != 0 {
            v.push(name(sym));
        } else {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| eprintln!("SymFromAddr failed: {}", std::io::Error::last_os_error()));
            v.push(format!("?{addr:x}"));
        }
    }
    cache.insert(addr, v.clone());
    v
}

fn report(samples: &[Vec<u64>]) {
    let proc_ = unsafe { GetCurrentProcess() };
    unsafe {
        SymSetOptions(0x2 | 0x10 | 0x4); // UNDNAME | LOAD_LINES | DEFERRED_LOADS
        let ok = SymInitialize(proc_, std::ptr::null(), 1);
        if ok == 0 {
            eprintln!("SymInitialize failed: {}", std::io::Error::last_os_error());
        }
        let base =
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) as u64;
        let exe: Vec<u16> = std::env::current_exe()
            .expect("exe")
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        let pdb_dir: Vec<u8> = std::env::current_exe()
            .expect("exe")
            .parent()
            .expect("dir")
            .to_string_lossy()
            .bytes()
            .chain([0])
            .collect();
        windows_sys::Win32::System::Diagnostics::Debug::SymSetSearchPath(proc_, pdb_dir.as_ptr());
        let r = windows_sys::Win32::System::Diagnostics::Debug::SymLoadModuleExW(
            proc_,
            std::ptr::null_mut(),
            exe.as_ptr(),
            std::ptr::null(),
            base,
            0,
            std::ptr::null(),
            0,
        );
        if r == 0 {
            eprintln!("SymLoadModuleExW: {}", std::io::Error::last_os_error());
        }
    }
    let mut cache = HashMap::new();
    let mut self_c: HashMap<String, usize> = HashMap::new();
    let mut incl: HashMap<String, usize> = HashMap::new();
    for s in samples {
        let mut seen = HashSet::new();
        for (i, &a) in s.iter().enumerate() {
            let addr = if i == 0 { a } else { a - 1 };
            let names = names_at(proc_, addr, &mut cache);
            if i == 0 {
                *self_c.entry(names[0].clone()).or_default() += 1;
            }
            for n in names {
                if seen.insert(n.clone()) {
                    *incl.entry(n).or_default() += 1;
                }
            }
        }
    }
    let total = samples.len().max(1) as f64;
    let show = |title: &str, m: &HashMap<String, usize>, k: usize| {
        let mut v: Vec<_> = m.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        println!("--- {title} ({} samples)", samples.len());
        for (name, c) in v.into_iter().take(k) {
            let short: String = name.chars().take(150).collect();
            println!("{:6.2}%  {short}", *c as f64 * 100.0 / total);
        }
    };
    show("self", &self_c, 45);
    show("inclusive", &incl, 110);
}
