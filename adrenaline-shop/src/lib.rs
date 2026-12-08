#![cfg(all(windows, target_arch = "x86_64"))]

use std::ffi::c_void;
use std::fs::File;
use std::io::{self, Write};
use std::mem::{size_of, MaybeUninit};
use std::path::PathBuf;
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

type Handle = *mut c_void;
const TITLE: &str = "larp-image-b99f876b74d4a77f.dll";
const CATALOG_RVA: usize = 0xABB75A0;
const COST_RVA: usize = 0xABB9AA8;
const COST_LOOKUP_RVA: usize = 0x01906B90;
const COST_SIGNATURE: [u8; 24] = *b"\x41\x57\x41\x56\x41\x55\x41\x54\x56\x57\x55\x53\x48\x81\xec\xc8\x00\x00\x00\x44\x89\x4c\x24\x50";
const RESOURCE_MAGIC: [u8; 16] = *b"PSIN\x00\x0a\x16\xe0\x8b\x3e\xaf\xcb\x40\x00\x00\x00";
const RANGE: usize = 24 * 1024 * 1024;
const ALIGNMENT: usize = 65536;
const GROUP_OFFSET: usize = 0x95ED0;
const STOCK_OFFSET: usize = 0x34B28;
const REVERSE_GROUP_OFFSET: usize = 0x7CC90;
const REVERSE_ITEMS_OFFSET: usize = 0x62F10;
const GROUP: u32 = 0x324D1FFB;
const ITEM_KIND: u32 = 0xD3B360C4;
const ADRENALINE: u32 = 0x11B52F05;
const CASH: u32 = 0x7C407083;
const SHOP_COST: u32 = 0xC96FEC6B;
const PRICE: u32 = 1000;
const STOCK: [u32; 6] = [
    0x2D06662E, 0xDBECA8C0, 0x2C9435B6, 0x3C9C3511, 0xA1DE5A95, 0x98C9086D,
];

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct Array {
    data: usize,
    count: u16,
    capacity: u16,
    padding: u32,
}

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

fn read<T: Copy>(address: usize) -> io::Result<T> {
    let mut value = MaybeUninit::<T>::uninit();
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address,
            value.as_mut_ptr().cast(),
            size_of::<T>(),
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { value.assume_init() })
}

