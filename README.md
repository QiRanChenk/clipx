# clipx

纯 Rust 原生（GPUI）剪贴板历史工具，支持 macOS 与 Windows。

- **⌥Z** 打开历史，**⌥X** 打开收藏（Windows 为 Alt+Z / Alt+X，可在设置中修改）
- 面板像输入法一样在当前输入光标附近弹出，选中即粘贴回原程序；无法自动粘贴时降级为复制并提示
- 记录文本、富文本、链接、代码、图片、文件，显示来源应用图标
- 中文全文搜索（SQLite FTS5 trigram），输入应用名或「图片 / 链接」等会自动给出筛选建议
- 收藏：标题、分组、标签、拖动排序
- 把条目拖出面板即成为置顶便签，点击即可粘贴 / 复制
- 隐私：自动跳过密码管理器内容、应用黑名单、锁屏暂停，数据只存本机
- 导入 / 导出（zip），保留策略（条数 / 天数 / 单条大小）

## 快捷键（面板内）

| 按键 | 作用 |
|---|---|
| ↵ / 单击 | 粘贴（预览展开时为双击） |
| ⇧↵ | 粘贴为纯文本 |
| ⌘1–9 | 快速粘贴第 N 条 |
| ⌘D / ⌘E | 收藏 / 编辑收藏 |
| ⌘T | 固定为桌面便签 |
| ⌘Y / 双击预览 | 放大查看（图片可捏合 / ⌘+滚轮缩放、拖动平移；长文本与代码可滚动、选中） |
| ⌘⌫ | 删除 |
| Space / ⌘P | 展开 / 收起预览 |
| Tab | 切换历史 / 收藏 |
| ⌘← ⌘→ | 切换类型筛选或分组 |
| Esc | 逐层退出 / 关闭 |

Windows 下 ⌘ 对应 Ctrl。

## 安装

- macOS：打开 `clipx-<版本>.dmg`，把 clipx 拖入「应用程序」。首次启动按引导授予「辅助功能」权限（用于自动粘贴和读取输入光标位置）。
  未签名公证的版本首次打开需在 Finder 中右键 → 打开。
- Windows：解压 `clipx-windows-x64.zip`，运行 `clipx.exe`。

## 从源码构建

需要 Rust 1.100（`rust-toolchain.toml` 会自动选择）。

```sh
cargo run                      # 开发运行
cargo test                     # 单元测试
scripts/bundle-macos.sh        # 生成 dist/clipx.app 与 .dmg（通用二进制）
cargo build --release          # Windows: target/release/clipx.exe
```

命令行：`clipx --toggle history|favorites|settings|quit` 控制正在运行的实例。

数据目录：macOS `~/Library/Application Support/app.clipx.clipx`，Windows `%APPDATA%\clipx\clipx\data`。
