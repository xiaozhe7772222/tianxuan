# 天玄 · 导入本地 Linux 发行版

## 已在 Droidspaces 下载过，怎么选？

1. 在天玄启程页先选和文件对应的发行版，例如 Ubuntu。列表里的版本是在线下载的默认版本；本地导入使用文件中的版本。
2. 点「导入本地 RootFS」，在系统文件选择器中选择下载目录里的可信 ARM64 发行版包。优先使用官方发布的原始 tar 包，按发布方提供的 SHA-256 自行核对。
3. 天玄会把系统解包到自己的应用目录，检查文件和架构，再配置独立的 PRoot 环境。只有设备上的健康检查通过，才会进入下一步。

这是**复制一份系统**，不要求 Root。原容器不会停机、被挂载或共享运行状态；两个环境后续修改不会同步。不能用它接管已运行的容器，也不会迁移主机权限、联网方式、服务管理或挂载。容器内依赖完整 init 或内核特性的服务不保证在 PRoot 里可用。

| 你手里的文件 | 处理方式 |
| --- | --- |
| ARM64 RootFS：.tar、.tar.gz、.tgz、.tar.xz、.tar.zst | 按文件内容识别。支持平铺结构或单层目录，并检查链接能否保留在系统内。 |
| Droidspaces 导出的平铺 tar.gz | 只读取其中的发行版文件，跳过包顶层的 `container.config` 和 `container.env`。不解析或应用主机配置。其他用户文件仍可能包含私密内容，请勿使用来路不明的备份或将备份公开。 |
| 稀疏磁盘 .img、ZIP、运行中的容器 | 不能直接使用。请从原发布方下载 ARM64 RootFS tar 包；改扩展名无效。 |

如果天玄里已有同名环境、安装记录、待恢复的更新或备份，导入会停止，不会覆盖。请从已有环境继续使用，先检查是否有待恢复的更新；不要为重试导入删除已有数据。导入会暂存所选文件，需要为归档和解包后的目录留出空间。归档最大 8 GiB；单个文件最大 2 GiB；普通文件展开总量最大 8 GiB。

## 校验与复核

- 归档检查包括 TAR 头校验和、结束记录、压缩流完整性，以及路径和链接边界。单个文件的校验和不能代替对来源的信任。对系统文件必须像对可执行软件一样谨慎。
- 必须有 `/etc/os-release` 或 `/usr/lib/os-release`、可用的 `sh` 和对应的 ARM64 ELF 动态加载器。Bash 可选；存在时也会验证其架构和加载器。已识别的发行版与选择不符时，会提示重新选择。
- 对照 [Droidspaces 导出结构](https://github.com/ravindu644/Droidspaces-OSS/blob/19520652a238d860faebc1b4115a16e11b757dd2/Android/app/src/main/java/com/droidspaces/app/util/RootfsConfig.kt) 和 [安装时跳过主机配置的逻辑](https://github.com/ravindu644/Droidspaces-OSS/blob/19520652a238d860faebc1b4115a16e11b757dd2/Android/app/src/main/java/com/droidspaces/app/util/ContainerInstaller.kt)。天玄独立使用 Kotlin 流式解析，不引入原项目的特权安装命令。
- 工程复核：`./gradlew :runtime:testDebugUnitTest --tests 'top.wkbin.tianxuan.runtime.rootfs.*'`。合成样本覆盖平铺导出与嵌套包、主机配置排除、文件名、截断和目标冲突。测试不启动 Linux 进程。
- 另取 [官方 ARM64 样本 v20261206-063723](https://github.com/Droidspaces/Droidspaces-rootfs-builder/releases/tag/v20261206-063723)，按清单核对 SHA-256，并在独立 JVM 临时目录经实际导入路径解包、校验 shell 与加载器。此处验证文件兼容性，**不等于已在 Android 真机启动**。未将样本打入 APK。

| 对照样本 | SHA-256 |
| --- | --- |
| Ubuntu 24.04 Minimal · aarch64 | `3e249013452be0bd1606db437fbc85780ca27ab40c6eb96789b5aaaf955cc06f` |
| Alpine Linux 3.23 Minimal · aarch64 | `dfc8a93f75a569875ad29a1cf94b5b035263d438ded425834af9aae48c71bd5b` |
