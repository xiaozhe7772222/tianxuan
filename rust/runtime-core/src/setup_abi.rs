//! Text at v0.46.0's architecture check, **if that step is reached**.
//! No device lookup. Absence of this error does not show the app, engine,
//! archive or device works. The already-ready shortcut is outside this model.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupEntry {
    Initialize,
    ManualImport,
}

/// Only the text attributable to the architecture step, not a runtime state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupAbiText {
    /// CpuArch.kt:3–17 enum name for the first supplied Android ABI.
    pub architecture: &'static str,
    /// OnboardingScreen.kt:158–165 reads the runtime state's error message.
    pub runtime_error: Option<String>,
    /// OnboardingScreen.kt:184–192 reads the separate import error.
    pub import_error: Option<&'static str>,
}

impl SetupAbiText {
    /// LinuxRuntimeImpl.kt:145–150, 272–279, 877–879, 913–916.
    /// This is a projection of supplied strings, not a test of the host ABI.
    pub fn from_abis(entry: SetupEntry, abis: &[&str]) -> Self {
        let first = abis.first().copied().unwrap_or_default();
        let architecture = match first.to_lowercase().as_str() {
            "arm64-v8a" => "ARM64",
            "armeabi-v7a" => "ARM32",
            "x86_64" => "X86_64",
            "x86" => "X86",
            _ => "UNKNOWN",
        };
        let (runtime_error, import_error) = match (architecture, entry) {
            ("ARM64", _) => (None, None),
            (_, SetupEntry::Initialize) => (
                Some(format!(
                    "Unsupported CPU architecture: {architecture}. Phase 1 supports ARM64 only."
                )),
                None,
            ),
            (_, SetupEntry::ManualImport) => {
                // OnboardingViewModel.kt:57,220–221 exposes both sources.
                let message = "手动导入仅支持 ARM64 RootFS";
                (Some(message.to_owned()), Some(message))
            }
        };
        Self {
            architecture,
            runtime_error,
            import_error,
        }
    }
}
