/// Keep this guard alive until every device, queue and GPU resource in a test
/// has dropped. The Linux Vulkan loader can crash in debug object naming when
/// independent instances enumerate adapters or create devices concurrently.
/// CPU tests and other platforms can still run in parallel.
#[must_use = "keep the guard until all GPU resources have dropped"]
pub(crate) struct Guard {
    _lock: Option<std::sync::MutexGuard<'static, ()>>,
}

pub(crate) fn guard() -> Guard {
    #[cfg(target_os = "linux")]
    let lock = {
        static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());
        Some(GPU.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    };
    #[cfg(not(target_os = "linux"))]
    let lock = None;
    Guard { _lock: lock }
}
