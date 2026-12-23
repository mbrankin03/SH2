//! Read-only process memory abstraction (`MemoryReader`) and Linux `process_vm_readv` backend.

use std::path::Path;
use std::process::{Child, Command};

use crate::{BridgeError, Result};

/// Read-only virtual memory interface (implemented by `LinuxProcessReader` and mock buffers in tests).
pub trait MemoryReader {
    /// Read `buf.len()` bytes starting at 32-bit virtual address `va`.
    fn read_bytes(&self, va: u32, buf: &mut [u8]) -> Result<()>;

    /// Read a `u8` at `va`.
    fn read_u8(&self, va: u32) -> Result<u8> {
        let mut b = [0u8; 1];
        self.read_bytes(va, &mut b)?;
        Ok(b[0])
    }

    /// Read an `i8` at `va`.
    fn read_i8(&self, va: u32) -> Result<i8> {
        Ok(self.read_u8(va)? as i8)
    }

    /// Read a little-endian `i16` at `va`.
    fn read_i16(&self, va: u32) -> Result<i16> {
        let mut b = [0u8; 2];
        self.read_bytes(va, &mut b)?;
        Ok(i16::from_le_bytes(b))
    }

    /// Read a little-endian `u32` at `va`.
    fn read_u32(&self, va: u32) -> Result<u32> {
        let mut b = [0u8; 4];
        self.read_bytes(va, &mut b)?;
        Ok(u32::from_le_bytes(b))
    }

    /// Read a little-endian `i32` at `va`.
    fn read_i32(&self, va: u32) -> Result<i32> {
        let mut b = [0u8; 4];
        self.read_bytes(va, &mut b)?;
        Ok(i32::from_le_bytes(b))
    }

    /// Read a little-endian `f32` at `va`.
    fn read_f32(&self, va: u32) -> Result<f32> {
        let mut b = [0u8; 4];
        self.read_bytes(va, &mut b)?;
        Ok(f32::from_le_bytes(b))
    }

    /// Read `N` contiguous little-endian `f32` values starting at `va` without heap allocation.
    fn read_f32_array<const N: usize>(&self, va: u32) -> Result<[f32; N]> {
        let mut out = [0.0f32; N];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = self.read_f32(va.wrapping_add((i as u32) * 4))?;
        }
        Ok(out)
    }

    /// Read a little-endian `u16` at `va`.
    fn read_u16(&self, va: u32) -> Result<u16> {
        let mut b = [0u8; 2];
        self.read_bytes(va, &mut b)?;
        Ok(u16::from_le_bytes(b))
    }
}

/// Guarded virtual memory write interface (`LinuxProcessWriter` and `MockMemory` in tests).
///
/// Implementations **must** refuse writes with [`BridgeError::WriteModeDisarmed`] unless
/// explicitly armed by the user.
pub trait MemoryWriter {
    /// Whether writes are currently armed.
    fn is_armed(&self) -> bool;

    /// Write `bytes` starting at 32-bit virtual address `va`.
    fn write_bytes(&self, va: u32, bytes: &[u8]) -> Result<()>;

    /// Write a single `u8` at `va`.
    fn write_u8(&self, va: u32, val: u8) -> Result<()> {
        self.write_bytes(va, &[val])
    }

    /// Write a little-endian `u32` at `va`.
    fn write_u32(&self, va: u32, val: u32) -> Result<()> {
        self.write_bytes(va, &val.to_le_bytes())
    }

    /// Write a little-endian `f32` at `va`.
    fn write_f32(&self, va: u32, val: f32) -> Result<()> {
        self.write_bytes(va, &val.to_le_bytes())
    }

    /// Write `N` contiguous little-endian `f32` values starting at `va`.
    fn write_f32_array<const N: usize>(&self, va: u32, vals: [f32; N]) -> Result<()> {
        let mut buf = [0u8; 16];
        if N <= 4 {
            for (i, &v) in vals.iter().enumerate() {
                buf[i * 4..(i + 1) * 4].copy_from_slice(&v.to_le_bytes());
            }
            self.write_bytes(va, &buf[..N * 4])
        } else {
            let mut heap = Vec::with_capacity(N * 4);
            for v in vals {
                heap.extend_from_slice(&v.to_le_bytes());
            }
            self.write_bytes(va, &heap)
        }
    }
}

