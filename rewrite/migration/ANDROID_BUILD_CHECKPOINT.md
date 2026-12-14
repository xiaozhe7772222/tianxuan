# v0.46.0 迁移：第一轮 Android 工具链和集成证据

基线 4fd6a503b33ec1888824957bfdbbd71735716024；现有安装不覆盖。候选安装 ID 独立：top.wkbin.tianxuan.rewrite，实际 APK 未构建，须按 APK 清单重新读出包名与版本。

| 检查 | 实际结果 | 不能推出 |
| --- | --- | --- |
| 云端 ARM64 编译 | Rust 1.85.1 + Android NDK r30-beta2 / API 29 交叉编译成功；两个 ABI 符号已核，四个 ELF LOAD 段的对齐值 16384 | 新库已在真机运行或整个包支持所有 16 KiB 设备 |
| 平板工具链 | Operit 中 Dart 3.13.1 ARM64 可执行，NDK 的 x86-64 clang 在 ARM64 平板上报 Exec format error；当前试验在 x86-64 云端构建 | 不可能找到别的合规 ARM64 主机构建环境 |
| Dart 依赖与应用测试 | 独立网络命名空间离线解依赖、分析无问题；隔离示例工作区的打开/访问范围和保存/过时快照拒绝 2 项通过 | 旧真实工作区数据已迁移 |
| Flutter Ahead-of-Time | 云端在隔离网络中编译了首版 IDE 集成草稿的 ARM64 app.so 和 Flutter 资源 | APK 已封装、安装或通过真机验收 |
| APK Gradle 封装 | 联网 Flutter 步骤未获放行；仅有回环的离线 Gradle 已启动，但缺少 Kotlin DSL 插件 6.5.7 的解析及验收结果 | 新 APK 出包成功 |

核验 Rust：
- cargo test --locked --offline（Android bridge 2 项宿主测试通过）
- cargo build --locked --offline --target aarch64-linux-android --release（从 NDK aarch64-linux-android29-clang 链接）
- readelf -lW 与 readelf --dyn-syms -W 核验静态 ABI 属性

不注册长期模型凭据、不发送项目数据给模型供应商。后续封装只使用来源可核对的依赖与构建配置；正式数据迁移和升级签名另行验收。未安装、未修改平板当前应用。