fn write<T>(address: usize, value: &T) -> io::Result<()> {
    let mut transferred = 0;
    let ok = unsafe {
        WriteProcessMemory(
            GetCurrentProcess(),
            address,
            ptr::from_ref(value).cast(),
            size_of::<T>(),
            &mut transferred,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if transferred != size_of::<T>() {
        return Err(io::Error::other("short write"));
    }
    Ok(())
}

fn locate_resource(costs: usize, catalog: usize) -> Option<usize> {
    for root in [costs, catalog] {
        let center = root & !(ALIGNMENT - 1);
        for address in (center.saturating_sub(RANGE)..center + RANGE).step_by(ALIGNMENT) {
            if read::<[u8; 16]>(address).ok() == Some(RESOURCE_MAGIC)
                && read::<[u32; 2]>(address + GROUP_OFFSET).ok() == Some([GROUP, 0x91B9F983])
                && read::<usize>(address + GROUP_OFFSET + 40).ok() == Some(address + STOCK_OFFSET)
                && read::<usize>(address + REVERSE_GROUP_OFFSET + 8).ok()
                    == Some(address + REVERSE_ITEMS_OFFSET)
            {
                return Some(address);
            }
        }
    }
    None
}

fn price_address(registry: usize) -> io::Result<usize> {
    let items = read::<Array>(registry + 0x30)?;
    let (mut start, mut end) = (0, usize::from(items.count));
    while start < end {
        let middle = (start + end) / 2;
        let row = items.data + middle * 40;
        match read::<u32>(row)?.cmp(&ADRENALINE) {
            std::cmp::Ordering::Less => start = middle + 1,
            std::cmp::Ordering::Greater => end = middle,
            std::cmp::Ordering::Equal => {
                let methods = read::<Array>(row + 24)?;
                if methods.count != 1 || read::<[u32; 2]>(methods.data)? != [SHOP_COST, 1] {
                    break;
                }
                let currency = read::<Array>(methods.data + 16)?;
                if currency.count == 1 && read::<[u32; 2]>(currency.data)? == [CASH, 8] {
                    return Ok(currency.data + 4);
                }
                break;
            }
        }
    }
    Err(io::Error::other("unexpected adrenaline price record"))
}

fn install(resource: usize, costs: usize) -> io::Result<()> {
    let stock_header = resource + GROUP_OFFSET + 40;
    let reverse_header = resource + REVERSE_GROUP_OFFSET + 8;
    let stock = read::<Array>(stock_header)?;
    let reverse = read::<Array>(reverse_header)?;
    if stock
        != (Array {
            data: resource + STOCK_OFFSET,
            count: 6,
            capacity: 6,
            padding: 0,
        })
        || reverse
            != (Array {
                data: resource + REVERSE_ITEMS_OFFSET,
                count: 64,
                capacity: 64,
                padding: 0,
            })
        || read::<u32>(resource + REVERSE_GROUP_OFFSET)? != 0x926C187C
    {
        return Err(io::Error::other("unexpected vendor array headers"));
    }
    let stock_rows = read::<[[u32; 6]; 6]>(stock.data)?;
    let reverse_rows = read::<[[u32; 2]; 64]>(reverse.data)?;
    let indexed_stock = [STOCK[2], STOCK[0], STOCK[3], STOCK[5], STOCK[1]];
    if stock_rows.map(|row| row[0]) != STOCK
        || stock_rows
            .iter()
            .any(|row| row[1..] != [ITEM_KIND, 0, 0, 0, 0])
        || !reverse_rows.windows(2).all(|pair| pair[0][0] < pair[1][0])
        || reverse_rows.iter().any(|row| row[0] == ADRENALINE)
        || !reverse_rows
            .iter()
            .filter(|row| row[1] == GROUP)
            .map(|row| row[0])
            .eq(indexed_stock)
    {
        return Err(io::Error::other("unexpected vendor stock"));
    }
    let price = price_address(costs)?;
    let mut new_stock = Box::new([[0; 6]; 7]);
    new_stock[0] = [ADRENALINE, ITEM_KIND, 0, 0, 0, 0];
    new_stock[1..].copy_from_slice(&stock_rows);
    let insert = reverse_rows.partition_point(|row| row[0] < ADRENALINE);
    let mut new_reverse = Box::new([[0; 2]; 65]);
    new_reverse[..insert].copy_from_slice(&reverse_rows[..insert]);
    new_reverse[insert] = [ADRENALINE, GROUP];
    new_reverse[insert + 1..].copy_from_slice(&reverse_rows[insert..]);

    // The title keeps these level data arrays for the life of the process.
    let new_stock = Array {
        data: Box::leak(new_stock).as_ptr() as usize,
        count: 7,
        capacity: 7,
        padding: 0,
    };
    let new_reverse = Array {
        data: Box::leak(new_reverse).as_ptr() as usize,
        count: 65,
        capacity: 65,
        padding: 0,
    };
    let result = (|| {
        write(price, &PRICE)?;
        write(reverse_header, &new_reverse)?;
        write(stock_header, &new_stock)?;
        if read::<Array>(stock_header)? != new_stock
            || read::<Array>(reverse_header)? != new_reverse
            || read::<u32>(price)? != PRICE
        {
            return Err(io::Error::other("vendor changes failed verification"));
        }
        Ok(())
    })();
    if result.is_err() {
        write(stock_header, &stock)?;
        write(reverse_header, &reverse)?;
        write(price, &8u32)?;
    }
    result
}

fn run(log: &mut File) -> io::Result<()> {
    let name: Vec<u16> = TITLE.encode_utf16().chain([0]).collect();
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(900) {
        let title = unsafe { GetModuleHandleW(name.as_ptr()) } as usize;
        if title != 0 {
            if read::<[u8; 24]>(title + COST_LOOKUP_RVA)? != COST_SIGNATURE {
                return Err(io::Error::other("unsupported title signature"));
            }
            let costs = read::<usize>(title + COST_RVA)?;
            let catalog = read::<usize>(title + CATALOG_RVA)?;
            if costs != 0 && catalog != 0 {
                if let Some(resource) = locate_resource(costs, catalog) {
                    install(resource, costs)?;
                    return writeln!(
                        log,
                        "Installed: adrenaline in slot 1, $1000 each (6 -> 7 stock entries)"
                    );
                }
            }
        }
        thread::sleep(Duration::from_secs(1));
    }
    Err(io::Error::other(
        "story vendor resource did not load within 15 minutes",
    ))
}

fn module_path(module: Handle) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut path = [0u16; 32768];
    let length =
        unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
    (length > 0 && length < path.len())
        .then(|| PathBuf::from(std::ffi::OsString::from_wide(&path[..length])))
}

extern "system" fn worker(module: Handle) -> u32 {
    if let Some(path) = module_path(module) {
        if let Ok(mut log) = File::create(path.with_extension("log")) {
            let _ = writeln!(log, "Waiting for the story vendor resource");
            if let Err(error) = run(&mut log) {
                let _ = writeln!(log, "Installation failed: {error}");
            }
        }
    }
    0
}

#[no_mangle]
extern "system" fn DllMain(module: Handle, reason: u32, _: Handle) -> i32 {
    if reason == 1 {
        let handle =
            unsafe { CreateThread(ptr::null_mut(), 0, worker, module, 0, ptr::null_mut()) };
        if handle.is_null() {
            return 0;
        }
        unsafe { CloseHandle(handle) };
    }
    1
}
