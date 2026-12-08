use std::io;

use crate::{read, read_bytes, write, ADRENALINE, CATALOG_POINTER_RVA, ZOMBIX};

const CURRENCY_ITEM: u32 = 0x7C407083;
const PREMIUM_SLOT: u32 = 0x33AFF5CF;
const OTHER_CHECKING_CAPACITY: u64 = 500_000;
const ORIGINAL_PREMIUM_CAPACITY: u64 = 1_500_000;
const TARGET_CHECKING_CAPACITY: u64 = 100_000_000;
const TARGET_PREMIUM_CAPACITY: u64 = TARGET_CHECKING_CAPACITY - OTHER_CHECKING_CAPACITY;
const POCKET_SLOT: u32 = 0xDFB35A06;
const CONSUMABLES: [(u32, &str, u64, u64); 2] =
    [(ZOMBIX, "Zombix", 5, 10), (ADRENALINE, "Adrenaline", 3, 6)];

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

fn catalog_items(catalog: usize) -> io::Result<Vec<u8>> {
    let items = read::<usize>(catalog + 0x58)?;
    let count = usize::from(read::<u16>(catalog + 0x60)?);
    if items == 0 || count == 0 {
        return Err(io::Error::from(io::ErrorKind::WouldBlock));
    }
    let mut entries = vec![0; count * 0x68];
    read_bytes(items, &mut entries)?;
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

pub(super) fn apply(base: usize) -> io::Result<Option<String>> {
    for (rva, expected) in SIGNATURES {
        let mut observed = vec![0; expected.len()];
        read_bytes(base + rva, &mut observed)?;
        if observed != expected {
            return Err(io::Error::other(format!(
                "unexpected title code at RVA {rva:#x}"
            )));
        }
    }
    let catalog = read::<usize>(base + CATALOG_POINTER_RVA)?;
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
    read_bytes(rows, &mut slots)?;
    let (offset, capacity) = premium_row(&slots)?;
    let mut consumable_updates = Vec::with_capacity(CONSUMABLES.len());
    for (item, name, original, target) in CONSUMABLES {
        let rows = item_slots(&entries, item, 3)?;
        let mut slots = [0; 3 * 16];
        read_bytes(rows, &mut slots)?;
        let (offset, original) = pocket_row(&slots, original, target)?;
        consumable_updates.push((name, rows + offset, original, target));
    }
    if read::<usize>(base + CATALOG_POINTER_RVA)? != catalog {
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
    if read::<u64>(address)? != original {
        return Err(io::Error::other("capacity changed before the write"));
    }
    if original == target {
        return Ok(());
    }
    write(address, &target)?;
    if read::<u64>(address)? != target {
        return Err(io::Error::other("capacity write did not verify"));
    }
    Ok(())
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
