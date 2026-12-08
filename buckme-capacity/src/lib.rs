#![cfg(all(windows, target_arch = "x86_64"))]

use std::ffi::c_void;
use std::io;
use std::path::PathBuf;
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

type Handle = *mut c_void;
const TITLE_IMAGE: &str = "larp-image-b99f876b74d4a77f.dll";
const CATALOG_POINTER_RVA: usize = 0x0ABB75A0;
const CURRENCY_ITEM: u32 = 0x7C407083;
const PREMIUM_SLOT: u32 = 0x33AFF5CF;
const OTHER_CHECKING_CAPACITY: u64 = 500_000;
const ORIGINAL_PREMIUM_CAPACITY: u64 = 1_500_000;
const TARGET_CHECKING_CAPACITY: u64 = 100_000_000;
const TARGET_PREMIUM_CAPACITY: u64 = TARGET_CHECKING_CAPACITY - OTHER_CHECKING_CAPACITY;
const POCKET_SLOT: u32 = 0xDFB35A06;
const CONSUMABLES: [(u32, &str, u64, u64); 2] = [
    (0x2D06662E, "Zombix", 5, 10),
    (0x11B52F05, "Adrenaline", 3, 6),
];

const ORIGINAL_SLOTS: [(u32, u64); 4] = [
    (0x006854CF, 15_000),
    (0x81CC2559, 85_000),
    (0x9E5F7B71, 400_000),
    (PREMIUM_SLOT, ORIGINAL_PREMIUM_CAPACITY),
];

const SIGNATURES: [(usize, &[u8]); 2] = [
    (
        0x00B1ED80,
        b"\x56\x57\x48\x83\xec\x28\x89\xd6\x48\x89\xcf\xe8\x80\xfb\xe1\xff",
    ),
    (
        0x01729700,
        b"\x56\x57\x48\x83\xec\x28\x89\xcf\x48\x8b\x0d\x91\xde\x48\x09",
    ),
];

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
    fn GetModuleFileNameW(module: Handle, path: *mut u16, length: u32) -> u32;
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn ReadProcessMemory(
        process: Handle,
        address: *const c_void,
        buffer: Handle,
        size: usize,
        read: *mut usize,
    ) -> i32;
    fn WriteProcessMemory(
        process: Handle,
        address: Handle,
        buffer: *const c_void,
        size: usize,
        written: *mut usize,
    ) -> i32;
}

fn read(address: usize, bytes: &mut [u8]) -> io::Result<()> {
    // Read through Windows so a not-yet-mapped catalog reports an error.
    let success = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as _,
            bytes.as_mut_ptr().cast(),
            bytes.len(),
            ptr::null_mut(),
        )
    };
    if success == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn word(address: usize) -> io::Result<usize> {
    let mut bytes = [0; 8];
    read(address, &mut bytes)?;
    Ok(usize::from_le_bytes(bytes))
}

fn half(address: usize) -> io::Result<usize> {
    let mut bytes = [0; 2];
    read(address, &mut bytes)?;
    Ok(usize::from(u16::from_le_bytes(bytes)))
}

fn catalog_items(catalog: usize) -> io::Result<Vec<u8>> {
    let items = word(catalog + 0x58)?;
    let count = half(catalog + 0x60)?;
    if items == 0 || count == 0 {
        return Err(io::Error::from(io::ErrorKind::WouldBlock));
    }
    let mut entries = vec![0; count * 0x68];
    read(items, &mut entries)?;
    Ok(entries)
}

fn item_slots(entries: &[u8], item_key: u32, expected_count: u16) -> io::Result<usize> {
    for item in entries.as_chunks::<0x68>().0 {
        let key = u32::from_le_bytes(item[0..4].try_into().unwrap());
        if key == item_key {
            let rows = usize::from_le_bytes(item[0x48..0x50].try_into().unwrap());
            let count = u16::from_le_bytes(item[0x50..0x52].try_into().unwrap());
            if rows != 0 && count == expected_count {
                return Ok(rows);
            }
            return Err(io::Error::other(format!(
                "unexpected slot count {count} for item {item_key:08x}"
            )));
        }
    }
    Err(io::Error::other(format!(
        "item {item_key:08x} missing from catalog"
    )))
}

