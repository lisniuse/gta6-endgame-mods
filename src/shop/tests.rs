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
fn adds_stock_and_price_only_when_original_data_matches() {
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

    let mut cash = [CASH, 9];
    let mut method = [0u64; 4];
    let mut price_row = [0u64; 5];
    let mut registry = [0u64; 8];
    let cash = cash.as_mut_ptr() as usize;
    let method = method.as_mut_ptr() as usize;
    let price_row = price_row.as_mut_ptr() as usize;
    let registry = registry.as_mut_ptr() as usize;
    write(method, &[SHOP_COST, 1]).unwrap();
    write(method + 16, &array(cash, 1)).unwrap();
    write(price_row, &ADRENALINE).unwrap();
    write(price_row + 24, &array(method, 1)).unwrap();
    write(registry + 48, &array(price_row, 1)).unwrap();
    assert!(install(resource, registry).is_err());
    assert_eq!(read::<u32>(cash + 4).unwrap(), 9);
    assert_eq!(read::<Array>(stock_header).unwrap().count, 6);

    write(cash + 4, &8u32).unwrap();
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
    assert_eq!(read::<u32>(cash + 4).unwrap(), 1000);
}
