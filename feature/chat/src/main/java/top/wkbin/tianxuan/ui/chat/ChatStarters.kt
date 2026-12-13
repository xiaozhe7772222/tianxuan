package top.wkbin.tianxuan.ui.chat

import android.content.Context
import top.wkbin.tianxuan.core.database.RoomQuickPhraseRepository
import top.wkbin.tianxuan.core.model.ExecutionMode
import top.wkbin.tianxuan.core.model.QuickPhrase
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.runtime.ProjectType
import top.wkbin.tianxuan.runtime.privilege.PrivilegeAvailability
import top.wkbin.tianxuan.runtime.privilege.PrivilegeState
import top.wkbin.tianxuan.ui.components.RuntimeIconName

enum class OnboardingPrivilege(val label: Int) {
    SANDBOX(R.string.chat_onboarding_sandbox),
    SANDBOX_UNLOCKABLE(R.string.chat_onboarding_unlockable),
    SANDBOX_FALLBACK(R.string.chat_onboarding_fallback),
    SHIZUKU_READY(R.string.chat_onboarding_shizuku),
    ROOT_READY(R.string.chat_onboarding_root),
}

/** Report the active runtime, never the user's preferred but not yet verified mode. */
internal fun PrivilegeState.onboardingPrivilege(): OnboardingPrivilege? = when {
    availability == PrivilegeAvailability.CHECKING -> null
    !active -> OnboardingPrivilege.SANDBOX_FALLBACK
    effectiveMode == ExecutionMode.ROOT -> OnboardingPrivilege.ROOT_READY
    effectiveMode == ExecutionMode.SHIZUKU -> OnboardingPrivilege.SHIZUKU_READY
    shizukuAvailable || rootAvailable -> OnboardingPrivilege.SANDBOX_UNLOCKABLE
    else -> OnboardingPrivilege.SANDBOX
}

/**
 * Never fall back to other projects or regenerate disabled suggestions. Keep the user's
 * order within each section: their own starters, project-specific starters, then general.
 */
internal fun matchingStarters(phrases: List<QuickPhrase>, project: ProjectType?): List<QuickPhrase> {
    val target = (project ?: ProjectType.GENERAL).name
    return phrases.asSequence()
        .filter { it.isEnabled && it.content.isNotBlank() }
        .filter { it.targetProjectType == null || it.targetProjectType == target }
        .sortedBy { if (!it.isBuiltin) 0 else if (it.targetProjectType != null) 1 else 2 }
        .toList()
}

private data class StarterCopy(val title: Int, val description: Int, val prompt: Int? = null)

private val copyById = mapOf(
    "builtin_run" to StarterCopy(R.string.chat_command_run, R.string.chat_command_run_description),
    "builtin_install" to StarterCopy(R.string.chat_command_install, R.string.chat_command_install_description),
    "builtin_init" to StarterCopy(R.string.chat_command_init, R.string.chat_command_init_description),
    "builtin_git" to StarterCopy(R.string.chat_start_git, R.string.chat_start_git_description),
    "builtin_test" to StarterCopy(R.string.chat_command_test, R.string.chat_command_test_description),
    "builtin_help" to StarterCopy(R.string.chat_command_help, R.string.chat_command_help_description),
    "builtin_android_check" to StarterCopy(
        R.string.chat_android_check, R.string.chat_android_check_description, R.string.chat_android_check_prompt,
    ),
    "builtin_android_build" to StarterCopy(
        R.string.chat_android_build, R.string.chat_android_build_description, R.string.chat_android_build_prompt,
    ),
    "builtin_android_debug" to StarterCopy(
        R.string.chat_android_debug, R.string.chat_android_debug_description, R.string.chat_android_debug_prompt,
    ),
    "builtin_flutter_check" to StarterCopy(
        R.string.chat_flutter_check, R.string.chat_flutter_check_description, R.string.chat_flutter_check_prompt,
    ),
    "builtin_flutter_build" to StarterCopy(
        R.string.chat_flutter_build, R.string.chat_flutter_build_description, R.string.chat_flutter_build_prompt,
    ),
    "builtin_flutter_debug" to StarterCopy(
        R.string.chat_flutter_debug, R.string.chat_flutter_debug_description, R.string.chat_flutter_debug_prompt,
    ),
    "builtin_reverse_analyze" to StarterCopy(
        R.string.chat_reverse_analyze, R.string.chat_reverse_analyze_description, R.string.chat_reverse_analyze_prompt,
    ),
    "builtin_reverse_decode" to StarterCopy(
        R.string.chat_reverse_decode, R.string.chat_reverse_decode_description, R.string.chat_reverse_decode_prompt,
    ),
)

/** A built-in stays flagged as such after editing. Localize only pristine catalog entries. */
internal fun QuickPhrase.localizedStarter(context: Context): QuickPhrase {
    val copy = copyById[id] ?: return this
    if (!isBuiltin || this !in RoomQuickPhraseRepository.defaultQuickPhrases) return this
    return this.copy(
        title = context.getString(copy.title),
        description = context.getString(copy.description),
        content = copy.prompt?.let { context.getString(it) } ?: content,
    )
}

internal fun QuickPhrase.starterIcon(): RuntimeIconName = when (iconName.lowercase()) {
    "play" -> RuntimeIconName.Play
    "check" -> RuntimeIconName.Check
    "alert" -> RuntimeIconName.Alert
    "code" -> RuntimeIconName.Code
    "plus" -> RuntimeIconName.Plus
    "package" -> RuntimeIconName.Package
    "search" -> RuntimeIconName.Search
    "brain" -> RuntimeIconName.Brain
    "bot" -> RuntimeIconName.Bot
    "chat" -> RuntimeIconName.Chat
    "refresh" -> RuntimeIconName.Refresh
    "terminal" -> RuntimeIconName.Terminal
    "tool", "wrench" -> RuntimeIconName.Wrench
    else -> RuntimeIconName.Prompt
}