fn pocket_row(bytes: &[u8], original: u64, target: u64) -> io::Result<(usize, u64)> {
    let mut pocket = None;
    for (index, row) in bytes.as_chunks::<16>().0.iter().enumerate() {
        let slot = u32::from_le_bytes(row[8..12].try_into().unwrap());
        if slot != POCKET_SLOT {
            continue;
        }
        let capacity = u64::from_le_bytes(row[..8].try_into().unwrap());
        if pocket.is_some() || (capacity != original && capacity != target) {
            return Err(io::Error::other(format!(
                "unexpected pocket capacity {capacity}"
            )));
        }
        pocket = Some((index * 16, capacity));
    }
    pocket.ok_or_else(|| io::Error::other("pocket slot missing"))
}

fn premium_row(bytes: &[u8]) -> io::Result<(usize, u64)> {
    let mut found = [false; ORIGINAL_SLOTS.len()];
    let mut premium = None;
    for (index, row) in bytes.as_chunks::<16>().0.iter().enumerate() {
        let slot = u32::from_le_bytes(row[8..12].try_into().unwrap());
        let value = u64::from_le_bytes(row[..8].try_into().unwrap());
        let Some(tier) = ORIGINAL_SLOTS.iter().position(|&(key, _)| key == slot) else {
            continue;
        };
        if found[tier]
            || (value != ORIGINAL_SLOTS[tier].1
                && !(slot == PREMIUM_SLOT && value == TARGET_PREMIUM_CAPACITY))
        {
            return Err(io::Error::other(format!(
                "unexpected slot {slot:08x} capacity {value}"
            )));
        }
        found[tier] = true;
        if slot == PREMIUM_SLOT {
            premium = Some((index * 16, value));
        }
    }
    if found.into_iter().all(|slot| slot) {
        return premium.ok_or_else(|| io::Error::other("missing Premium slot"));
    }
    Err(io::Error::other(
        "checking slots do not match the expected catalog",
    ))
}

fn apply(base: usize) -> io::Result<Option<String>> {
    for (rva, expected) in SIGNATURES {
        let mut observed = vec![0; expected.len()];
        read(base + rva, &mut observed)?;
        if observed != expected {
            return Err(io::Error::other(format!(
                "unexpected title code at RVA {rva:#x}"
            )));
        }
    }
    let catalog = word(base + CATALOG_POINTER_RVA)?;
    if catalog == 0 {
        return Ok(None);
    }
    let entries = match catalog_items(catalog) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(None),
        Err(error) => return Err(error),
    };
    let rows = item_slots(&entries, CURRENCY_ITEM, 24)?;
    let mut slots = [0; 24 * 16];
    read(rows, &mut slots)?;
    let (offset, capacity) = premium_row(&slots)?;
    let mut consumable_updates = Vec::with_capacity(CONSUMABLES.len());
    for (item, name, original, target) in CONSUMABLES {
        let rows = item_slots(&entries, item, 3)?;
        let mut slots = [0; 3 * 16];
        read(rows, &mut slots)?;
        let (offset, original) = pocket_row(&slots, original, target)?;
        consumable_updates.push((name, rows + offset, original, target));
    }
    if word(base + CATALOG_POINTER_RVA)? != catalog {
        return Ok(None);
    }
    let mut report = if capacity == TARGET_PREMIUM_CAPACITY {
        format!("Premium checking capacity is already {TARGET_CHECKING_CAPACITY}")
    } else {
        write_capacity(rows + offset, capacity, TARGET_PREMIUM_CAPACITY)?;
        format!(
            "Premium checking capacity changed from {} to {TARGET_CHECKING_CAPACITY}",
            capacity + OTHER_CHECKING_CAPACITY
        )
    };
    for (name, address, original, target) in consumable_updates {
        write_capacity(address, original, target)?;
        report.push_str(&format!(
            "\n{name} carrying capacity: {original} -> {target}"
        ));
    }
    Ok(Some(report))
}

