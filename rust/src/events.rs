use std::ffi::CString;
use std::fs;
use std::mem::size_of;
use std::path::Path;
use std::ptr;
use std::thread;
use std::time::Duration;

const IN_NONBLOCK: i32 = 0x800;
const IN_CLOEXEC: i32 = 0x80000;
const IN_MODIFY: u32 = 0x02;
const IN_CLOSE_WRITE: u32 = 0x08;
const IN_MOVED_TO: u32 = 0x80;
const IN_CREATE: u32 = 0x100;

const AF_NETLINK: i32 = 16;
const SOCK_DGRAM: i32 = 2;
const SOCK_NONBLOCK: i32 = 0x800;
const SOCK_CLOEXEC: i32 = 0x80000;
const NETLINK_KOBJECT_UEVENT: i32 = 15;
const POLLIN: i16 = 0x0001;

#[repr(C)]
struct SockAddrNl {
    nl_family: u16,
    nl_pad: u16,
    nl_pid: u32,
    nl_groups: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

#[repr(C)]
struct InotifyEventHeader {
    wd: i32,
    mask: u32,
    cookie: u32,
    len: u32,
}

extern "C" {
    fn inotify_init1(flags: i32) -> i32;
    fn inotify_add_watch(fd: i32, pathname: *const u8, mask: u32) -> i32;
    fn socket(domain: i32, ty: i32, protocol: i32) -> i32;
    fn bind(fd: i32, addr: *const SockAddrNl, addrlen: u32) -> i32;
    fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
    fn read(fd: i32, buf: *mut std::ffi::c_void, count: usize) -> isize;
    fn recv(fd: i32, buf: *mut u8, len: usize, flags: i32) -> isize;
    fn close(fd: i32) -> i32;
}

#[derive(Default, Clone, Copy, Debug)]
pub struct EventMask {
    pub config_changed: bool,
    pub whitelist_changed: bool,
    pub power_changed: bool,
}

pub struct KernelWatcher {
    inotify_fd: i32,
    uevent_fd: i32,
    cfg_wd: i32,
    wl_wd: i32,
    cfg_name: String,
    wl_name: Option<String>,
}

fn add_dir_watch(inotify_fd: i32, file_path: &Path) -> i32 {
    if inotify_fd < 0 {
        return -1;
    }
    let dir = match file_path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let _ = fs::create_dir_all(dir);
    let Ok(c_dir) = CString::new(dir.to_string_lossy().as_bytes()) else {
        return -1;
    };
    let mask = IN_CLOSE_WRITE | IN_MOVED_TO | IN_CREATE | IN_MODIFY;
    unsafe { inotify_add_watch(inotify_fd, c_dir.as_ptr() as *const u8, mask) }
}

impl KernelWatcher {
    pub fn new(config_path: &Path, whitelist_path: Option<&Path>, watch_power: bool) -> Self {
        let inotify_fd = unsafe { inotify_init1(IN_NONBLOCK | IN_CLOEXEC) };
        let cfg_name = config_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config.env")
            .to_string();
        let cfg_wd = add_dir_watch(inotify_fd, config_path);

        let mut wl_name = None;
        let mut wl_wd = -1;
        if let Some(wp) = whitelist_path {
            let name = wp
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("doze-whitelist.txt")
                .to_string();
            wl_name = Some(name);
            if wp.parent() == config_path.parent() {
                wl_wd = cfg_wd;
            } else {
                wl_wd = add_dir_watch(inotify_fd, wp);
            }
        }

        let mut uevent_fd = -1;
        if watch_power {
            let fd = unsafe {
                socket(
                    AF_NETLINK,
                    SOCK_DGRAM | SOCK_NONBLOCK | SOCK_CLOEXEC,
                    NETLINK_KOBJECT_UEVENT,
                )
            };
            if fd >= 0 {
                let addr = SockAddrNl {
                    nl_family: AF_NETLINK as u16,
                    nl_pad: 0,
                    nl_pid: std::process::id(),
                    nl_groups: 1,
                };
                let rc = unsafe { bind(fd, &addr as *const SockAddrNl, size_of::<SockAddrNl>() as u32) };
                if rc == 0 {
                    uevent_fd = fd;
                } else {
                    unsafe { close(fd) };
                }
            }
        }

        Self {
            inotify_fd,
            uevent_fd,
            cfg_wd,
            wl_wd,
            cfg_name,
            wl_name,
        }
    }

