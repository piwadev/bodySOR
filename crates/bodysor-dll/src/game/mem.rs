//! Safe memory inspection helpers using VirtualQuery.

use windows_sys::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS,
};

pub fn readable(addr: usize, len: usize) -> bool {
    if addr < 0x10000 || len == 0 {
        return false;
    }
    let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        VirtualQuery(
            addr as *const core::ffi::c_void,
            &mut mbi,
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    if ok == 0 || mbi.State != MEM_COMMIT {
        return false;
    }
    if (mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0 {
        return false;
    }
    let region_end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
    addr.saturating_add(len) <= region_end
}

pub fn matches_sig(base: usize, rva: usize, sig: &[u8]) -> bool {
    let addr = base.saturating_add(rva);
    if !readable(addr, sig.len()) {
        return false;
    }
    let slice = unsafe { core::slice::from_raw_parts(addr as *const u8, sig.len()) };
    slice == sig
}

pub fn matches_sig_or_detour(base: usize, rva: usize, sig: &[u8], prefix: usize) -> bool {
    if matches_sig(base, rva, sig) {
        return true;
    }
    let addr = base.saturating_add(rva);
    if !readable(addr, sig.len()) || sig.len() <= prefix {
        return false;
    }
    let slice = unsafe { core::slice::from_raw_parts(addr as *const u8, sig.len()) };
    (slice[0] == 0xE9 || slice[0] == 0xFF) && slice[prefix..] == sig[prefix..]
}
