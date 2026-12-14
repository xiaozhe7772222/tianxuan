<p align="center"><img src="https://raw.githubusercontent.com/xiaozhe7772222/tianxuan/v0.47.0/assets/logo/tianxuan-launcher.png" width="104" alt="TianXuan icon: the Northern Dipper and a crescent" /></p>

# TianXuan · 天玄

**An Android development desk, guided by the Northern Dipper.** Review an agent's plan and tool results in chat, watch real processes in the terminal, and inspect changes in the workspace before building or shipping them.

[Latest stable APK](https://github.com/xiaozhe7772222/tianxuan/releases/latest) · [0.47.0 release notes (中文)](https://github.com/xiaozhe7772222/tianxuan/blob/v0.47.0/docs/releases/v0.47.0.md) · [Issues](https://github.com/xiaozhe7772222/tianxuan/issues) · [简体中文](README.md)

**Android 10+ · ARM64 · No Root required for the basic Linux workspace**

| View | What it does |
| --- | --- |
| **Chat** | Connect a supported model provider. See plans, tool calls, approvals and outcomes. |
| **Terminal** | Open an interactive PTY in a local ARM64 Linux environment and verify the selected distribution and workspace. |
| **Workspace** | Open, import or clone projects, inspect files and Git diffs, and view build logs. |

## Start here

1. Download the **stable ARM64 APK** and its SHA-256 file. Versions 0.46.0 and 0.47.0 stable use the same package and certificate. Older builds with a different signer cannot be updated in place; back up your workspace before switching.
2. In setup, download a distribution or import a trusted compatible ARM64 RootFS archive. Connecting, downloading and unpacking are separate stages; unknown file sizes are not shown as a percentage.
3. Open a workspace and check your distribution and path in the terminal. The terminal can be used without configuring a model.
4. To use the agent, configure your model endpoint and credentials. Start with a read-only project summary before approving any changes. Enable MCP connections and device permissions only as needed.

**Already rooted or running DroidSpaces?** Keep using PRoot for a separate imported copy, or [open a manual terminal in the existing guest](https://github.com/xiaozhe7772222/tianxuan/blob/v0.47.0/docs/DROIDSPACES_TERMINAL.md) using a user-authorized ordinary account and the same-device service. This opens a new shell in the original directory; it is not a native workspace mount and does not restore an existing terminal tab. See the [RootFS import guide](https://github.com/xiaozhe7772222/tianxuan/blob/v0.47.0/docs/ROOTFS_IMPORT.md) for separate copies.

To ask about your documents, [import plain text or Markdown into the knowledge library](https://github.com/xiaozhe7772222/tianxuan/blob/v0.47.0/docs/engineering/v0.43-knowledge.md), then explicitly select one document in chat. A source card shows the excerpts used. Personal documents are not automatically appended to ordinary chat.

Optional semantic search only compares vectors that match the current model and source text. Old unverified vectors fall back to lexical search until you explicitly rebuild them.

## What to expect

- Model catalog errors retain actionable status information without exposing the original response body. A crash report that cannot be safely redacted is not exported to public storage.

- A workspace or distribution that no longer matches is reported instead of silently substituted.
- Re-reading an existing session window does not add extra turns. An unknown tool outcome is not counted as an ordinary failure.
- Stopping, waiting for approval and an unconfirmed outcome are distinct states. Notifications stay with their own sessions.
- A remembered approval is scoped to the same session, workspace, tool, arguments and risk level. It does not grant Android system permissions.
- PRoot is not a virtual machine or a hardened isolation boundary. Android background limits still apply. Physical DroidSpaces tablet connectivity and 16 KiB page devices were not verified for this release.

## Build and contribute

Kotlin 2.4.21 · Gradle Wrapper 9.8.1 · AGP 9.4.1 · Android API 29 minimum / 37 target. Configure the Android SDK and follow the release build's JDK 17/25 setup. Use a complete checkout with the bundled local AARs and prebuilt ARM64 libraries.

Run `./gradlew architectureCheck :app:assembleDebug` (or `gradlew.bat` on Windows). Outputs are under `app/build/outputs/apk/debug/`. A debug APK is not a signed stable release.

[Architecture](https://github.com/xiaozhe7772222/tianxuan/blob/v0.47.0/docs/ARCHITECTURE.md) · [Build and test commands](https://github.com/xiaozhe7772222/tianxuan/blob/v0.47.0/docs/COMMANDS.md) · [0.42 engineering comparison](https://github.com/xiaozhe7772222/tianxuan/blob/v0.47.0/docs/engineering/v0.42-comparison.md) · [Release notes policy](https://github.com/xiaozhe7772222/tianxuan/blob/v0.47.0/docs/releases/POLICY.md)

## Credits

- **TianXuan GitHub repository maintainer:** [@xiaozhe7772222](https://github.com/xiaozhe7772222). Other credited work is recorded in the [GitHub contributors graph](https://github.com/xiaozhe7772222/tianxuan/graphs/contributors) and commit history.
- **Recorded GitHub contribution history:** [@MonkeyCode-AI](https://github.com/MonkeyCode-AI) also has attributed commits. See the repository for the complete record.
- **Release engineering support:** Codex. Model, division of work and verified scope are listed in individual release notes. This does not replace author attribution or copyright notices.
- [GPLv3 and existing copyright notices](LICENSE) · [Third-party licenses](https://github.com/xiaozhe7772222/tianxuan/blob/v0.47.0/docs/THIRD_PARTY_LICENSES.md)

See the [contribution guide](https://github.com/xiaozhe7772222/tianxuan/blob/main/CONTRIBUTING.md). When filing a bug, include the TianXuan version, device and Android version, Linux distribution and reproduction steps. Remove credentials and private data from logs first.
