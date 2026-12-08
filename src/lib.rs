#![cfg(all(windows, target_arch = "x86_64"))]

mod capacity;
mod shop;

use std::ffi::c_void;
use std::fs::File;
use std::io::{self, Write};
use std::mem::MaybeUninit;
use std::path::PathBuf;
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

type Handle = *mut c_void;
const TITLE: &str = "larp-image-b99f876b74d4a77f.dll";
const CATALOG_POINTER_RVA: usize = 0xABB75A0;
const ADRENALINE: u32 = 0x11B52F05;
const ZOMBIX: u32 = 0x2D06662E;

#[link(name = "kernel32")]
extern "system" {
    fn CloseHandle(handle: Handle) -> i32;
    fn CreateThread(
        attributes: Handle,
        stack_size: usize,
        start: extern "system" fn(Handle) -> u32,
        argument: Handle,
        flags: u32,
        id: *mut u32,
    ) -> Handle;
    fn DisableThreadLibraryCalls(module: Handle) -> i32;
    fn GetCurrentProcess() -> Handle;
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetModuleFileNameW(module: Handle, path: *mut u16, length: u32) -> u32;
    fn ReadProcessMemory(
        process: Handle,
        address: usize,
        buffer: Handle,
        size: usize,
        transferred: *mut usize,
    ) -> i32;
    fn WriteProcessMemory(
        process: Handle,
        address: usize,
        buffer: *const c_void,
        size: usize,
        transferred: *mut usize,
    ) -> i32;
}

fn read_memory(address: usize, buffer: Handle, size: usize) -> io::Result<()> {
    let mut transferred = 0;
    let ok =
        unsafe { ReadProcessMemory(GetCurrentProcess(), address, buffer, size, &mut transferred) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if transferred != size {
        return Err(io::Error::other("short read"));
    }
    Ok(())
}

fn read_bytes(address: usize, bytes: &mut [u8]) -> io::Result<()> {
    read_memory(address, bytes.as_mut_ptr().cast(), bytes.len())
}

fn read<T: Copy>(address: usize) -> io::Result<T> {
    let mut value = MaybeUninit::<T>::uninit();
    read_memory(address, value.as_mut_ptr().cast(), size_of::<T>())?;
    Ok(unsafe { value.assume_init() })
}

fn write<T>(address: usize, value: &T) -> io::Result<()> {
    let size = size_of::<T>();
    let mut transferred = 0;
    let ok = unsafe {
        WriteProcessMemory(
            GetCurrentProcess(),
            address,
            ptr::from_ref(value).cast(),
            size,
            &mut transferred,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if transferred != size {
        return Err(io::Error::other("short write"));
    }
    Ok(())
}

fn report(
    log: &mut impl Write,
    label: &str,
    result: io::Result<Option<impl std::fmt::Display>>,
) -> bool {
    match result {
        Ok(None) => false,
        Ok(Some(message)) => {
            let _ = writeln!(log, "[{label}] {message}");
            true
        }
        Err(error) => {
            let _ = writeln!(log, "[{label}] Failed: {error}");
            true
        }
    }
}

fn run(log: &mut impl Write) {
    let name: Vec<u16> = TITLE.encode_utf16().chain([0]).collect();
    let started = Instant::now();
    let mut next_shop_check = started;
    let mut capacity_done = false;
    let mut shop_done = false;
    let _ = writeln!(log, "Waiting for the supported title and story data");
    while !(capacity_done && shop_done) {
        let now = Instant::now();
        let base = unsafe { GetModuleHandleW(name.as_ptr()) } as usize;
        if !capacity_done {
            if now.duration_since(started) >= Duration::from_secs(600) {
                let _ = writeln!(log, "[Capacity] Timed out waiting for the story catalog");
                capacity_done = true;
            } else if base != 0 {
                capacity_done = report(log, "Capacity", capacity::apply(base));
            }
        }
        if !shop_done && now >= next_shop_check {
            if now.duration_since(started) >= Duration::from_secs(900) {
                let _ = writeln!(
                    log,
                    "[Shop] Timed out waiting for the story vendor resource"
                );
                shop_done = true;
            } else if base != 0 {
                shop_done = match shop::apply(base) {
                    Ok(None) => false,
                    Ok(Some(costs)) => {
                        let _ = writeln!(
                            log,
                            "[Shop] Installed: Zombix $1000 each; adrenaline in slot 1, $5000 each"
                        );
                        report(log, "Ammo", shop::apply_ammo(costs));
                        true
                    }
                    Err(error) => report(log, "Shop", Err::<Option<&str>, _>(error)),
                };
            }
            next_shop_check = now + Duration::from_secs(1);
        }
        if !(capacity_done && shop_done) {
            thread::sleep(Duration::from_millis(200));
        }
    }
}

fn log_path(module: Handle) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut path = vec![0; 32768];
    let length =
        unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
    (length > 0 && length < path.len()).then(|| {
        PathBuf::from(std::ffi::OsString::from_wide(&path[..length])).with_extension("log")
    })
}

extern "system" fn worker(module: Handle) -> u32 {
    if let Some(mut log) = log_path(module).and_then(|path| File::create(path).ok()) {
        run(&mut log);
    } else {
        run(&mut io::sink());
    }
    0
}

#[no_mangle]
extern "system" fn DllMain(module: Handle, reason: u32, _: Handle) -> i32 {
    if reason == 1 {
        unsafe {
            DisableThreadLibraryCalls(module);
            let handle = CreateThread(ptr::null_mut(), 0, worker, module, 0, ptr::null_mut());
            if handle.is_null() {
                return 0;
            }
            CloseHandle(handle);
        }
    }
    1
}
