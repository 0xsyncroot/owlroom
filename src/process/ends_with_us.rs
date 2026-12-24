//! What must not outlive this app, however it ends.
//!
//! On Windows the console behind a pseudo-terminal is a process of its own,
//! and one whose owner was killed can keep a processor busy for good. Windows
//! ends everything in our job object when our last handle to it is gone.
//!
//! Only the consoles and the programs that were started in them belong to it,
//! not what those start: an editor that somebody opens from there stays, as
//! it does when a terminal window is closed.

/// Call after a pseudo-terminal was opened and `child` was started in it.
#[cfg(not(windows))]
pub fn terminal(_child: Option<u32>) {}

#[cfg(windows)]
pub fn terminal(child: Option<u32>) {
    let Some(job) = windows::job() else { return };
    for pid in windows::our_consoles().into_iter().chain(child) {
        job.add(pid);
    }
}

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
    };

    /// Never closed by us: that is what ends the others.
    pub(super) struct Job(HANDLE);

    // SAFETY: a handle may be used from every thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    pub(super) fn job() -> Option<&'static Job> {
        static JOB: OnceLock<Option<Job>> = OnceLock::new();
        let job = JOB.get_or_init(|| {
            let job = Job::new();
            if job.is_none() {
                tracing::warn!(target: "claudette::pty", "no job object for the terminals");
            }
            job
        });
        job.as_ref()
    }

    impl Job {
        pub(super) fn new() -> Option<Self> {
            // SAFETY: no pointers but to `limits`, with its size.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return None;
                }
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags =
                    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
                let is_set = SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast::<c_void>(),
                    size_of_val(&limits) as u32,
                );
                if is_set == 0 {
                    CloseHandle(job);
                    return None;
                }
                Some(Self(job))
            }
        }

        /// Unless it is in it already.
        pub(super) fn add(&self, pid: u32) {
            let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA | PROCESS_TERMINATE;
            // SAFETY: the handle is closed below, and `is_in` outlives the call.
            unsafe {
                let process = OpenProcess(access, 0, pid);
                if process.is_null() {
                    return;
                }
                let mut is_in = 0;
                if IsProcessInJob(process, self.0, &mut is_in) != 0
                    && is_in == 0
                    && AssignProcessToJobObject(self.0, process) == 0
                {
                    let error = std::io::Error::last_os_error();
                    tracing::warn!(target: "claudette::pty", pid, "not in the job object: {error}");
                }
                CloseHandle(process);
            }
        }

        #[cfg(test)]
        pub(super) fn close(self) {
            // SAFETY: nobody else has it.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// The consoles this process has started.
    pub(super) fn our_consoles() -> Vec<u32> {
        let us = std::process::id();
        let mut found = Vec::new();
        // SAFETY: `entry` has its size set and outlives the calls.
        unsafe {
            let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if all == INVALID_HANDLE_VALUE {
                return found;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(all, &mut entry);
            while more != 0 {
                if entry.th32ParentProcessID == us && is_console(&entry.szExeFile) {
                    found.push(entry.th32ProcessID);
                }
                more = Process32NextW(all, &mut entry);
            }
            CloseHandle(all);
        }
        found.retain(|pid| is_younger(*pid));
        found
    }

    fn is_console(name: &[u16]) -> bool {
        let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        let name = String::from_utf16_lossy(&name[..len]);
        ["conhost.exe", "openconsole.exe"]
            .iter()
            .any(|console| name.eq_ignore_ascii_case(console))
    }

    /// One that is older had a parent with the number that is ours now.
    fn is_younger(pid: u32) -> bool {
        let started = crate::process_tree::start_time_ms;
        started(pid) >= started(std::process::id())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn what_is_in_the_job_ends_with_it() {
            let mut child = crate::process::std_command("cmd.exe")
                .args(["/c", "ping -n 30 127.0.0.1 >nul"])
                .spawn()
                .unwrap();
            let job = Job::new().unwrap();
            job.add(child.id());
            assert!(child.try_wait().unwrap().is_none());
            job.close();
            let ended = std::time::Instant::now();
            while child.try_wait().unwrap().is_none() {
                assert!(ended.elapsed().as_secs() < 5);
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }
}
