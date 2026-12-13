package top.wkbin.tianxuan.ui.chat

import java.text.Normalizer
import top.wkbin.tianxuan.core.model.AgentSkill
import top.wkbin.tianxuan.core.model.McpServerConfig
import top.wkbin.tianxuan.harness.MentionExtractor

internal data class CapabilityPin(val value: String, val pinned: Boolean)

private fun String.pinToken(): String = Normalizer.normalize(this, Normalizer.Form.NFKC).trim().lowercase()
internal fun Set<String>.normalizedPins(): Set<String> = mapTo(linkedSetOf()) { it.pinToken() }

/** Look up a normalized set. Remove an existing legacy alias, don't add the id over it. */
internal fun Set<String>.pinKey(id: String, name: String, trigger: String? = null): CapabilityPin {
    if (id.pinToken() in this) return CapabilityPin(id, true)
    val alias = listOfNotNull(name, trigger?.removePrefix("/")).firstOrNull {
        it.isNotBlank() && it.pinToken() in this
    }
    return if (alias == null) CapabilityPin(id, false) else CapabilityPin(alias.pinToken(), true)
}

internal fun Set<String>.withoutPin(id: String, name: String = "", trigger: String? = null): Set<String> {
    val target = normalizedPins().pinKey(id, name, trigger).value.pinToken()
    return filterNotTo(linkedSetOf()) { it.pinToken() == target }
}

/**
 * A switch affects automatic additions, never a user's text or the draft pin set.
 * Legacy pins carry no type: keep unknown tokens and aliases shared with another active skill
 * or MCP service. The harness resolves actual permissions and skills against its fresh snapshot.
 */
internal fun appendPinnedMentions(
    text: String,
    pins: Set<String>,
    skills: List<AgentSkill>,
    servers: List<McpServerConfig>,
): String {
    if (pins.isEmpty()) return text
    val disabled = mutableSetOf<String>()
    val reserved = mutableSetOf<String>()
    for (skill in skills) {
        val aliases = if (skill.isEnabled) reserved else disabled
        aliases += skill.id.pinToken()
        aliases += skill.name.pinToken()
        skill.triggerCommand?.removePrefix("/")?.let { aliases += it.pinToken() }
    }
    for (server in servers) {
        reserved += server.id.pinToken()
        reserved += server.name.pinToken()
    }
    disabled.removeAll(reserved)
    val existing = MentionExtractor.parse(text, pins)
    val missing = pins.filter { pin ->
        val token = pin.pinToken()
        token.isNotBlank() && token !in disabled && token !in existing
    }
    return if (missing.isEmpty()) text else text + missing.joinToString(prefix = " ", separator = " ") { "@$it" }
}