/// Launch `wine <sh2pc.exe>` as a direct child process (allows `process_vm_readv` under default
/// Linux Yama `ptrace_scope = 1` without root privileges or sysctl changes).
///
/// Automatically disables Wine Mono/Gecko installer popups (`mscoree,mshtml=`).
pub fn launch_wine_sh2pc(exe_path: &Path, disable_sh2ee: bool) -> Result<Child> {
    // Adopt orphaned Wine grandchildren (`sh2pc.exe`) as direct children of this process so
    // `process_vm_readv`/`writev` works under default Linux Yama `ptrace_scope = 1` without
    // `setcap` or global `sysctl` changes.
    #[cfg(target_os = "linux")]
    unsafe {
        let _ = libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0);
    }

    let mut cmd = Command::new("wine");
    cmd.arg(exe_path);
    if let Some(dir) = exe_path.parent() {
        cmd.current_dir(dir);
    }
    let overrides = if disable_sh2ee {
        "mscoree,mshtml=;d3d8=b"
    } else {
        "mscoree,mshtml=;d3d8=n,b"
    };
    cmd.env("WINEDLLOVERRIDES", overrides);
    Ok(cmd.spawn()?)
}

/// Read-only Linux `process_vm_readv` memory reader targeting a Wine `sh2pc.exe` PID.
#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Copy)]
pub struct LinuxProcessReader {
    pid: libc::pid_t,
}

#[cfg(target_os = "linux")]
impl LinuxProcessReader {
    /// Create a read-only memory reader bound to Linux `pid`.
    pub fn new(pid: u32) -> Self {
        Self {
            pid: pid as libc::pid_t,
        }
    }

    /// Target Linux PID.
    pub fn pid(&self) -> u32 {
        self.pid as u32
    }
}

#[cfg(target_os = "linux")]
impl MemoryReader for LinuxProcessReader {
    fn read_bytes(&self, va: u32, buf: &mut [u8]) -> Result<()> {
        if buf.is_empty() {
            return Ok(());
        }
        let local = libc::iovec {
            iov_base: buf.as_mut_ptr().cast(),
            iov_len: buf.len(),
        };
        let remote = libc::iovec {
            iov_base: (va as usize) as *mut libc::c_void,
            iov_len: buf.len(),
        };
        // SAFETY: `local` points to valid mutable memory of `buf.len()` bytes; `remote` is
        // validated by the kernel in the target process address space.
        let n = unsafe { libc::process_vm_readv(self.pid, &local, 1, &remote, 1, 0) };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            let reason = if err.raw_os_error() == Some(libc::EPERM) {
                format!(
                    "{err} (Yama ptrace_scope=1 blocks reading Wine-reparented sh2pc.exe; run `sudo setcap cap_sys_ptrace=eip <sh2-retail-bridge>` or `sudo sysctl -w kernel.yama.ptrace_scope=0`)"
                )
            } else {
                err.to_string()
            };
            return Err(BridgeError::MemoryRead {
                va,
                len: buf.len(),
                reason,
            });
        }
        if (n as usize) != buf.len() {
            return Err(BridgeError::MemoryRead {
                va,
                len: buf.len(),
                reason: format!("short read: got {n} of {} bytes", buf.len()),
            });
        }
        Ok(())
    }
}

/// Guarded Linux `process_vm_writev` memory writer targeting a Wine `sh2pc.exe` PID.
///
/// Defaults to **disarmed** (`armed = false`) and refuses every write until explicitly armed.
#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Copy)]
pub struct LinuxProcessWriter {
    pid: libc::pid_t,
    armed: bool,
}

#[cfg(target_os = "linux")]
impl LinuxProcessWriter {
    /// Create a disarmed memory writer bound to Linux `pid`.
    pub fn new(pid: u32) -> Self {
        Self {
            pid: pid as libc::pid_t,
            armed: false,
        }
    }

    /// Arm or disarm Write Mode.
    pub fn set_armed(&mut self, armed: bool) {
        self.armed = armed;
    }

    /// Target Linux PID.
    pub fn pid(&self) -> u32 {
        self.pid as u32
    }
}

