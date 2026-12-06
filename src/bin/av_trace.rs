//! Test-process diagnostics, never part of a build the player gets (compiled only
//! for Windows test builds of the game binary). Set `OPENMT_AV_TRACE=1` in the
//! environment of the test run: on an access violation it prints, to stderr, the
//! name of the faulting thread (a test thread is named after its test), the
//! faulting address with the module and offset it falls in, and a backtrace;
//! then the process dies as before. Without the variable nothing is installed.
use std::ffi::c_void;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

#[repr(C)]
struct ExceptionRecord {
    code: u32,
    flags: u32,
    record: *const ExceptionRecord,
    address: *const c_void,
    parameters: u32,
    information: [usize; 15],
}
#[repr(C)]
struct ExceptionPointers {
    record: *const ExceptionRecord,
    context: *mut c_void,
}
unsafe extern "system" {
    fn AddVectoredExceptionHandler(
        first: u32,
        handler: unsafe extern "system" fn(*mut ExceptionPointers) -> i32,
    ) -> *mut c_void;
    fn GetModuleHandleExW(flags: u32, address: *const c_void, module: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
}

static SEEN: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn handler(pointers: *mut ExceptionPointers) -> i32 {
    let record = unsafe { &*(*pointers).record };
    if record.code != 0xC000_0005 || SEEN.swap(true, Ordering::SeqCst) {
        return 0;
    }
    let mut module = std::ptr::null_mut();
    let mut path = [0u16; 512];
    let mut name = String::from("?");
    // FROM_ADDRESS | UNCHANGED_REFCOUNT
    if unsafe { GetModuleHandleExW(4 | 2, record.address, &mut module) } != 0 {
        let length = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), 512) } as usize;
        name = String::from_utf16_lossy(&path[..length]);
    }
    let thread = std::thread::current();
    let mut out = std::io::stderr().lock();
    let _ = writeln!(
        out,
        "AV-TRACE thread={:?} address={:p} module={} base={:p} offset={:#x} kind={} target={:#x}",
        thread.name(),
        record.address,
        name,
        module,
        record.address as usize - module as usize,
        record.information[0],
        record.information[1]
    );
    let _ = writeln!(
        out,
        "AV-TRACE backtrace:\n{}",
        std::backtrace::Backtrace::force_capture()
    );
    let _ = out.flush();
    0
}

extern "C" fn install() {
    // Always on in this copy (no workflow change needed); the original only
    // installs the handler when OPENMT_AV_TRACE is set.
    unsafe { AddVectoredExceptionHandler(1, handler) };
}

#[used]
#[unsafe(link_section = ".CRT$XCU")]
static INSTALL: extern "C" fn() = install;
