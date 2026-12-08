use super::*;

fn array(data: usize, count: u16) -> Array {
    Array {
        data,
        count,
        capacity: count,
        padding: 0,
    }
}

#[test]
fn adds_stock_and_updates_both_prices_only_when_original_data_matches() {
    let mut memory = vec![0u64; (GROUP_OFFSET + 56).div_ceil(8)];
    let resource = memory.as_mut_ptr() as usize;
    let stock = resource + STOCK_OFFSET;
    let stock_header = resource + GROUP_OFFSET + 40;
    let reverse = resource + REVERSE_ITEMS_OFFSET;
    let reverse_header = resource + REVERSE_GROUP_OFFSET + 8;
    let original_stock = STOCK.map(|id| [id, ITEM_KIND, 0, 0, 0, 0]);
    let mut original_reverse = [[0; 2]; 64];
    for (index, row) in original_reverse[..59].iter_mut().enumerate() {
        *row = [index as u32, 0x81A8C1FB];
    }
    for (row, index) in original_reverse[59..].iter_mut().zip([2, 0, 3, 5, 1]) {
        *row = [STOCK[index], GROUP];
    }
    write(stock, &original_stock).unwrap();
    write(stock_header, &array(stock, 6)).unwrap();
    write(reverse, &original_reverse).unwrap();
    write(resource + REVERSE_GROUP_OFFSET, &0x926C187Cu32).unwrap();
    write(reverse_header, &array(reverse, 64)).unwrap();

    let mut adrenaline_cash = [CASH, 9];
    let mut zombix_cash = [CASH, 15];
    let mut methods = [[0u64; 6]; 3];
    let mut price_rows = [[0u64; 5]; 2];
    let mut registry = [0u64; 8];
    let adrenaline_cash = adrenaline_cash.as_mut_ptr() as usize;
    let zombix_cash = zombix_cash.as_mut_ptr() as usize;
    let [adrenaline_method, zombix_alternate, zombix_shop] = methods
        .each_mut()
        .map(|method| method.as_mut_ptr() as usize);
    let [adrenaline_row, zombix_row] = price_rows.each_mut().map(|row| row.as_mut_ptr() as usize);
    let registry = registry.as_mut_ptr() as usize;
    write(adrenaline_method, &[SHOP_COST, 1]).unwrap();
    write(adrenaline_method + 16, &array(adrenaline_cash, 1)).unwrap();
    write(zombix_alternate, &[0x3B79583Bu32, 1]).unwrap();
    write(zombix_shop, &[SHOP_COST, 1]).unwrap();
    write(zombix_shop + 16, &array(zombix_cash, 1)).unwrap();
    write(adrenaline_row, &ADRENALINE).unwrap();
    write(adrenaline_row + 24, &array(adrenaline_method, 1)).unwrap();
    write(zombix_row, &ZOMBIX).unwrap();
    write(zombix_row + 24, &array(zombix_alternate, 2)).unwrap();
    write(registry + 48, &array(adrenaline_row, 2)).unwrap();
    assert!(install(resource, registry).is_err());
    assert_eq!(read::<u32>(adrenaline_cash + 4).unwrap(), 9);
    assert_eq!(read::<u32>(zombix_cash + 4).unwrap(), 15);
    assert_eq!(read::<Array>(stock_header).unwrap().count, 6);

    write(adrenaline_cash + 4, &8u32).unwrap();
    install(resource, registry).unwrap();
    let stock = read::<Array>(stock_header).unwrap();
    let reverse = read::<Array>(reverse_header).unwrap();
    let rows = read::<[[u32; 6]; 7]>(stock.data).unwrap();
    let index = read::<[[u32; 2]; 65]>(reverse.data).unwrap();
    assert_eq!(stock.count, 7);
    assert_eq!(reverse.count, 65);
    assert_eq!(rows[0], [ADRENALINE, ITEM_KIND, 0, 0, 0, 0]);
    assert_eq!(rows[1..], original_stock);
    assert_eq!(index[59], [ADRENALINE, GROUP]);
    assert_eq!(index[60..], original_reverse[59..]);
    assert_eq!(read::<u32>(zombix_cash + 4).unwrap(), 1000);
    assert_eq!(read::<u32>(adrenaline_cash + 4).unwrap(), 5000);
    assert_eq!(read::<u32>(zombix_alternate).unwrap(), 0x3B79583B);
}

#[test]
fn multiplies_ammo_prices_without_changing_pack_sizes() {
    let mut packs = AMMO_PACKS;
    // Game records for the two packs whose IDs are not named in the trainer.
    packs[5] = (0x7BCB8955, 30, 36);
    packs[6] = (0x0FBFDA6F, 50, 20);
    packs.sort_unstable_by_key(|pack| pack.0);
    let mut cash = [[0u32; 2]; AMMO_PACKS.len()];
    let mut methods = [[0u64; 6]; AMMO_PACKS.len()];
    let mut items = [[0u64; 5]; AMMO_PACKS.len()];
    let mut registry = [0u64; 8];
    for (index, &(item, pack_size, price)) in packs.iter().enumerate() {
        cash[index] = [CASH, price];
        let method = methods[index].as_mut_ptr() as usize;
        let row = items[index].as_mut_ptr() as usize;
        write(method, &[SHOP_COST, pack_size]).unwrap();
        write(method + 16, &array(cash[index].as_mut_ptr() as usize, 1)).unwrap();
        write(row, &item).unwrap();
        write(row + 24, &array(method, 1)).unwrap();
    }
    let registry = registry.as_mut_ptr() as usize;
    write(
        registry + 48,
        &array(items.as_mut_ptr() as usize, packs.len() as u16),
    )
    .unwrap();
    let bad_price = cash[0].as_mut_ptr() as usize + 4;
    write(bad_price, &0u32).unwrap();
    assert!(install_ammo_prices(registry).is_err());
    for (index, &(_, _, price)) in packs.iter().enumerate().skip(1) {
        assert_eq!(
            read::<[u32; 2]>(cash[index].as_ptr() as usize).unwrap(),
            [CASH, price]
        );
    }
    write(bad_price, &packs[0].2).unwrap();
    install_ammo_prices(registry).unwrap();
    for (index, &(_, pack_size, price)) in packs.iter().enumerate() {
        assert_eq!(
            read::<[u32; 2]>(cash[index].as_ptr() as usize).unwrap(),
            [CASH, price * 100]
        );
        assert_eq!(
            read::<[u32; 2]>(methods[index].as_ptr() as usize).unwrap(),
            [SHOP_COST, pack_size]
        );
    }
}
