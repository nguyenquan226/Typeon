//! Named-mutex single-instance guard preventing two Typeon processes from running concurrently.

use core::fmt;

/// Default named mutex identifier for the Typeon application.
pub const DEFAULT_MUTEX_NAME: &str = "Local\\TypeonVietnameseImeSingleInstance";

/// Errors returned when acquiring the single-instance lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SingleInstanceError {
    /// Another instance holding the same mutex name is already running.
    AlreadyRunning,
    /// Underlying OS error while creating the mutex.
    OsError(String),
}

impl fmt::Display for SingleInstanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning => f.write_str("another instance of Typeon is already running"),
            Self::OsError(msg) => write!(f, "failed to create single-instance mutex: {msg}"),
        }
    }
}

impl std::error::Error for SingleInstanceError {}

#[cfg(windows)]
mod win32 {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::core::PCWSTR;

    use super::SingleInstanceError;

    /// RAII guard holding a Windows named mutex. The mutex handle is closed when dropped.
    #[derive(Debug)]
    pub struct SingleInstanceGuard {
        handle: HANDLE,
    }

    impl SingleInstanceGuard {
        /// Attempts to acquire a named mutex. Returns `Err(SingleInstanceError::AlreadyRunning)`
        /// if another process or guard already holds `name`.
        pub fn acquire(name: &str) -> Result<Self, SingleInstanceError> {
            let mut wide: Vec<u16> = name.encode_utf16().collect();
            wide.push(0);

            // SAFETY: `wide` is a valid NUL-terminated UTF-16 string that outlives the call.
            let handle = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) }
                .map_err(|e| SingleInstanceError::OsError(e.to_string()))?;

            // SAFETY: `GetLastError` reads the thread-local Win32 error set by `CreateMutexW`.
            let last_err = unsafe { GetLastError() };
            if last_err == ERROR_ALREADY_EXISTS {
                // SAFETY: `handle` is a valid handle returned by `CreateMutexW` above.
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Err(SingleInstanceError::AlreadyRunning);
            }

            Ok(Self { handle })
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            // SAFETY: `self.handle` was created by `CreateMutexW` and has not been closed yet.
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(windows)]
pub use win32::SingleInstanceGuard;
