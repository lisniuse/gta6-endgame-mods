# GTA6 后期玩法 MOD

面向 LARP 上 Xbox Series `1.0.2.1` 剧情模式的两个独立 MOD。可以单独安装，也可以一起启用。

| MOD | 功能 | 构建产物 |
| --- | --- | --- |
| BuckMe 容量扩展 | Premium 活期账户上限提升至 **1 亿美元**，僵立停随身上限提升至 **10 个**，肾上腺素提升至 **6 支** | `buckme_capacity.dll` |
| 肾上腺素商店 | 使用对应商品清单的店员会在清单首位提供 **肾上腺素（$1,000／支）** | `adrenaline_shop.dll` |

## 构建与安装

1. 在 Windows x64 上安装 Rust 1.88 或更新版本，并使用 MSVC 工具链。
2. 在仓库根目录运行 `cargo build --release --workspace`。
3. 将 `target/release/` 中需要的 DLL 复制到 LARP 的 `mods` 目录。
4. 用平时的方式启动 LARP 并进入剧情模式。更新 DLL 后重启游戏。

运行 `cargo test --workspace --release` 可以验证扩展后的商品顺序、单价和原始数据校验。

## 生效确认

- `mods/buckme_capacity.log` 记录账户和物品容量的更新结果。
- `mods/adrenaline_shop.log` 记录店员商品清单和价格的更新结果。成功时包含 `adrenaline in slot 1, $1000 each`。

两个 MOD 都在游戏启动时校验当前构建并更新运行时数据。购买、扣款和库存保存沿用原生流程。兼容性检查针对 `larp-image-b99f876b74d4a77f.dll`。

仓库提供两个 MOD 的源码和测试。运行需要自行准备对应版本的游戏和 LARP。
