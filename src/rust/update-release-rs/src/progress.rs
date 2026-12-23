//! The host owns one state per thread and supplies the monotonic clock.
#[repr(C)]
pub struct MInstallerProgress {
    pub op_id: i32,
    last_ns: i64,
    last_percent: f64,
}

#[no_mangle]
pub extern "C" fn m_installer_progress_init(op_id: i32) -> MInstallerProgress {
    MInstallerProgress {
        op_id,
        last_ns: 0,
        last_percent: -1.0,
    }
}

impl MInstallerProgress {
    fn accept(&mut self, now_ns: i64, percent: f64, complete: bool) -> bool {
        if complete {
            return true;
        }
        if (percent - self.last_percent).abs() < 2.0
            && now_ns.saturating_sub(self.last_ns) < 250_000_000
        {
            return false;
        }
        self.last_ns = now_ns;
        self.last_percent = percent;
        true
    }
}

/// # Safety
/// `state` must be null or point to an exclusively accessible initialized state.
#[no_mangle]
pub unsafe extern "C" fn m_installer_progress_accept(
    state: *mut MInstallerProgress,
    now_ns: i64,
    percent: f64,
    complete: bool,
) -> bool {
    unsafe { state.as_mut() }.is_some_and(|s| s.accept(now_ns, percent, complete))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_dispatched_samples_advance_the_window() {
        let mut progress = m_installer_progress_init(7);
        assert!(progress.accept(300_000_000, 0.0, false));
        assert!(!progress.accept(549_999_999, 1.99, false));
        assert!(progress.accept(549_999_999, 1.99, true));
        assert!(progress.accept(550_000_000, 1.0, false));
        assert!(progress.accept(550_000_001, 3.0, false));
        assert!(!progress.accept(550_000_002, 2.0, false));
        assert!(m_installer_progress_init(8).accept(550_000_002, 2.0, false));
    }
}