#[cfg(target_os = "linux")]
impl MemoryWriter for LinuxProcessWriter {
    fn is_armed(&self) -> bool {
        self.armed
    }

    fn write_bytes(&self, va: u32, bytes: &[u8]) -> Result<()> {
        if !self.armed {
            return Err(BridgeError::WriteModeDisarmed);
        }
        if bytes.is_empty() {
            return Ok(());
        }
        let local = libc::iovec {
            iov_base: bytes.as_ptr() as *mut libc::c_void,
            iov_len: bytes.len(),
        };
        let remote = libc::iovec {
            iov_base: (va as usize) as *mut libc::c_void,
            iov_len: bytes.len(),
        };
        // SAFETY: `local` points to valid readable memory of `bytes.len()` bytes; `remote` is
        // validated by the kernel in the target process address space.
        let n = unsafe { libc::process_vm_writev(self.pid, &local, 1, &remote, 1, 0) };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            return Err(BridgeError::MemoryWrite {
                va,
                len: bytes.len(),
                reason: err.to_string(),
            });
        }
        if (n as usize) != bytes.len() {
            return Err(BridgeError::MemoryWrite {
                va,
                len: bytes.len(),
                reason: format!("short write: wrote {n} of {} bytes", bytes.len()),
            });
        }
        Ok(())
    }
}

/// Deterministic in-memory mock reader/writer for unit tests.
#[derive(Debug, Default)]
pub struct MockMemory {
    regions: std::cell::RefCell<Vec<(u32, Vec<u8>)>>,
    armed: bool,
}

impl MockMemory {
    /// Arm or disarm writes on this mock memory buffer.
    pub fn set_armed(&mut self, armed: bool) {
        self.armed = armed;
    }

    /// Insert a mapped byte region starting at `base_va`.
    pub fn insert(&mut self, base_va: u32, data: Vec<u8>) {
        self.regions.borrow_mut().push((base_va, data));
    }

    /// Write a little-endian `u32` into an existing mapped region (test setup helper).
    pub fn write_u32(&mut self, va: u32, val: u32) {
        self.write_bytes_raw(va, &val.to_le_bytes());
    }

    /// Write a little-endian `f32` into an existing mapped region (test setup helper).
    pub fn write_f32(&mut self, va: u32, val: f32) {
        self.write_bytes_raw(va, &val.to_le_bytes());
    }

    /// Write raw bytes into an existing mapped region (test setup helper).
    pub fn write_bytes(&mut self, va: u32, bytes: &[u8]) {
        self.write_bytes_raw(va, bytes);
    }

    /// Write raw bytes via interior mutability (for shared mock reader/writer unit tests).
    pub fn write_bytes_interior(&self, va: u32, bytes: &[u8]) {
        self.write_bytes_raw(va, bytes);
    }

    fn write_bytes_raw(&self, va: u32, bytes: &[u8]) {
        let mut regions = self.regions.borrow_mut();
        for (base, data) in regions.iter_mut() {
            let end = base.saturating_add(data.len() as u32);
            if va >= *base && va.saturating_add(bytes.len() as u32) <= end {
                let off = (va - *base) as usize;
                data[off..off + bytes.len()].copy_from_slice(bytes);
                return;
            }
        }
        regions.push((va, bytes.to_vec()));
    }
}

impl MemoryReader for MockMemory {
    fn read_bytes(&self, va: u32, buf: &mut [u8]) -> Result<()> {
        let regions = self.regions.borrow();
        for (base, data) in regions.iter() {
            let end = base.saturating_add(data.len() as u32);
            if va >= *base && va.saturating_add(buf.len() as u32) <= end {
                let off = (va - *base) as usize;
                buf.copy_from_slice(&data[off..off + buf.len()]);
                return Ok(());
            }
        }
        Err(BridgeError::MemoryRead {
            va,
            len: buf.len(),
            reason: "unmapped in MockMemory".into(),
        })
    }
}

impl MemoryWriter for MockMemory {
    fn is_armed(&self) -> bool {
        self.armed
    }

    fn write_bytes(&self, va: u32, bytes: &[u8]) -> Result<()> {
        if !self.armed {
            return Err(BridgeError::WriteModeDisarmed);
        }
        self.write_bytes_raw(va, bytes);
        Ok(())
    }
}
