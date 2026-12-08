# GTA6 后期玩法 MOD

面向 LARP 上 Xbox Series `1.0.2.1` 剧情模式的一个综合 MOD。安装 `gta6_endgame_mods.dll` 即可启用全部功能。

- Premium 活期账户上限提升至 **1 亿美元**。
- 僵立停随身上限提升至 **10 个**，肾上腺素提升至 **6 支**。
- 使用对应商品清单的店员会在清单首位提供 **肾上腺素（$1,000／支）**。

## 构建与安装

1. 在 Windows x64 上安装 Rust 1.88 或更新版本，并使用 MSVC 工具链。
2. 在仓库根目录运行 `cargo build --release --locked`。
3. 将 `target/release/gta6_endgame_mods.dll` 复制到 LARP 的 `mods` 目录。升级时，将旧的 `buckme_capacity.dll` 和 `adrenaline_shop.dll` 移出该目录，避免重复加载。
4. 用平时的方式启动 LARP 并进入剧情模式。更新 DLL 后重启游戏。

运行 `cargo test --release --locked` 可以验证容量记录校验、商品顺序和单价。

## 生效确认

查看 `mods/gta6_endgame_mods.log`。容量更新以 `[Capacity]` 开头，商店更新以 `[Shop]` 开头。商店加载成功时会记录 `adrenaline in slot 1, $1000 each`。

MOD 在游戏启动时校验当前构建并更新运行时数据。购买、扣款和库存保存沿用原生流程。兼容性检查针对 `larp-image-b99f876b74d4a77f.dll`。

仓库提供源码和测试。运行需要自行准备对应版本的游戏和 LARP。
