// CptnTrainer - a standalone in-game trainer
// Copyright (C) 2025-2026 CptnMath
//
// License: GNU Affero General Public License v3 with additional terms
// (attribution is mandatory in any reuse, including AI-generated output).
// See the LICENSE file at the repository root. This notice must not be
// removed.

//! The `winmm.dll` proxy face - the one the runners actually load:
//! vodka.exe imports `timeBeginPeriod` from winmm statically, so a copy
//! of this dll under that name beside the exe is mapped by Windows at
//! the process's birth, no mods folder and no injector needed. (The
//! `version.dll` face covers the runners that import that one instead;
//! both are the same binary.)
//!
//! Every one of the real winmm's 180 exports is here and jumps straight
//! to the genuine function: the stubs are naked jump tails, so the
//! arguments - registers and stack alike - pass through untouched
//! whatever their count, and no per-function arity had to be trusted.
//! `rax` is the caller-saved scratch the convention keeps out of the
//! argument list; rewriting it costs the call nothing. The targets are
//! resolved lazily, on the first call of any export - never in DllMain,
//! which runs under the loader's lock, where loading the real winmm
//! could deadlock the host at birth. A zeroed slot means "not yet": the
//! first call of an export detours through a small resolver that loads
//! the genuine table once, outside the lock, and every later call is
//! the bare jump. An export the resolution somehow missed lands on a
//! zero-answer stub - a failed call, never a crash.

use std::sync::atomic::{AtomicUsize, Ordering};

/// The real winmm's exports, resolved once on the first call -
/// index-aligned to `NAMES`. A zeroed slot is a table never resolved:
/// the stubs detour through the resolver then.
static TARGETS: [AtomicUsize; 180] = [const { AtomicUsize::new(0) }; 180];

/// The resolution's state machine: 0 untouched, 1 resolving, 2 done.
/// The first call of any export flips it; concurrent first calls spin
/// the one resolution out rather than load twice.
static RESOLVING: AtomicUsize = AtomicUsize::new(0);

