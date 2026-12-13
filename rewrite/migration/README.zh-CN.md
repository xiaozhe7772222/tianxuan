# 天玄 Rust 与 Flutter 迁移检查点

正式基线：v0.46.0，完整提交 4fd6a503b33ec1888824957bfdbbd71735716024。默认分支与该标签分叉，因此检查点建立于正式标签，不是默认分支，也不是合并请求。

本检查点只交付来源和全树范围：1,860 个 Git 路径全部枚举，尚未进行逐字段、逐行为验收。路径表明确将映射标为未审阅、实现标为未开始、验证标为未运行。每次提交应记录对应旧路径/字段/行为、新路径、运行过的测试和仍待验证的部分。

目标产品语言为 Rust（核心）、Dart（Flutter UI）、JavaScript 和 TypeScript（脚本与 Web）。平台权限、升级、安全存储和原生 ABI 的兼容性必须实测，不能通过省略适配维持四语言标签。分栏 IDE、窄屏和宽屏、输入设备、应用恢复及旧数据迁移独立验收。

工作分六路：运行时、智能体核心、数据、界面、Web/脚本、构建与测试；主代理负责汇总、独立 PR 和平板验收。每个可验证步骤有独立 commit，推送到 Draft PR。不提交凭据、不覆盖现有应用、不把工作树扫描当作迁移完成。

验证：
- `node --test rewrite/migration/inventory.test.mjs`
- `node rewrite/migration/inventory.mjs . 4fd6a503b33ec1888824957bfdbbd71735716024 /tmp/tianxuan-tracked-paths.json`
- 对照保存的 tracked-paths.json，重跑输出应完全一致。

交付以新 APK、源码提交、产物摘要、项目级测试和真实平板回执为准。本检查点不含 APK。
