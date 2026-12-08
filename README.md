# GTA VI Endgame Mod

A single DLL for GTA VI Story Mode on LARP with the Xbox Series `1.0.2.1` game build.

- Raises the BuckMe Premium checking account limit to **$100 million**.
- Raises the carry limits to **10 Zombix bottles** and **6 adrenaline shots**.
- Sets the default cash price of Zombix to **$1,000 per bottle**.
- Adds **adrenaline for $5,000 per shot** as the first item at clerks using the supported stock list.
- Multiplies the base price of all **nine standard firearm ammo packs by 100**, with the original round counts.

## Build and install

1. Install Rust 1.88 or later on Windows x64 with the MSVC toolchain.
2. Run `cargo build --release --locked` from the repository root.
3. Copy `target/release/gta6_endgame_mods.dll` to LARP's `mods` directory. If upgrading from the standalone versions, move `buckme_capacity.dll` and `adrenaline_shop.dll` out of that directory first.
4. Start LARP as usual and load Story Mode. Restart the game after replacing the DLL.

Run `cargo test --release --locked` to check capacity validation, shop order, medicine prices, and ammo prices and quantities.

## Verify that the mod loaded

Check `mods/gta6_endgame_mods.log` for the `[Capacity]`, `[Shop]`, and `[Ammo]` results.

The mod checks for `larp-image-b99f876b74d4a77f.dll` and updates game data in memory during startup. Purchases, cash deductions, and inventory saves use the game's built-in systems.

This repository contains the mod source and tests. You need a compatible copy of the game and LARP to run it.