/// The export names as the system dll has them, NUL-ended, same order.
const NAMES: [&[u8]; 180] = [
    b"CloseDriver\0",
    b"DefDriverProc\0",
    b"DriverCallback\0",
    b"DrvGetModuleHandle\0",
    b"GetDriverModuleHandle\0",
    b"OpenDriver\0",
    b"PlaySound\0",
    b"PlaySoundA\0",
    b"PlaySoundW\0",
    b"SendDriverMessage\0",
    b"WOWAppExit\0",
    b"auxGetDevCapsA\0",
    b"auxGetDevCapsW\0",
    b"auxGetNumDevs\0",
    b"auxGetVolume\0",
    b"auxOutMessage\0",
    b"auxSetVolume\0",
    b"joyConfigChanged\0",
    b"joyGetDevCapsA\0",
    b"joyGetDevCapsW\0",
    b"joyGetNumDevs\0",
    b"joyGetPos\0",
    b"joyGetPosEx\0",
    b"joyGetThreshold\0",
    b"joyReleaseCapture\0",
    b"joySetCapture\0",
    b"joySetThreshold\0",
    b"mciDriverNotify\0",
    b"mciDriverYield\0",
    b"mciExecute\0",
    b"mciFreeCommandResource\0",
    b"mciGetCreatorTask\0",
    b"mciGetDeviceIDA\0",
    b"mciGetDeviceIDFromElementIDA\0",
    b"mciGetDeviceIDFromElementIDW\0",
    b"mciGetDeviceIDW\0",
    b"mciGetDriverData\0",
    b"mciGetErrorStringA\0",
    b"mciGetErrorStringW\0",
    b"mciGetYieldProc\0",
    b"mciLoadCommandResource\0",
    b"mciSendCommandA\0",
    b"mciSendCommandW\0",
    b"mciSendStringA\0",
    b"mciSendStringW\0",
    b"mciSetDriverData\0",
    b"mciSetYieldProc\0",
    b"midiConnect\0",
    b"midiDisconnect\0",
    b"midiInAddBuffer\0",
    b"midiInClose\0",
    b"midiInGetDevCapsA\0",
    b"midiInGetDevCapsW\0",
    b"midiInGetErrorTextA\0",
    b"midiInGetErrorTextW\0",
    b"midiInGetID\0",
    b"midiInGetNumDevs\0",
    b"midiInMessage\0",
    b"midiInOpen\0",
    b"midiInPrepareHeader\0",
    b"midiInReset\0",
    b"midiInStart\0",
    b"midiInStop\0",
    b"midiInUnprepareHeader\0",
    b"midiOutCacheDrumPatches\0",
    b"midiOutCachePatches\0",
    b"midiOutClose\0",
    b"midiOutGetDevCapsA\0",
    b"midiOutGetDevCapsW\0",
    b"midiOutGetErrorTextA\0",
    b"midiOutGetErrorTextW\0",
    b"midiOutGetID\0",
    b"midiOutGetNumDevs\0",
    b"midiOutGetVolume\0",
    b"midiOutLongMsg\0",
    b"midiOutMessage\0",
    b"midiOutOpen\0",
    b"midiOutPrepareHeader\0",
    b"midiOutReset\0",
    b"midiOutSetVolume\0",
    b"midiOutShortMsg\0",
    b"midiOutUnprepareHeader\0",
    b"midiStreamClose\0",
    b"midiStreamOpen\0",
    b"midiStreamOut\0",
    b"midiStreamPause\0",
    b"midiStreamPosition\0",
    b"midiStreamProperty\0",
    b"midiStreamRestart\0",
    b"midiStreamStop\0",
    b"mixerClose\0",
    b"mixerGetControlDetailsA\0",
    b"mixerGetControlDetailsW\0",
    b"mixerGetDevCapsA\0",
    b"mixerGetDevCapsW\0",
    b"mixerGetID\0",
    b"mixerGetLineControlsA\0",
    b"mixerGetLineControlsW\0",
    b"mixerGetLineInfoA\0",
    b"mixerGetLineInfoW\0",
    b"mixerGetNumDevs\0",
    b"mixerMessage\0",
    b"mixerOpen\0",
    b"mixerSetControlDetails\0",
    b"mmDrvInstall\0",
    b"mmGetCurrentTask\0",
    b"mmTaskBlock\0",
    b"mmTaskCreate\0",
    b"mmTaskSignal\0",
    b"mmTaskYield\0",
    b"mmioAdvance\0",
    b"mmioAscend\0",
    b"mmioClose\0",
    b"mmioCreateChunk\0",
    b"mmioDescend\0",
    b"mmioFlush\0",
    b"mmioGetInfo\0",
    b"mmioInstallIOProcA\0",
    b"mmioInstallIOProcW\0",
    b"mmioOpenA\0",
    b"mmioOpenW\0",
    b"mmioRead\0",
    b"mmioRenameA\0",
    b"mmioRenameW\0",
    b"mmioSeek\0",
    b"mmioSendMessage\0",
    b"mmioSetBuffer\0",
    b"mmioSetInfo\0",
    b"mmioStringToFOURCCA\0",
    b"mmioStringToFOURCCW\0",
    b"mmioWrite\0",
    b"mmsystemGetVersion\0",
    b"sndPlaySoundA\0",
    b"sndPlaySoundW\0",
    b"timeBeginPeriod\0",
    b"timeEndPeriod\0",
    b"timeGetDevCaps\0",
    b"timeGetSystemTime\0",
    b"timeGetTime\0",
    b"timeKillEvent\0",
    b"timeSetEvent\0",
    b"waveInAddBuffer\0",
    b"waveInClose\0",
    b"waveInGetDevCapsA\0",
    b"waveInGetDevCapsW\0",
    b"waveInGetErrorTextA\0",
    b"waveInGetErrorTextW\0",
    b"waveInGetID\0",
    b"waveInGetNumDevs\0",
    b"waveInGetPosition\0",
    b"waveInMessage\0",
    b"waveInOpen\0",
    b"waveInPrepareHeader\0",
    b"waveInReset\0",
    b"waveInStart\0",
    b"waveInStop\0",
    b"waveInUnprepareHeader\0",
    b"waveOutBreakLoop\0",
    b"waveOutClose\0",
    b"waveOutGetDevCapsA\0",
    b"waveOutGetDevCapsW\0",
    b"waveOutGetErrorTextA\0",
    b"waveOutGetErrorTextW\0",
    b"waveOutGetID\0",
    b"waveOutGetNumDevs\0",
    b"waveOutGetPitch\0",
    b"waveOutGetPlaybackRate\0",
    b"waveOutGetPosition\0",
    b"waveOutGetVolume\0",
    b"waveOutMessage\0",
    b"waveOutOpen\0",
    b"waveOutPause\0",
    b"waveOutPrepareHeader\0",
    b"waveOutReset\0",
    b"waveOutRestart\0",
    b"waveOutSetPitch\0",
    b"waveOutSetPlaybackRate\0",
    b"waveOutSetVolume\0",
    b"waveOutUnprepareHeader\0",
    b"waveOutWrite\0",];

