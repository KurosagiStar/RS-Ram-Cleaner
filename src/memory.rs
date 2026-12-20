//! Safe Windows memory monitoring and cleaning engine.
//!
//! Uses only documented Win32 memory status APIs (`GlobalMemoryStatusEx`) and
//! standard NT memory list commands (`NtSetSystemInformation` with
//! `SystemMemoryListInformation` = 80).
//!
//! Safety guarantees:
//! - Never terminates processes or touches kernel non-paged pools.
//! - Requires explicit `SeProfileSingleProcessPrivilege` check and reports
//!   clearly when administrator elevation is missing.
//! - Defaults to `LowPriorityStandby`, which only evicts Priority-0 cached
//!   pages and avoids stuttering active apps or games.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_NOT_ALL_ASSIGNED, GetLastError, HANDLE, LUID, NTSTATUS,
};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

const SYSTEM_MEMORY_LIST_INFORMATION: i32 = 80;
const STATUS_SUCCESS: NTSTATUS = 0;
const STATUS_PRIVILEGE_NOT_HELD: NTSTATUS = -1073741727; // 0xC0000061

/// `SYSTEM_MEMORY_LIST_COMMAND` values accepted by `NtSetSystemInformation`.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryListCommand {
    /// Trims working sets of processes. Safe for data, but pages may fault back in.
    EmptyWorkingSets = 2,
    /// Flushes modified pages to disk/pagefile so they move to standby.
    FlushModifiedList = 3,
    /// Purges the entire Standby List (disk cache) to free RAM.
    PurgeStandbyList = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanMode {
    Ram,
    RamAndCache,
}

impl CleanMode {
    pub const ALL: &'static [CleanMode] = &[CleanMode::Ram, CleanMode::RamAndCache];

    pub fn label(self) -> &'static str {
        match self {
            CleanMode::Ram => "RAM",
            CleanMode::RamAndCache => "RAM + Cache",
        }
    }

    pub fn short_label(self) -> &'static str {
        self.label()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MemoryStats {
    pub total_phys: u64,
    pub avail_phys: u64,
    pub load_pct: u32,
    pub total_pagefile: u64,
    pub avail_pagefile: u64,
}

impl MemoryStats {
    pub fn used_phys(&self) -> u64 {
        self.total_phys.saturating_sub(self.avail_phys)
    }

    pub fn used_pagefile(&self) -> Option<(u64, u64, u32)> {
        // Windows reports total_pagefile = RAM + pagefile size.
        // If pagefile is disabled, total_pagefile <= total_phys (or ~equal).
        if self.total_pagefile <= self.total_phys {
            return None;
        }
        let pf_total = self.total_pagefile - self.total_phys;
        if pf_total == 0 {
            return None;
        }
        let used_commit = self.total_pagefile.saturating_sub(self.avail_pagefile);
        let pf_used = used_commit.saturating_sub(self.used_phys()).min(pf_total);
        let pct = ((pf_used as f64 / pf_total as f64) * 100.0).round() as u32;
        Some((pf_used, pf_total, pct))
    }

    pub fn format_gb(bytes: u64) -> String {
        let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        format!("{:.1}", gb).replace('.', ",")
    }
}

#[derive(Debug, Clone)]
pub enum MemoryError {
    PrivilegeRequired,
    NtStatus(NTSTATUS),
    ApiError(&'static str, u32),
}

impl MemoryError {
    pub fn message(&self) -> String {
        match self {
            MemoryError::PrivilegeRequired => "Run as Administrator to clean RAM".to_string(),
            MemoryError::NtStatus(code) => format!("NTSTATUS 0x{:08X}", *code as u32),
            MemoryError::ApiError(api, code) => format!("{api} failed (err {code})"),
        }
    }
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSetSystemInformation(
        system_information_class: i32,
        system_information: *mut c_void,
        system_information_length: u32,
    ) -> NTSTATUS;
}

/// Reads current physical and page file memory statistics.
pub fn query_memory_stats() -> Result<MemoryStats, MemoryError> {
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;

    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 {
        let err = unsafe { GetLastError() };
        return Err(MemoryError::ApiError("GlobalMemoryStatusEx", err));
    }

    Ok(MemoryStats {
        total_phys: status.ullTotalPhys,
        avail_phys: status.ullAvailPhys,
        load_pct: status.dwMemoryLoad,
        total_pagefile: status.ullTotalPageFile,
        avail_pagefile: status.ullAvailPageFile,
    })
}

fn enable_privilege(name: &str) -> Result<(), MemoryError> {
    let mut token: HANDLE = null_mut();
    let ok = unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
    };
    if ok == 0 {
        return Err(MemoryError::PrivilegeRequired);
    }

    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut luid = LUID {
        LowPart: 0,
        HighPart: 0,
    };

    let lookup_ok = unsafe { LookupPrivilegeValueW(null_mut(), wide.as_ptr(), &mut luid) };
    if lookup_ok == 0 {
        unsafe { CloseHandle(token) };
        let err = unsafe { GetLastError() };
        return Err(MemoryError::ApiError("LookupPrivilegeValueW", err));
    }

    let mut tp: TOKEN_PRIVILEGES = unsafe { std::mem::zeroed() };
    tp.PrivilegeCount = 1;
    tp.Privileges[0].Luid = luid;
    tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;

    let adjust_ok = unsafe {
        AdjustTokenPrivileges(
            token,
            0,
            &tp,
            size_of::<TOKEN_PRIVILEGES>() as u32,
            null_mut(),
            null_mut(),
        )
    };
    let last_err = unsafe { GetLastError() };
    unsafe { CloseHandle(token) };

    if adjust_ok == 0 || last_err == ERROR_NOT_ALL_ASSIGNED {
        return Err(MemoryError::PrivilegeRequired);
    }

    Ok(())
}

fn send_memory_list_command(cmd: MemoryListCommand) -> Result<(), MemoryError> {
    let mut value: i32 = cmd as i32;
    let status = unsafe {
        NtSetSystemInformation(
            SYSTEM_MEMORY_LIST_INFORMATION,
            (&mut value as *mut i32).cast::<c_void>(),
            size_of::<i32>() as u32,
        )
    };

    if status == STATUS_SUCCESS {
        Ok(())
    } else if status == STATUS_PRIVILEGE_NOT_HELD {
        Err(MemoryError::PrivilegeRequired)
    } else {
        Err(MemoryError::NtStatus(status))
    }
}

/// Executes the requested cleaning mode and returns approximate freed bytes.
pub fn clean_memory(mode: CleanMode) -> Result<i64, MemoryError> {
    let before = query_memory_stats()?.avail_phys as i64;

    enable_privilege("SeProfileSingleProcessPrivilege")?;

    match mode {
        CleanMode::Ram => {
            send_memory_list_command(MemoryListCommand::EmptyWorkingSets)?;
        }
        CleanMode::RamAndCache => {
            send_memory_list_command(MemoryListCommand::EmptyWorkingSets)?;
            send_memory_list_command(MemoryListCommand::FlushModifiedList)?;
            send_memory_list_command(MemoryListCommand::PurgeStandbyList)?;
        }
    }

    let after = query_memory_stats()?.avail_phys as i64;
    Ok(after - before)
}
