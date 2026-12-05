//! The initiating gate executable's effective arithmetic settings.

/// Why the current executable cannot run the gate.
pub(crate) fn refusal() -> Option<&'static str> {
    if !cfg!(debug_assertions) {
        return Some("the xtask executable was built without debug assertions");
    }
    #[cfg(panic = "abort")]
    {
        Some("the xtask executable needs unwinding to check its overflow settings")
    }
    #[cfg(panic = "unwind")]
    {
        (!has_overflow_checks()).then_some("the xtask executable was built without overflow checks")
    }
}

#[cfg(panic = "unwind")]
fn has_overflow_checks() -> bool {
    use std::panic::{self, PanicHookInfo};
    use std::sync::{Arc, OnceLock};

    static CHECKED: OnceLock<bool> = OnceLock::new();
    *CHECKED.get_or_init(|| {
        // Catch only the controlled addition in this thread. Other threads
        // keep their usual panic hook during the one-time check.
        let current = std::thread::current().id();
        let previous: Arc<dyn Fn(&PanicHookInfo<'_>) + Send + Sync> = panic::take_hook().into();
        let forward = Arc::clone(&previous);
        panic::set_hook(Box::new(move |info| {
            if std::thread::current().id() != current {
                forward(info);
            }
        }));
        let checked = panic::catch_unwind(|| std::hint::black_box(u8::MAX) + 1).is_err();
        panic::set_hook(Box::new(move |info| previous(info)));
        checked
    })
}