/// The fallback's answer: zero, in the way every one of these returns
/// it. Never actually unresolved in practice - the real winmm is a
/// guarantee of the system - but a miss must read as a failed call,
/// not as a jump to nowhere.
#[unsafe(naked)]
unsafe extern "system" fn unanswered() {
    core::arch::naked_asm!(
        "xor eax, eax",
        "ret",
    );
}

/// What a zeroed slot detours through: resolves the whole table once -
/// outside the loader's lock, on the export's first call - and answers
/// this export's target. Called from the naked stubs by win64
/// convention; `ecx`'s write zeroed the upper half already.
#[unsafe(no_mangle)]
unsafe extern "C" fn resolve_and_get(index: usize) -> usize {
    resolve();
    TARGETS[index].load(Ordering::Relaxed)
}

/// Resolves the real winmm once, from `System32` by absolute path -
/// the bare name would find this very module again. Runs on the first
/// export call, never in DllMain: under the loader's lock this very
/// `LoadLibraryW` could deadlock the host's birth. winmm's own
/// dependencies are the system's everyday dlls, already mapped in every
/// process, so the load is a shallow one. Idempotent and race-safe.
pub(crate) fn resolve() {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    loop {
        match RESOLVING.compare_exchange(0, 1, Ordering::Acquire, Ordering::Acquire) {
            Ok(_) => break,
            Err(2) => return,
            Err(_) => std::hint::spin_loop(),
        }
    }
    // No prefill: a slot is written exactly once, with its terminal
    // value - the genuine export's address, or `unanswered` when that
    // export genuinely cannot resolve. That is what makes the stubs'
    // unlocked fast path sound: a nonzero slot is always a finished,
    // correct answer, and a zero one means "not yet" - never a
    // half-resolved table.
    let fallback = unanswered as *const () as usize;
    let mut module = std::ptr::null_mut();
    if let Some(me) = crate::current_module_path() {
        if let Some(dir) = me.parent() {
            let orig = dir.join("winmm.orig.dll");
            if orig.is_file() {
                if crate::is_any_sor_binary(&orig) {
                    crate::runtime_log("winmm_proxy: skipping winmm.orig.dll because it is a SOR binary (preventing recursion)");
                } else {
                    use windows_sys::Win32::System::LibraryLoader::{LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
                    let w: Vec<u16> = orig
                        .as_os_str()
                        .to_string_lossy()
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    module = unsafe { LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
                    crate::runtime_log(&format!("winmm_proxy: chain-load winmm.orig.dll -> handle={module:?}"));
                }
            }
        }
    }
    if module.is_null() {
        let mut dir = [0u16; 260];
        let len = unsafe { GetSystemDirectoryW(dir.as_mut_ptr(), dir.len() as u32) } as usize;
        if len != 0 && len < dir.len() {
            let mut path = dir[..len].to_vec();
            for c in "\\winmm.dll\0".encode_utf16() {
                path.push(c);
            }
            module = unsafe { LoadLibraryW(path.as_ptr()) };
        }
    }
    if module.is_null() {
        // The system's winmm cannot be had at all - every export is a
        // terminal failure, answered as such.
        for slot in &TARGETS {
            slot.store(fallback, Ordering::Relaxed);
        }
    } else {
        for (index, name) in NAMES.iter().enumerate() {
            // SAFETY: the module is the genuine winmm, the name one of
            // its exports; a miss is that export's terminal failure.
            let at = unsafe { GetProcAddress(module as _, name.as_ptr()) }
                .map_or(fallback, |p| p as usize);
            TARGETS[index].store(at, Ordering::Relaxed);
        }
    }
    RESOLVING.store(2, Ordering::Release);
}

/// One jump tail per export: the target out of the table, then the
/// jump. A zeroed slot is a table never resolved - the slow path then
/// resolves it once (outside the loader's lock, which a DllMain-time
/// resolution would have had to hold) and jumps on. The argument
/// registers are saved across the resolution: the caller's arguments
/// are the forward's whole payload and nothing of them may be lost.
macro_rules! stub {
    ($name:ident, $idx:literal, $num:literal) => {
        #[unsafe(naked)]
        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $name() {
            core::arch::naked_asm!(
                "lea rax, [rip + {sym}]",
                "mov rax, qword ptr [rax + {idx}]",
                "test rax, rax",
                "jz 2f",
                "jmp rax",
                "2:",
                "sub rsp, 0x48",
                "mov qword ptr [rsp+0x20], rcx",
                "mov qword ptr [rsp+0x28], rdx",
                "mov qword ptr [rsp+0x30], r8",
                "mov qword ptr [rsp+0x38], r9",
                "mov ecx, {num}",
                "call {resolve}",
                "mov rcx, qword ptr [rsp+0x20]",
                "mov rdx, qword ptr [rsp+0x28]",
                "mov r8, qword ptr [rsp+0x30]",
                "mov r9, qword ptr [rsp+0x38]",
                "add rsp, 0x48",
                "jmp rax",
                sym = sym TARGETS,
                idx = const $idx,
                num = const $num,
                resolve = sym resolve_and_get,
            );
        }
    };
}

stub!(vp_CloseDriver, 0, 0);
stub!(vp_DefDriverProc, 8, 1);
stub!(vp_DriverCallback, 16, 2);
stub!(vp_DrvGetModuleHandle, 24, 3);
stub!(vp_GetDriverModuleHandle, 32, 4);
stub!(vp_OpenDriver, 40, 5);
stub!(vp_PlaySound, 48, 6);
stub!(vp_PlaySoundA, 56, 7);
stub!(vp_PlaySoundW, 64, 8);
stub!(vp_SendDriverMessage, 72, 9);
stub!(vp_WOWAppExit, 80, 10);
stub!(vp_auxGetDevCapsA, 88, 11);
stub!(vp_auxGetDevCapsW, 96, 12);
stub!(vp_auxGetNumDevs, 104, 13);
stub!(vp_auxGetVolume, 112, 14);
stub!(vp_auxOutMessage, 120, 15);
stub!(vp_auxSetVolume, 128, 16);
stub!(vp_joyConfigChanged, 136, 17);
stub!(vp_joyGetDevCapsA, 144, 18);
stub!(vp_joyGetDevCapsW, 152, 19);
stub!(vp_joyGetNumDevs, 160, 20);
stub!(vp_joyGetPos, 168, 21);
stub!(vp_joyGetPosEx, 176, 22);
stub!(vp_joyGetThreshold, 184, 23);
stub!(vp_joyReleaseCapture, 192, 24);
stub!(vp_joySetCapture, 200, 25);
stub!(vp_joySetThreshold, 208, 26);
stub!(vp_mciDriverNotify, 216, 27);
stub!(vp_mciDriverYield, 224, 28);
stub!(vp_mciExecute, 232, 29);
stub!(vp_mciFreeCommandResource, 240, 30);
stub!(vp_mciGetCreatorTask, 248, 31);
stub!(vp_mciGetDeviceIDA, 256, 32);
stub!(vp_mciGetDeviceIDFromElementIDA, 264, 33);
stub!(vp_mciGetDeviceIDFromElementIDW, 272, 34);
stub!(vp_mciGetDeviceIDW, 280, 35);
stub!(vp_mciGetDriverData, 288, 36);
stub!(vp_mciGetErrorStringA, 296, 37);
stub!(vp_mciGetErrorStringW, 304, 38);
stub!(vp_mciGetYieldProc, 312, 39);
stub!(vp_mciLoadCommandResource, 320, 40);
stub!(vp_mciSendCommandA, 328, 41);
stub!(vp_mciSendCommandW, 336, 42);
stub!(vp_mciSendStringA, 344, 43);
stub!(vp_mciSendStringW, 352, 44);
stub!(vp_mciSetDriverData, 360, 45);
stub!(vp_mciSetYieldProc, 368, 46);
stub!(vp_midiConnect, 376, 47);
stub!(vp_midiDisconnect, 384, 48);
stub!(vp_midiInAddBuffer, 392, 49);
stub!(vp_midiInClose, 400, 50);
stub!(vp_midiInGetDevCapsA, 408, 51);
stub!(vp_midiInGetDevCapsW, 416, 52);
stub!(vp_midiInGetErrorTextA, 424, 53);
stub!(vp_midiInGetErrorTextW, 432, 54);
stub!(vp_midiInGetID, 440, 55);
stub!(vp_midiInGetNumDevs, 448, 56);
stub!(vp_midiInMessage, 456, 57);
stub!(vp_midiInOpen, 464, 58);
stub!(vp_midiInPrepareHeader, 472, 59);
stub!(vp_midiInReset, 480, 60);
stub!(vp_midiInStart, 488, 61);
stub!(vp_midiInStop, 496, 62);
stub!(vp_midiInUnprepareHeader, 504, 63);
stub!(vp_midiOutCacheDrumPatches, 512, 64);
stub!(vp_midiOutCachePatches, 520, 65);
stub!(vp_midiOutClose, 528, 66);
stub!(vp_midiOutGetDevCapsA, 536, 67);
stub!(vp_midiOutGetDevCapsW, 544, 68);
stub!(vp_midiOutGetErrorTextA, 552, 69);
stub!(vp_midiOutGetErrorTextW, 560, 70);
stub!(vp_midiOutGetID, 568, 71);
stub!(vp_midiOutGetNumDevs, 576, 72);
stub!(vp_midiOutGetVolume, 584, 73);
stub!(vp_midiOutLongMsg, 592, 74);
stub!(vp_midiOutMessage, 600, 75);
stub!(vp_midiOutOpen, 608, 76);
stub!(vp_midiOutPrepareHeader, 616, 77);
stub!(vp_midiOutReset, 624, 78);
stub!(vp_midiOutSetVolume, 632, 79);
stub!(vp_midiOutShortMsg, 640, 80);
stub!(vp_midiOutUnprepareHeader, 648, 81);
stub!(vp_midiStreamClose, 656, 82);
stub!(vp_midiStreamOpen, 664, 83);
stub!(vp_midiStreamOut, 672, 84);
stub!(vp_midiStreamPause, 680, 85);
stub!(vp_midiStreamPosition, 688, 86);
stub!(vp_midiStreamProperty, 696, 87);
stub!(vp_midiStreamRestart, 704, 88);
stub!(vp_midiStreamStop, 712, 89);
stub!(vp_mixerClose, 720, 90);
stub!(vp_mixerGetControlDetailsA, 728, 91);
stub!(vp_mixerGetControlDetailsW, 736, 92);
stub!(vp_mixerGetDevCapsA, 744, 93);
stub!(vp_mixerGetDevCapsW, 752, 94);
stub!(vp_mixerGetID, 760, 95);
stub!(vp_mixerGetLineControlsA, 768, 96);
stub!(vp_mixerGetLineControlsW, 776, 97);
stub!(vp_mixerGetLineInfoA, 784, 98);
stub!(vp_mixerGetLineInfoW, 792, 99);
stub!(vp_mixerGetNumDevs, 800, 100);
stub!(vp_mixerMessage, 808, 101);
stub!(vp_mixerOpen, 816, 102);
stub!(vp_mixerSetControlDetails, 824, 103);
stub!(vp_mmDrvInstall, 832, 104);
stub!(vp_mmGetCurrentTask, 840, 105);
stub!(vp_mmTaskBlock, 848, 106);
stub!(vp_mmTaskCreate, 856, 107);
stub!(vp_mmTaskSignal, 864, 108);
stub!(vp_mmTaskYield, 872, 109);
stub!(vp_mmioAdvance, 880, 110);
stub!(vp_mmioAscend, 888, 111);
stub!(vp_mmioClose, 896, 112);
stub!(vp_mmioCreateChunk, 904, 113);
stub!(vp_mmioDescend, 912, 114);
stub!(vp_mmioFlush, 920, 115);
stub!(vp_mmioGetInfo, 928, 116);
stub!(vp_mmioInstallIOProcA, 936, 117);
stub!(vp_mmioInstallIOProcW, 944, 118);
stub!(vp_mmioOpenA, 952, 119);
stub!(vp_mmioOpenW, 960, 120);
stub!(vp_mmioRead, 968, 121);
stub!(vp_mmioRenameA, 976, 122);
stub!(vp_mmioRenameW, 984, 123);
stub!(vp_mmioSeek, 992, 124);
stub!(vp_mmioSendMessage, 1000, 125);
stub!(vp_mmioSetBuffer, 1008, 126);
stub!(vp_mmioSetInfo, 1016, 127);
stub!(vp_mmioStringToFOURCCA, 1024, 128);
stub!(vp_mmioStringToFOURCCW, 1032, 129);
stub!(vp_mmioWrite, 1040, 130);
stub!(vp_mmsystemGetVersion, 1048, 131);
stub!(vp_sndPlaySoundA, 1056, 132);
stub!(vp_sndPlaySoundW, 1064, 133);
stub!(vp_timeBeginPeriod, 1072, 134);
stub!(vp_timeEndPeriod, 1080, 135);
stub!(vp_timeGetDevCaps, 1088, 136);
stub!(vp_timeGetSystemTime, 1096, 137);
stub!(vp_timeGetTime, 1104, 138);
stub!(vp_timeKillEvent, 1112, 139);
stub!(vp_timeSetEvent, 1120, 140);
stub!(vp_waveInAddBuffer, 1128, 141);
stub!(vp_waveInClose, 1136, 142);
stub!(vp_waveInGetDevCapsA, 1144, 143);
stub!(vp_waveInGetDevCapsW, 1152, 144);
stub!(vp_waveInGetErrorTextA, 1160, 145);
stub!(vp_waveInGetErrorTextW, 1168, 146);
stub!(vp_waveInGetID, 1176, 147);
stub!(vp_waveInGetNumDevs, 1184, 148);
stub!(vp_waveInGetPosition, 1192, 149);
stub!(vp_waveInMessage, 1200, 150);
stub!(vp_waveInOpen, 1208, 151);
stub!(vp_waveInPrepareHeader, 1216, 152);
stub!(vp_waveInReset, 1224, 153);
stub!(vp_waveInStart, 1232, 154);
stub!(vp_waveInStop, 1240, 155);
stub!(vp_waveInUnprepareHeader, 1248, 156);
stub!(vp_waveOutBreakLoop, 1256, 157);
stub!(vp_waveOutClose, 1264, 158);
stub!(vp_waveOutGetDevCapsA, 1272, 159);
stub!(vp_waveOutGetDevCapsW, 1280, 160);
stub!(vp_waveOutGetErrorTextA, 1288, 161);
stub!(vp_waveOutGetErrorTextW, 1296, 162);
stub!(vp_waveOutGetID, 1304, 163);
stub!(vp_waveOutGetNumDevs, 1312, 164);
stub!(vp_waveOutGetPitch, 1320, 165);
stub!(vp_waveOutGetPlaybackRate, 1328, 166);
stub!(vp_waveOutGetPosition, 1336, 167);
stub!(vp_waveOutGetVolume, 1344, 168);
stub!(vp_waveOutMessage, 1352, 169);
stub!(vp_waveOutOpen, 1360, 170);
stub!(vp_waveOutPause, 1368, 171);
stub!(vp_waveOutPrepareHeader, 1376, 172);
stub!(vp_waveOutReset, 1384, 173);
stub!(vp_waveOutRestart, 1392, 174);
stub!(vp_waveOutSetPitch, 1400, 175);
stub!(vp_waveOutSetPlaybackRate, 1408, 176);
stub!(vp_waveOutSetVolume, 1416, 177);
stub!(vp_waveOutUnprepareHeader, 1424, 178);
stub!(vp_waveOutWrite, 1432, 179);
// The naked forwarding machinery, proven end to end: the stubs resolve
// the real winmm on first use - outside any loader lock in this test
// process - and forward arguments and results exactly. A misaligned
// resolver stack or a clobbered register fails these loudly, which is
// the point of running them on every build.
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn lazy_resolution_forwards_time_get_time() {
        // SAFETY: the stub is the export's naked trampoline; the real
        // timeGetTime answers the system's tick count, never 0 after
        // boot — and the forward must not crash or corrupt the call.
        let first = unsafe {
            let f: unsafe extern "system" fn() -> u32 =
                std::mem::transmute(vp_timeGetTime as *const ());
            f()
        };
        // A second call is the fast path through the now-filled table.
        let second = unsafe {
            let f: unsafe extern "system" fn() -> u32 =
                std::mem::transmute(vp_timeGetTime as *const ());
            f()
        };
        assert!(first != 0, "timeGetTime answered 0 — the forward is broken");
        assert!(second >= first, "the tick never goes backwards");
        // The table is really filled: the slot holds winmm's address,
        // not zero and not the unanswered fallback.
        let slot = TARGETS[138].load(Ordering::Relaxed);
        assert!(slot != 0, "the table slot stayed zero");
        assert!(
            slot != unanswered as *const () as usize,
            "timeGetTime fell back to unanswered — the real winmm was not resolved"
        );
    }

    #[test]
    fn arguments_pass_through_untouched() {
        // timeGetDevCaps(rcx = out ptr, rdx = struct size) is a pure
        // query — the forward proves the argument registers and the
        // returned write-through-pointer all at once, deterministically,
        // unlike the begin/end period pair whose matching semantics
        // depend on call history.
        #[repr(C)]
        #[derive(PartialEq, Debug)]
        struct TimeCaps {
            period_min: u32,
            period_max: u32,
        }
        unsafe {
            let caps_fn: unsafe extern "system" fn(*mut TimeCaps, u32) -> u32 =
                std::mem::transmute(vp_timeGetDevCaps as *const ());
            let real = real_proc_for_test("timeGetDevCaps");
            assert!(real != 0);
            let real_fn: unsafe extern "system" fn(*mut TimeCaps, u32) -> u32 =
                std::mem::transmute(real);
            let mut ours = TimeCaps { period_min: 0, period_max: 0 };
            let mut theirs = TimeCaps { period_min: 0, period_max: 0 };
            let rc_ours = caps_fn(&mut ours, 8);
            let rc_theirs = real_fn(&mut theirs, 8);
            assert_eq!(rc_ours, rc_theirs, "return codes differ");
            assert_eq!(rc_ours, 0, "timeGetDevCaps failed");
            assert_eq!(ours, theirs, "the forwarded call filled different caps");
            assert!(ours.period_min != 0, "the out-pointer write never landed");
        }
    }

    /// The real winmm's export by name, through the test's own load —
    /// independent of the table the stubs fill.
    fn real_proc_for_test(name: &str) -> usize {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
        unsafe {
            let mut dir = [0u16; 260];
            let len = GetSystemDirectoryW(dir.as_mut_ptr(), dir.len() as u32) as usize;
            assert!(len != 0 && len < dir.len());
            let mut path = dir[..len].to_vec();
            for c in "\\winmm.dll\0".encode_utf16() {
                path.push(c);
            }
            let module = LoadLibraryW(path.as_ptr());
            assert!(!module.is_null());
            let mut cname = name.as_bytes().to_vec();
            cname.push(0);
            GetProcAddress(module as _, cname.as_ptr()).map_or(0, |p| p as usize)
        }
    }
}