    pub fn wait(&self, timeout_ms: i32) -> EventMask {
        let mut mask = EventMask::default();
        let mut fds = [
            PollFd {
                fd: -1,
                events: POLLIN,
                revents: 0,
            },
            PollFd {
                fd: -1,
                events: POLLIN,
                revents: 0,
            },
        ];
        let mut nfds = 0usize;
        let mut ino_idx = None;
        let mut uev_idx = None;

        if self.inotify_fd >= 0 {
            fds[nfds].fd = self.inotify_fd;
            ino_idx = Some(nfds);
            nfds += 1;
        }
        if self.uevent_fd >= 0 {
            fds[nfds].fd = self.uevent_fd;
            uev_idx = Some(nfds);
            nfds += 1;
        }

        if nfds == 0 {
            if timeout_ms > 0 {
                thread::sleep(Duration::from_millis(timeout_ms as u64));
            }
            return mask;
        }

        let rc = unsafe { poll(fds.as_mut_ptr(), nfds, timeout_ms) };
        if rc <= 0 {
            return mask;
        }

        if let Some(idx) = ino_idx {
            if (fds[idx].revents & POLLIN) != 0 {
                self.drain_inotify(&mut mask);
            }
        }
        if let Some(idx) = uev_idx {
            if (fds[idx].revents & POLLIN) != 0 {
                self.drain_uevent(&mut mask);
            }
        }
        mask
    }

    fn drain_inotify(&self, mask: &mut EventMask) {
        let mut buf = [0u8; 4096];
        let hdr_sz = size_of::<InotifyEventHeader>();
        loop {
            let n = unsafe { read(self.inotify_fd, buf.as_mut_ptr() as *mut std::ffi::c_void, buf.len()) };
            if n <= 0 {
                break;
            }
            let n = n as usize;
            let mut off = 0usize;
            while off + hdr_sz <= n {
                let mut hdr = InotifyEventHeader {
                    wd: 0,
                    mask: 0,
                    cookie: 0,
                    len: 0,
                };
                unsafe {
                    ptr::copy_nonoverlapping(
                        buf.as_ptr().add(off),
                        &mut hdr as *mut InotifyEventHeader as *mut u8,
                        hdr_sz,
                    );
                }
                let name_len = hdr.len as usize;
                let end = (off + hdr_sz + name_len).min(n);
                if name_len > 0 && off + hdr_sz < end {
                    let raw_name = &buf[off + hdr_sz..end];
                    let nul = raw_name.iter().position(|&b| b == 0).unwrap_or(raw_name.len());
                    if let Ok(name) = std::str::from_utf8(&raw_name[..nul]) {
                        if hdr.wd == self.cfg_wd && name == self.cfg_name {
                            mask.config_changed = true;
                        }
                        if let Some(wn) = &self.wl_name {
                            if hdr.wd == self.wl_wd && name == wn {
                                mask.whitelist_changed = true;
                            }
                        }
                    }
                }
                off += hdr_sz + name_len;
            }
        }
    }

    fn drain_uevent(&self, mask: &mut EventMask) {
        let mut buf = [0u8; 4096];
        loop {
            let n = unsafe { recv(self.uevent_fd, buf.as_mut_ptr(), buf.len(), 0) };
            if n <= 0 {
                break;
            }
            let pkt = &buf[..n as usize];
            if pkt.windows(22).any(|w| w == b"SUBSYSTEM=power_supply")
                || pkt.windows(14).any(|w| w == b"/power_supply/")
            {
                mask.power_changed = true;
            }
        }
    }
}

impl Drop for KernelWatcher {
    fn drop(&mut self) {
        if self.inotify_fd >= 0 {
            unsafe { close(self.inotify_fd) };
        }
        if self.uevent_fd >= 0 {
            unsafe { close(self.uevent_fd) };
        }
    }
}
