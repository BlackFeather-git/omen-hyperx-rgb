use std::time::Duration;

pub struct FramePacer {
    target_frame_time: Duration,
    timer_fd: i32,
}

impl FramePacer {
    pub fn new(fps: u64) -> Self {
        let frame_nanos = 1_000_000_000u64 / fps;
        let target_frame_time = Duration::from_nanos(frame_nanos);

        unsafe {
            let tfd = libc::timerfd_create(libc::CLOCK_MONOTONIC, libc::TFD_NONBLOCK | libc::TFD_CLOEXEC);
            if tfd >= 0 {
                let sec = (frame_nanos / 1_000_000_000) as libc::time_t;
                let nsec = (frame_nanos % 1_000_000_000) as libc::c_long;
                let new_value = libc::itimerspec {
                    it_interval: libc::timespec { tv_sec: sec, tv_nsec: nsec },
                    it_value: libc::timespec { tv_sec: sec, tv_nsec: nsec },
                };
                libc::timerfd_settime(tfd, 0, &new_value, std::ptr::null_mut());
                return Self {
                    target_frame_time,
                    timer_fd: tfd,
                };
            }
        }

        Self {
            target_frame_time,
            timer_fd: -1,
        }
    }

    pub fn set_fps(&mut self, fps: u64) {
        let fps = fps.clamp(5, 60);
        let frame_nanos = 1_000_000_000u64 / fps;
        self.target_frame_time = Duration::from_nanos(frame_nanos);

        if self.timer_fd >= 0 {
            let sec = (frame_nanos / 1_000_000_000) as libc::time_t;
            let nsec = (frame_nanos % 1_000_000_000) as libc::c_long;
            let new_value = libc::itimerspec {
                it_interval: libc::timespec { tv_sec: sec, tv_nsec: nsec },
                it_value: libc::timespec { tv_sec: sec, tv_nsec: nsec },
            };
            unsafe {
                libc::timerfd_settime(self.timer_fd, 0, &new_value, std::ptr::null_mut());
            }
        }
    }

    pub fn tick(&self) {
        if self.timer_fd >= 0 {
            let mut expirations = 0u64;
            // Wait for timerfd event via poll
            let mut pfd = libc::pollfd {
                fd: self.timer_fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let ret = unsafe { libc::poll(&mut pfd, 1, 100) };
            if ret > 0 && (pfd.revents & libc::POLLIN) != 0 {
                let _ = unsafe {
                    libc::read(
                        self.timer_fd,
                        &mut expirations as *mut u64 as *mut libc::c_void,
                        std::mem::size_of::<u64>(),
                    )
                };
                return;
            }
        }

        // Fallback if timerfd unavailable or timed out
        std::thread::sleep(self.target_frame_time);
    }
}

impl Drop for FramePacer {
    fn drop(&mut self) {
        if self.timer_fd >= 0 {
            unsafe {
                libc::close(self.timer_fd);
            }
        }
    }
}
