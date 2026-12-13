//! v0.46.0 saved mode labels and dialog intent only. Never a live backend or permission.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedMode {
    Proot,
    Shizuku,
    Root,
}

impl SavedMode {
    fn from_id(id: &str) -> Self {
        // Kotlin/JVM equals(ignoreCase = true) compares individual characters.
        // For these three ASCII IDs, four non-ASCII characters also match.
        // Do not trim, normalize, or expand characters to multiple letters.
        let folded = id.chars().map(|ch| match ch {
            '\u{017f}' => 'S',
            '\u{0130}' | '\u{0131}' => 'I',
            '\u{212a}' => 'K',
            other => other.to_ascii_uppercase(),
        });
        if folded.clone().eq("ROOT".chars()) {
            Self::Root
        } else if folded.eq("SHIZUKU".chars()) {
            Self::Shizuku
        } else {
            // PROOT and every unknown ID, including the retired ADB value.
            Self::Proot
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Proot => "PRoot",
            Self::Shizuku => "Shizuku",
            Self::Root => "Root",
        }
    }
}

/// One already-read settings snapshot. None means the key was absent.
#[derive(Default, Clone, Copy)]
pub struct SavedModeIds<'a> {
    pub execution_mode: Option<&'a str>,
    pub preferred_execution_mode: Option<&'a str>,
}

impl SavedModeIds<'_> {
    pub fn decode(self) -> SavedModes {
        let old = self.execution_mode.unwrap_or("PROOT");
        SavedModes {
            // Only an absent preference inherits the old ID, not an invalid one.
            preferred: SavedMode::from_id(self.preferred_execution_mode.unwrap_or(old)),
            recorded_effective: SavedMode::from_id(old),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedModes {
    /// Which option the old dialog selected, even after a fallback.
    pub preferred: SavedMode,
    /// The stored execution_mode value, not proof of the current mode.
    pub recorded_effective: SavedMode,
}

impl SavedModes {
    /// Historical settings-row value; the runtime-only reason is not stored here.
    pub fn legacy_row_value(self) -> String {
        let label = self.recorded_effective.short_label();
        if self.preferred == self.recorded_effective {
            label.to_owned()
        } else {
            format!("{label}（已降级）")
        }
    }
}

/// Inputs on an already visible v0.46.0 settings dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeDialogInput {
    DismissRequest,
    CloseButton,
    Tap(SavedMode),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeDialogOutcome {
    RemainOpen,
    Closed,
    /// A tap closes immediately. Neither saved mode has been confirmed changed.
    ClosedWithIntent(SavedMode),
}

impl ModeDialogInput {
    /// Resolve the UI event only. There is no pending selection to commit or cancel.
    #[must_use]
    pub const fn resolve(self, switching: bool) -> ModeDialogOutcome {
        if switching {
            return ModeDialogOutcome::RemainOpen;
        }
        match self {
            Self::DismissRequest | Self::CloseButton => ModeDialogOutcome::Closed,
            // Even the already highlighted preference is clickable.
            Self::Tap(mode) => ModeDialogOutcome::ClosedWithIntent(mode),
        }
    }
}
