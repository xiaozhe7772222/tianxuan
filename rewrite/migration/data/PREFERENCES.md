# settings 偏好迁移边界

`preference-rules.json` 按 v0.46.0 的 89 个固定键、13 个动态模板逐项记录：存储类型、访问入口、缺失时的读取结果、读取与写入规则、值保护和行为来源行号。键声明位置见 `baseline.json`。访问入口省略 Preferences 后缀；直接由 Context 或 SettingsDataStore 提供的入口单独标注。固定版本下还核对了 `AgentPlugin.kt` 和 `ExecutionMode.kt`，补充的两份源码散列位于 compatibilitySources 中，不改变原 85 文件基线。

- defaultRead 指没有对应值时的访问器结果，不是建议写入数据库的默认内容。存储为字符串的密文经访问器可得到列表或 null。类型为 stringSet 的数组按集合解释。plain 表示该存取层没有调用加密接口，不代表内容可以公开。路径、网址、自定义提示、脚本、授权公钥等都应保留在私有边界。
- 缺 preferred_execution_mode 会继承 execution_mode；已存但不可识别的模式回退 PROOT。二者独立，不得用一次临时回退抹去原选择。读取偏好不授予权限。
- 只限制写入的字段不能在读取时自动改写。SSH、FTP 端口读取收敛、写入越界拒绝；会话栏原始宽度由界面按当前窗口限制，不改偏好。
- 值保护分为整表加密、单值、列表兼容旧单值、嵌套记录和旧明文兼容前缀等。解密失败不能当作用户主动清空的授权。迁移器应将“缺失”和“不可解密”分开，原地保留不可解密内容，不能把展示层的空结果回写。不得将含密钥的对象传给前端、日志或诊断附件。

执行 `node --test preferences.test.mjs` 校验清单覆盖、类型及关键不变量。它不是 Android DataStore 的运行测试，也不执行授权、密钥或远程操作。
