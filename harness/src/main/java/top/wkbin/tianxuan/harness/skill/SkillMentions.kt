package top.wkbin.tianxuan.harness.skill

import java.text.Normalizer
import top.wkbin.tianxuan.core.model.AgentSkill
import top.wkbin.tianxuan.harness.MentionExtractor

internal data class SkillMentions(
    val selected: List<AgentSkill>,
    val unmatched: List<String>,
)

/**
 * Resolve each retained user turn against the same snapshot. A disabled longer name still
 * reserves its spelling: disabling “Map review” must not silently activate “Map” instead.
 * No session text, skill contents or negative lookups are held after the request.
 */
internal fun resolveSkillMentions(
    allSkills: List<AgentSkill>,
    userTexts: List<String>,
    explicitNames: Set<String> = emptySet(),
): SkillMentions {
    val tagged = userTexts.filter { '@' in it || '＠' in it }
    if (explicitNames.isEmpty() && tagged.isEmpty()) return SkillMentions(emptyList(), emptyList())
    val namesBySkill = allSkills.map { skill ->
        skill to listOfNotNull(skill.name, skill.id, skill.triggerCommand?.removePrefix("/"))
            .filter { it.isNotBlank() }.map(::normalizeMention)
    }
    val known = namesBySkill.flatMap { it.second }.distinct()
    val mentions = explicitNames.mapTo(linkedSetOf(), ::normalizeMention)
    for (message in tagged) mentions += MentionExtractor.parse(message, known)
    val matched = mutableSetOf<String>()
    val selected = namesBySkill.mapNotNull { (skill, aliases) ->
        if (!skill.isEnabled || skill.systemPrompt.isBlank() || aliases.none { it in mentions }) {
            null
        } else {
            matched += aliases
            skill
        }
    }
    return SkillMentions(selected, mentions.filter { it.isNotBlank() && it !in matched })
}

private fun normalizeMention(raw: String): String =
    Normalizer.normalize(raw, Normalizer.Form.NFKC).trim().lowercase()