fn write_capacity(address: usize, original: u64, target: u64) -> io::Result<()> {
    if word(address)? as u64 != original {
        return Err(io::Error::other("capacity changed before the write"));
    }
    if original == target {
        return Ok(());
    }
    let replacement = target.to_le_bytes();
    let mut written = 0;
    let success = unsafe {
        WriteProcessMemory(
            GetCurrentProcess(),
            address as _,
            replacement.as_ptr().cast(),
            replacement.len(),
            &mut written,
        )
    };
    if success == 0 {
        return Err(io::Error::last_os_error());
    }
    if written != replacement.len() || word(address)? as u64 != target {
        return Err(io::Error::other("capacity write did not verify"));
    }
    Ok(())
}

fn run() -> io::Result<String> {
    let module: Vec<u16> = TITLE_IMAGE.encode_utf16().chain([0]).collect();
    let deadline = Instant::now() + Duration::from_secs(600);
    while Instant::now() < deadline {
        let base = unsafe { GetModuleHandleW(module.as_ptr()) } as usize;
        if base != 0 {
            if let Some(output) = apply(base)? {
                return Ok(output);
            }
        }
        thread::sleep(Duration::from_millis(200));
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "supported title or story catalog did not load",
    ))
}

fn log_path(module: Handle) -> Option<PathBuf> {
    let mut path = vec![0; 32768];
    let length =
        unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
    if length == 0 || length >= path.len() {
        return None;
    }
    use std::os::windows::ffi::OsStringExt;
    let mut path = PathBuf::from(std::ffi::OsString::from_wide(&path[..length]));
    path.set_extension("log");
    Some(path)
}

extern "system" fn worker(module: Handle) -> u32 {
    let report = match run() {
        Ok(message) => format!("{message}\n"),
        Err(error) => format!("BuckMe Capacity: {error}\n"),
    };
    if let Some(path) = log_path(module) {
        let _ = std::fs::write(path, report);
    }
    0
}

#[no_mangle]
extern "system" fn DllMain(module: Handle, reason: u32, _reserved: Handle) -> i32 {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn story_rows() -> Vec<u8> {
        let mut bytes = Vec::new();
        for (slot, value) in ORIGINAL_SLOTS {
            bytes.extend_from_slice(&value.to_le_bytes());
            bytes.extend_from_slice(&slot.to_le_bytes());
            bytes.extend_from_slice(&[0; 4]);
        }
        bytes
    }

    #[test]
    fn locates_only_the_premium_row_and_accepts_a_previous_application() {
        let mut rows = story_rows();
        let (offset, capacity) = premium_row(&rows).unwrap();
        assert_eq!(offset, 48);
        assert_eq!(capacity, 1_500_000);

        rows[offset..offset + 8].copy_from_slice(&TARGET_PREMIUM_CAPACITY.to_le_bytes());
        assert_eq!(
            premium_row(&rows).unwrap(),
            (offset, TARGET_PREMIUM_CAPACITY)
        );
    }

    #[test]
    fn rejects_a_missing_duplicate_or_changed_slot() {
        let mut rows = story_rows();
        assert!(premium_row(&rows[..48]).is_err());
        rows.extend_from_within(48..64);
        assert!(premium_row(&rows).is_err());
        rows.truncate(64);
        rows[0..8].copy_from_slice(&16_000u64.to_le_bytes());
        assert!(premium_row(&rows).is_err());
    }

    #[test]
    fn finds_only_the_expected_consumable_pocket_slot() {
        let mut rows = [0; 32];
        rows[0..8].copy_from_slice(&5u64.to_le_bytes());
        rows[16..24].copy_from_slice(&5u64.to_le_bytes());
        rows[24..28].copy_from_slice(&POCKET_SLOT.to_le_bytes());
        assert_eq!(pocket_row(&rows, 5, 10).unwrap(), (16, 5));
        rows[16..24].copy_from_slice(&10u64.to_le_bytes());
        assert_eq!(pocket_row(&rows, 5, 10).unwrap(), (16, 10));
        assert!(pocket_row(&rows, 3, 6).is_err());
        rows[8..12].copy_from_slice(&POCKET_SLOT.to_le_bytes());
        assert!(pocket_row(&rows, 5, 10).is_err());
    }
}
