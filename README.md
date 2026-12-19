# Trace · AD22 电路导航

在 Windows 原生阅读器中双击逻辑框图，跳到 Altium Designer 22 的原理图。模块绑定器件，箭头绑定扁平网络。目标保留原色，其他图元淡化。定位前取消已有选区，不选中新对象。

[下载 Windows x64 便携包及 SHA-256](https://github.com/komari90605-netizen/ad22-trace/releases/latest) · [绘图 skill](.agents/skills/ad22-drawio/SKILL.md) · [示例框图](examples/Aurora.drawio)

阅读器使用 Rust 和 Win32 GDI，支持文件拖放、缩放、平移和原生跨页菜单。无 WebView、浏览器、HTTP 服务或端口。单个 Node.js stdio MCP 向 agent 提供七个工具。阅读器通过私有管道复用一个本地 Node.js 子进程，关闭阅读器后子进程退出。AD 内的 DelphiScript 面板在收到请求时检查工程状态。已有框图可以独立于 MCP 客户端使用。

## 给部署 agent 的操作步骤

1. 准备 Windows x64 和已安装的 AD22，选择 [Releases](https://github.com/komari90605-netizen/ad22-trace/releases) 中的 `AD22-Trace-v1.3.0-win-x64.zip` 及其 `.sha256`。用 `Get-FileHash .\AD22-Trace-v1.3.0-win-x64.zip -Algorithm SHA256` 核对。GitHub 自动生成的 Source code 压缩包需要自行构建。
2. 完整解压到可写、可信的短英文路径，例如 `D:\Trace`。以下命令在包含 `Trace.exe` 的目录运行。便携包内有 Node.js、依赖、脚本、示例和隐藏的 `.agents`，无需在线安装。安装目录使用 ASCII，避免单引号和竖线，设计文件可以有中文名。应用未做代码签名。
3. 执行 `.\runtime\node.exe .\src\setup.js` 或双击 `Setup.cmd`。它按当前目录生成 `bridge\TracePanel.pas` 和 `mcp-config.json`，建立 `bridge\ipc`、`output`，不会写全局配置。移动安装目录后关闭旧面板，重新执行并同步更新客户端。修改脚本请编辑 `.pas.in` 模板，生成文件会被覆盖。
4. 先运行 `.\Trace.exe --demo`。应显示 Aurora 的 6 个模块、5 条连线和“验证通过”。双击 `+3V3` 应出现电源页和主控页。选主控页应提示 `02_Core.SchDoc / U2`。演示使用虚构数据，不访问 AD。
5. 在 AD22 中激活一个已保存、已编译的目标工程，保持与阅读器相同的用户权限。只打开一个 AD22 实例。先关闭旧安装的 Trace 面板，再运行 `.\Connect-AD22.ps1`。若本机不允许运行脚本或 AD 安装路径特殊，用下方手动方式，无需更改安全策略。
6. **手动连接**时，在 AD 打开本目录的 `bridge\Trace.PrjScr`，在 Run Script 里运行 `StartTrace`。确认出现 `Trace | AD22` 小窗口并保持开启，再点回目标原理图。脚本、DFM 与 IPC 目录必须来自同一安装。关闭小窗口即可断开。
7. 从 `mcp-config.json` 读取 `mcpServers.ad22-trace` 的绝对路径配置，合并到客户端，保留其他服务。将 `.agents/skills/ad22-drawio` 目录提供给 agent，支持项目技能的客户端可直接打开此工作区。重新加载客户端。仅查看已有图时可跳过此步。
8. 通过 `project` 检查 `mode=live`、工程名和文件清单，再按 skill 调用 `connectivity`、`drawio_create`、`drawio_verify`。确认返回 `verified=true` 后，将返回的 `file` 作为单个参数传给 `reader` 路径。实机校验失败时停止定位并报告原因，不用模拟工程替代。

### MCP 配置

以下为 Codex 项目配置示例。按本机生成的 JSON 选择实际路径，使用标准输入输出，不添加启动阅读器的参数。其他 JSON 客户端直接合并生成的配置。模拟 MCP 可在参数末尾追加 `--demo`，对应的阅读器也要带 `--demo`。

```toml
[mcp_servers.ad22-trace]
command = 'D:\Trace\runtime\node.exe'
args = ['D:\Trace\src\main.js']
tool_timeout_sec = 90
```

可以对 agent 说“使用 $ad22-drawio，读取当前工程，按电源、控制和接口生成可交互框图。核对所有箭头，说明省略的网络，并给出原生阅读器启动命令。”

| 工具 | 用途 |
| --- | --- |
| `project` | 获取当前工程、文档、修改状态、指纹与原生阅读器路径 |
| `connectivity` | 分页读取器件、引脚和网络，可指定 `sheet` |
| `read_document` | 按清单相对路径读取单页原理图、PCB 或工程目录中的文本 |
| `drawio_create` | 传 `name`、同范围 `digest` 和 `plan`，ELK 布局，写入 `output/<name>.drawio`，拒绝覆盖 |
| `drawio_verify` | 传不带扩展名的输出文件名，返回核对结果及映射 |
| `locate` | 传 `name` 与图元 `id`，多页时从 `choices` 选 `sheet`。实机返回高亮、导线、标号、淡化及选中数 |
| `clear_highlight` | 取消当前原理图的淡化 |

## 操作与验收

运行 `Reader.cmd` 或 `.\Trace.exe` 会打开 output 中最新的框图。也可运行 `.\Trace.exe "D:\Design\Board.drawio"`。单击模块或网络看底部映射，双击定位。右侧索引支持滚轮和双击。多页时选页后再次检查工程状态。用另一个工程的图测试时应拒绝定位。退出前建议清除高亮。

| 操作 | 快捷键 |
| --- | --- |
| 选择文件、重新加载校验 | Ctrl+O、F5 |
| 保持顶层、取消置顶 | Ctrl+T |
| 定位当前项、清除高亮 | Enter、Esc |
| 缩放、适应画布 | 滚轮或加减键、数字 0 |
| 平移框图 | 在画布任意位置按住右键拖动，或用左键拖动空白处 |

从模块、连线、网络标号或空白处按住右键，整张框图会跟随鼠标移动。松开右键即停止。拖动保留当前选择和缩放比例，不会触发 AD 定位。按数字 0 可让框图重新适应画布。

点击阅读器右上角的“保持顶层”，按钮变为绿色的“已置顶”。切换到 AD、定位器件、打开其他框图或按 F5 时，阅读器仍保持在普通窗口上方。再次点击或在阅读器内按 Ctrl+T 可取消。置顶只影响当前阅读器窗口，新窗口默认关闭。

AD 中单击空白处不会清除 Trace 高亮。在阅读器点击“清除高亮”或按 Esc。切换高亮会覆盖当前页原有淡化效果。脚本不写入、保存或自动修改设计。读取 PCB 可能切换 AD 标签页。

## 一致性及限制

- 支持由本工具生成的单页平面 draw.io XML，支持原始和压缩内容、`object` 和 `UserObject`。限制 5 MB、250 个模块和 500 条连线。必须保留 `trace`、`parts`、`net`、端点和图元 ID。复杂分组、多页面、任意样式及无映射图不在支持范围。示例计划见 [diagram.json](examples/diagram.json)。
- SHA-256 指纹覆盖规范化工程路径、范围内原理图、器件 UID、位号、型号、引脚和标号网络，忽略枚举顺序、器件位置和 PCB 布线。移动工程、换件或改线后应重新读取并生成。校验检查连线两端是否都有对应引脚，不能证明功能推断、方向和来源正确。
- 打开框图、按 F5 或调用 `drawio_verify` 会完整核验。阅读器和 MCP 各自在内存中保留最近一次核验通过的映射。AD 面板在复用映射前检查工程路径、文件清单、待编译状态、修改标记、文件时间、器件与网络数量。空闲时不触发定时回调，不访问工程。
- 跳转时仍核对框图内容、工程文件和全部原理图的文件标识、大小与时间。AD 在高亮请求内复查工程状态。状态一致时直接定位，检测到变化或面板重启时重新读取并验证。读取不到文件状态、旧面板不支持监控或处于演示模式时使用完整验证。通信失败时停止定位。状态检查依赖 AD 和文件系统报告的变化，怀疑状态异常时按 F5 强制核验。
- 单页图限制模块所在页，共享网络仍在全工程查找。纯导线页、缺失编译句柄的线段以及同一源页的多通道实例存在限制。同页同位号的多单元器件按整体处理。已在 AD 22.11.1 单页工程验证。多页选择已通过模拟工程验证，仍需多页 AD 实机复测。
- PCB 返回直接对象的封装坐标和网络，拼板用 arrays 表示。文本只读清单内、工程目录下、已保存的 UTF-8 文件，最多 1 MiB。扩展名见 [bridge.js](src/bridge.js)。
- 工程数据保存在本地。不要发布 `output`、`bridge/ipc` 或本机配置。MCP 客户端收到的工程数据由所用客户端处理，请遵循自己的设计保密要求。

## v1.3.0 事件驱动桥接

关闭旧版 AD 内的 Trace 面板、阅读器和旧 MCP 进程，保留原有框图。完整解压到新的可写英文目录，运行 `Setup.cmd`，重新连接 AD，更新 MCP 客户端路径并重启客户端。仅替换阅读器无法更新已加载的旧脚本。

沿用 [eda-agent 的窗口消息唤醒思路](https://github.com/salitronic/eda-agent/commit/aeba1906c79e6b2301ec911ea95425b2858d9630)。本版移除了 AD 面板定时器，空闲时不轮询。每次发布完整请求后，Node.js 通过同目录的 `TraceWake.exe` 通知对应的面板。未收到接收确认时最多补发 4 次唤醒信号，同一请求编号只执行一次。超时后停止。面板显示 `Wake /` 表示收到了请求。

工程状态在读取、复用映射和定位时检查。两次请求之间的临时变化如果没有留下可见状态差异，无法追溯。怀疑工程状态异常时按 F5 完整核验。

### 可选的两分钟自检

完成 Setup，打开一个已保存的工程，双击 `TraceCheck.exe` 确认开始。它可连接已运行的 AD22，读取工程概况并检查工程标识。必要时 AD 会编译工程，不会保存设计。自检期间请暂停其他 Trace 请求。

自检在 120 秒内每 5 秒从进程外采集 AD 私有内存，最后再次唤醒面板。结果写入 `bridge/ipc/diagnostic.json`。其中 `extra` 是扣除末次主动唤醒后额外的回调次数，空闲时应为 0。`deltaMiB` 包含 AD 全进程的内存变化。该检查只验证空闲行为，无法排除主动操作或其他插件造成的内存增长。

## 排障

- **AD22 未响应**时，请确认同一目录的 TraceWake.exe 完整可用、权限与 AD 一致，并检查模态对话框、Trace 小窗口、安装路径和目标工程焦点。没有定时器兜底。脚本已启动就不要重复启动，必要时关闭小窗口再重新连接。单次桥接默认超时 20 秒。
- **桥接忙**时，等待上一个操作完成后重试。不要同时运行多个定位请求。若进程意外退出后仍长期提示占用，先确认所有服务与面板已停止，再检查遗留的 `bridge\ipc\request.lock`。不要在工作期间删除锁。
- **验证失败**时，核对工程、单页范围和修改标志，保存并编译后按 F5。工程改线或迁移后重新生成框图。旧版网页链接在此版本中已停用。
- 若部署后需要自测，请在便携目录运行 `.\runtime\node.exe --test "tests/*.test.js"`。这会临时创建模拟文件，不操作实际 AD。

## 从源码构建

Windows x64，准备 Node.js 24、npm、稳定版 Rust 和相应 Windows 链接器。进入源码根目录执行以下命令。

```powershell
npm.cmd ci --ignore-scripts
npm.cmd test
cargo test --locked --release
cargo build --locked --release
Copy-Item target\release\Trace.exe,target\release\TraceWake.exe,target\release\TraceCheck.exe .
node src\setup.js
.\Trace.exe --demo
```

发布包使用 `.\Package.ps1 -NodeLicense <与当前node.exe版本对应的官方LICENSE路径>`。需要 x64 Node.js 和 x64 Rust 目标。脚本按清单创建全新的 dist 暂存目录、安装锁定的生产依赖、打包并计算校验值。已有同名 ZIP 时会停止。第三方许可证随 Node 运行时、Rust 依赖和 node_modules 分发。布局库 [elkjs](https://github.com/kieler/elkjs) 保持原样，版本见 package-lock.json。

设计参考 [eda-agent](https://github.com/salitronic/eda-agent) 和 [altium-mcp-server](https://github.com/LDA-AudioTech/altium-mcp-server) 的常驻脚本与文件通信方式。Trace 可独立运行。
