use crate::process::ProcessManager;
use serde::{Deserialize, Serialize};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS, FILETIME};
use windows::Win32::System::RestartManager::{
    RmEndSession, RmGetList, RmRegisterResources, RmStartSession, CCH_RM_SESSION_KEY,
    RM_PROCESS_INFO,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// A single process that is currently holding a file open, as reported by
/// Windows' Restart Manager (the same mechanism installers use to find out
/// what needs to be closed before replacing a file).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileLockInfo {
    pub pid: u32,
    pub name: String,
    pub path: String,
}

pub struct FileLockManager;

impl FileLockManager {
    /// Normalize a user-supplied path to an absolute path where possible.
    /// Restart Manager works more reliably with full paths; if the file no
    /// longer exists we fall back to the raw input so callers still get a
    /// sensible (even if empty) answer instead of an error.
    fn normalize_path(file_path: &str) -> String {
        match std::fs::canonicalize(file_path) {
            Ok(p) => p
                .to_string_lossy()
                .trim_start_matches(r"\\?\")
                .to_string(),
            Err(_) => file_path.to_string(),
        }
    }

    /// Ask the Restart Manager which processes currently hold `file_path` open.
    pub fn find_locking_processes(file_path: &str) -> Result<Vec<FileLockInfo>, String> {
        let normalized = Self::normalize_path(file_path);
        let wide_path: Vec<u16> = normalized
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let mut session_handle: u32 = 0;
        let mut session_key = vec![0u16; (CCH_RM_SESSION_KEY + 1) as usize];

        let start_res =
            unsafe { RmStartSession(&mut session_handle, 0, PWSTR(session_key.as_mut_ptr())) };
        if start_res != ERROR_SUCCESS {
            return Err(format!(
                "无法启动 Restart Manager 会话 (错误码: {})",
                start_res.0
            ));
        }

        // RAII guard so the session is always closed, even on an early return above/below.
        struct SessionGuard(u32);
        impl Drop for SessionGuard {
            fn drop(&mut self) {
                unsafe {
                    let _ = RmEndSession(self.0);
                }
            }
        }
        let _guard = SessionGuard(session_handle);

        let file_names = [PCWSTR(wide_path.as_ptr())];
        let reg_res = unsafe { RmRegisterResources(session_handle, Some(&file_names), None, None) };
        if reg_res != ERROR_SUCCESS {
            return Err(format!("登记文件资源失败 (错误码: {})", reg_res.0));
        }

        let mut proc_info_needed: u32 = 0;
        let mut proc_info_count: u32 = 0;
        let mut reboot_reasons: u32 = 0;

        // First pass with an empty buffer: the API tells us via ERROR_MORE_DATA how many
        // RM_PROCESS_INFO entries to allocate.
        let first_res = unsafe {
            RmGetList(
                session_handle,
                &mut proc_info_needed,
                &mut proc_info_count,
                None,
                &mut reboot_reasons,
            )
        };

        if first_res != ERROR_SUCCESS && first_res != ERROR_MORE_DATA {
            return Err(format!("查询占用进程失败 (错误码: {})", first_res.0));
        }

        if proc_info_needed == 0 {
            return Ok(Vec::new());
        }

        // Retry with a correctly sized buffer. The list of holders can grow between the
        // size query and this call, so retry a few times with the newly reported size.
        let mut attempts = 0;
        loop {
            attempts += 1;
            proc_info_count = proc_info_needed;
            let mut buffer: Vec<RM_PROCESS_INFO> = (0..proc_info_count)
                .map(|_| unsafe { std::mem::zeroed() })
                .collect();

            let res = unsafe {
                RmGetList(
                    session_handle,
                    &mut proc_info_needed,
                    &mut proc_info_count,
                    Some(buffer.as_mut_ptr()),
                    &mut reboot_reasons,
                )
            };

            if res == ERROR_SUCCESS {
                buffer.truncate(proc_info_count as usize);
                return Ok(Self::to_lock_infos(&buffer));
            }

            if res == ERROR_MORE_DATA && attempts < 4 {
                continue;
            }

            return Err(format!("查询占用进程失败 (错误码: {})", res.0));
        }
    }

    fn to_lock_infos(infos: &[RM_PROCESS_INFO]) -> Vec<FileLockInfo> {
        infos
            .iter()
            .filter_map(|info| {
                let pid = info.Process.dwProcessId;
                if pid == 0 {
                    return None;
                }

                let name_len = info
                    .strAppName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(info.strAppName.len());
                let mut name = String::from_utf16_lossy(&info.strAppName[..name_len]);

                // Cross-check against the process' actual creation time before trusting the
                // PID, so a since-exited process whose PID got reused doesn't get mislabeled.
                let path = Self::get_path_if_still_running(pid, &info.Process.ProcessStartTime)
                    .unwrap_or_default();

                if name.trim().is_empty() {
                    name = path
                        .rsplit(['\\', '/'])
                        .next()
                        .unwrap_or("未知进程")
                        .to_string();
                }

                Some(FileLockInfo { pid, name, path })
            })
            .collect()
    }

    fn get_path_if_still_running(pid: u32, expected_start: &FILETIME) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut creation = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let mut exit = creation;
            let mut kernel = creation;
            let mut user = creation;
            let ok =
                GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user).is_ok();
            let _ = CloseHandle(handle);

            if !ok {
                return None;
            }
            if creation.dwLowDateTime != expected_start.dwLowDateTime
                || creation.dwHighDateTime != expected_start.dwHighDateTime
            {
                // The PID has since been reused by an unrelated process.
                return None;
            }
        }
        ProcessManager::get_process_path(pid)
    }

    /// Delete a file outright. If Windows refuses because something still has it open,
    /// the error message says so; call `find_locking_processes` to show who.
    pub fn delete_file(file_path: &str) -> Result<(), String> {
        std::fs::remove_file(file_path).map_err(|e| {
            if e.raw_os_error() == Some(32) {
                "文件正被其他程序占用，无法删除；可先查询占用进程".to_string()
            } else {
                format!("删除文件失败: {}", e)
            }
        })
    }

    /// Terminate every process currently holding the file open, then delete it.
    /// Returns the list of processes that were closed along the way.
    pub fn force_delete_file(file_path: &str) -> Result<Vec<FileLockInfo>, String> {
        let lockers = Self::find_locking_processes(file_path)?;
        for locker in &lockers {
            // Best-effort: a process that already exited (or can't be killed) shouldn't
            // block closing the rest.
            let _ = ProcessManager::kill_process(locker.pid);
        }
        std::fs::remove_file(file_path)
            .map_err(|e| format!("已关闭占用进程，但删除文件仍失败: {}", e))?;
        Ok(lockers)
    }
}
