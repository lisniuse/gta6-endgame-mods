use std::io;

use crate::{read, write, ADRENALINE, CATALOG_POINTER_RVA, ZOMBIX};

#[cfg(test)]
mod tests;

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
const CASH: u32 = 0x7C407083;
const SHOP_COST: u32 = 0xC96FEC6B;
const PRICE_CHANGES: [(u32, u32, u32); 2] = [(ZOMBIX, 15, 1000), (ADRENALINE, 8, 5000)];
const AMMO_PACKS: [(u32, u32, u32); 9] = [
    (0x743D4F54, 50, 24),   // Pistol
    (0x64356159, 50, 32),   // Revolver
    (0x6C7D23B8, 50, 28),   // SMG
    (0x90083D3B, 10, 15),   // Shotgun
    (0x0D05319F, 30, 22),   // Assault rifle
    (0x7BCB8955, 30, 36),   // Tactical rifle
    (0x0FBFDA6F, 50, 20),   // Small game rifle
    (0x4C98087B, 20, 45),   // Sniper rifle
    (0x6AA1343F, 100, 260), // Machine gun
];
const STOCK: [u32; 6] = [
    ZOMBIX, 0xDBECA8C0, 0x2C9435B6, 0x3C9C3511, 0xA1DE5A95, 0x98C9086D,
];

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct Array {
    data: usize,
    count: u16,
    capacity: u16,
    padding: u32,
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

fn price_address(registry: usize, item: u32, pack_size: u32, original: u32) -> io::Result<usize> {
    let items = read::<Array>(registry + 0x30)?;
    let (mut start, mut end) = (0, usize::from(items.count));
    while start < end {
        let middle = (start + end) / 2;
        let row = items.data + middle * 40;
        match read::<u32>(row)?.cmp(&item) {
            std::cmp::Ordering::Less => start = middle + 1,
            std::cmp::Ordering::Greater => end = middle,
            std::cmp::Ordering::Equal => {
                let methods = read::<Array>(row + 24)?;
                let mut price = None;
                for index in 0..usize::from(methods.count) {
                    let method = methods.data + index * 48;
                    let [kind, units] = read::<[u32; 2]>(method)?;
                    if kind != SHOP_COST {
                        continue;
                    }
                    let currency = read::<Array>(method + 16)?;
                    if price.is_some()
                        || units != pack_size
                        || currency.count != 1
                        || read::<[u32; 2]>(currency.data)? != [CASH, original]
                    {
                        return Err(io::Error::other(format!(
                            "unexpected shop price for item {item:08x}"
                        )));
                    }
                    price = Some(currency.data + 4);
                }
                if let Some(address) = price {
                    return Ok(address);
                }
                break;
            }
        }
    }
    Err(io::Error::other(format!(
        "missing shop price for item {item:08x}"
    )))
}

fn write_prices(prices: &[(usize, u32, u32)]) -> io::Result<()> {
    for &(price, _, target) in prices {
        write(price, &target)?;
        if read::<u32>(price)? != target {
            return Err(io::Error::other("shop price update failed verification"));
        }
    }
    Ok(())
}

fn restore_prices(prices: &[(usize, u32, u32)]) -> io::Result<()> {
    let mut result = Ok(());
    for &(price, original, _) in prices {
        if let Err(error) = write(price, &original) {
            result = Err(error);
        }
    }
    result
}

fn install_ammo_prices(costs: usize) -> io::Result<()> {
    let mut prices = [(0, 0, 0); AMMO_PACKS.len()];
    for ((item, pack_size, original), price) in AMMO_PACKS.into_iter().zip(&mut prices) {
        *price = (
            price_address(costs, item, pack_size, original)?,
            original,
            original * 100,
        );
    }
    if let Err(error) = write_prices(&prices) {
        restore_prices(&prices)?;
        return Err(error);
    }
    Ok(())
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
    let mut prices = [(0, 0, 0); PRICE_CHANGES.len()];
    for ((item, original, target), price) in PRICE_CHANGES.into_iter().zip(&mut prices) {
        *price = (price_address(costs, item, 1, original)?, original, target);
    }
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
        write_prices(&prices)?;
        write(reverse_header, &new_reverse)?;
        write(stock_header, &new_stock)?;
        if read::<Array>(stock_header)? != new_stock
            || read::<Array>(reverse_header)? != new_reverse
        {
            return Err(io::Error::other("vendor changes failed verification"));
        }
        Ok(())
    })();
    if result.is_err() {
        write(stock_header, &stock)?;
        write(reverse_header, &reverse)?;
        restore_prices(&prices)?;
    }
    result
}

pub(super) fn apply(base: usize) -> io::Result<Option<usize>> {
    if read::<[u8; 24]>(base + COST_LOOKUP_RVA)? != COST_SIGNATURE {
        return Err(io::Error::other("unsupported title signature"));
    }
    let costs = read::<usize>(base + COST_RVA)?;
    let catalog = read::<usize>(base + CATALOG_POINTER_RVA)?;
    if costs == 0 || catalog == 0 {
        return Ok(None);
    }
    let Some(resource) = locate_resource(costs, catalog) else {
        return Ok(None);
    };
    install(resource, costs)?;
    Ok(Some(costs))
}

pub(super) fn apply_ammo(costs: usize) -> io::Result<Option<&'static str>> {
    install_ammo_prices(costs)?;
    Ok(Some(
        "Installed: 9 firearm ammunition packs at 100x base shop prices",
    ))
}
