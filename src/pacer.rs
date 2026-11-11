use std::time::{Duration, Instant};

pub const MIN_FPS: u64 = 1;
pub const MAX_FPS: u64 = 120;

pub struct FramePacer {
    target_frame_time: Duration,
    timer_fd: i32,
    next_deadline: Instant,
}

impl FramePacer {
    pub fn new(fps: u64) -> Self {
        let clamped_fps = fps.clamp(MIN_FPS, MAX_FPS);
        let frame_nanos = 1_000_000_000u64 / clamped_fps;
        let target_frame_time = Duration::from_nanos(frame_nanos);
        let now = Instant::now();

        // Create a BLOCKING timerfd with TFD_CLOEXEC so a single `read()` waits on the
        // kernel's high-resolution CLOCK_MONOTONIC hrtimer without needing a separate `poll()` syscall.
        let tfd = unsafe { libc::timerfd_create(libc::CLOCK_MONOTONIC, libc::TFD_CLOEXEC) };
        let mut pacer = Self {
            target_frame_time,
            timer_fd: if tfd >= 0 { tfd } else { -1 },
            next_deadline: now + target_frame_time,
        };

        pacer.arm_timerfd(frame_nanos);
        pacer
    }

    #[inline]
    fn arm_timerfd(&mut self, frame_nanos: u64) {
        if self.timer_fd < 0 {
            return;
        }
        let sec = (frame_nanos / 1_000_000_000) as libc::time_t;
        let nsec = (frame_nanos % 1_000_000_000) as libc::c_long;
        let new_value = libc::itimerspec {
            it_interval: libc::timespec {
                tv_sec: sec,
                tv_nsec: nsec,
            },
            it_value: libc::timespec {
                tv_sec: sec,
                tv_nsec: nsec,
            },
        };
        unsafe {
            if libc::timerfd_settime(self.timer_fd, 0, &new_value, std::ptr::null_mut()) != 0 {
                libc::close(self.timer_fd);
                self.timer_fd = -1;
            }
        }
    }

    pub fn set_fps(&mut self, fps: u64) {
        let clamped_fps = fps.clamp(MIN_FPS, MAX_FPS);
        let frame_nanos = 1_000_000_000u64 / clamped_fps;
        let new_duration = Duration::from_nanos(frame_nanos);

        // Skip re-arming kernel hrtimer if FPS is unchanged
        if self.target_frame_time == new_duration && self.timer_fd >= 0 {
            return;
        }

        self.target_frame_time = new_duration;
        self.next_deadline = Instant::now() + new_duration;
        self.arm_timerfd(frame_nanos);
    }

    #[allow(dead_code)]
    #[inline]
    pub fn target_frame_time(&self) -> Duration {
        self.target_frame_time
    }

    /// Wait for the next frame boundary and return the number of timer expirations
    /// (>1 indicates the previous frame took longer than `target_frame_time`).
    pub fn tick_with_overruns(&self) -> u64 {
        if self.timer_fd >= 0 {
            let mut expirations = 0u64;
            loop {
                let ret = unsafe {
                    libc::read(
                        self.timer_fd,
                        &mut expirations as *mut u64 as *mut libc::c_void,
                        std::mem::size_of::<u64>(),
                    )
                };
                if ret == std::mem::size_of::<u64>() as isize {
                    return expirations.max(1);
                }
                if ret < 0 {
                    let err = std::io::Error::last_os_error();
                    if err.raw_os_error() == Some(libc::EINTR) {
                        // Interrupted by signal; resume waiting on the remaining timerfd slice
                        continue;
                    }
                }
                break;
            }
        }

        // Fallback if timerfd is unavailable
        std::thread::sleep(self.target_frame_time);
        1
    }

    #[inline]
    pub fn tick(&self) {
        let _ = self.tick_with_overruns();
    }
}

impl Drop for FramePacer {
    fn drop(&mut self) {
        if self.timer_fd >= 0 {
            unsafe {
                libc::close(self.timer_fd);
            }
            self.timer_fd = -1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pacer_zero_fps_does_not_panic() {
        let pacer = FramePacer::new(0);
        assert_eq!(pacer.target_frame_time(), Duration::from_secs(1));
    }

    #[test]
    fn test_pacer_tick_accuracy() {
        let mut pacer = FramePacer::new(60);
        let start = Instant::now();
        pacer.tick();
        let elapsed = start.elapsed();
        assert!(elapsed >= Duration::from_millis(12));
        pacer.set_fps(30);
        assert_eq!(
            pacer.target_frame_time(),
            Duration::from_nanos(1_000_000_000 / 30)
        );
    }
}