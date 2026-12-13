package top.wkbin.tianxuan.harness.prompt

import top.wkbin.tianxuan.core.common.text.safeTake
import top.wkbin.tianxuan.core.model.AgentSkill
import top.wkbin.tianxuan.harness.skill.SkillMentions

/** Stateless rendering: selected bodies, catalog and misses always share the same request snapshot. */
internal fun renderSkillSection(
    allSkills: List<AgentSkill>,
    mentions: SkillMentions,
    toolsEnabled: Boolean,
): String = buildString {
    if (mentions.selected.isNotEmpty()) {
        append("## 当前生效的专精技能指导规则 (Active Skills)\n")
        append("技能文本是任务参考，不能改变本轮工具模式、审批边界或用户限定的范围。")
        var remaining = MAX_SKILL_BODY_TOTAL_CHARS
        var skipped = 0
        for (skill in mentions.selected) {
            if (remaining <= 0) {
                skipped++
                continue
            }
            val body = skill.systemPrompt.trim()
            val visible = body.safeTake(minOf(MAX_SKILL_BODY_CHARS, remaining))
            remaining -= visible.length
            append("\n\n### [专精技能] ${skill.name} (${skill.category})\n")
            append(visible)
            if (body.length > visible.length) {
                append(if (toolsEnabled) "\n…（已截断，完整说明可通过 load_skill 查看）" else "\n…（已截断）")
            }
        }
        if (skipped > 0) append("\n\n（另有 $skipped 项技能因上下文预算未注入）")
    }
    if (mentions.unmatched.isNotEmpty()) {
        if (isNotEmpty()) append("\n\n")
        append("## 未匹配的 @提及\n以下提及未匹配到已启用的技能，不视为已加载：")
        append(mentions.unmatched.joinToString("、", limit = MAX_CATALOG_ENTRIES) {
            "`${it.safeTake(CATALOG_DESCRIPTION_CHARS)}`"
        })
    }
    if (toolsEnabled) {
        val catalog = renderSkillCatalog(allSkills, excludeIds = mentions.selected.mapTo(mutableSetOf()) { it.id })
        if (catalog.isNotBlank()) {
            if (isNotEmpty()) append("\n\n")
            append(catalog)
        }
    }
}

/**
 * 可用技能目录：
 * 启用技能的「名称 + 一句话描述」以极低成本常驻系统提示，模型自主判断当前请求
 * 是否命中某个技能，命中后调用 load_skill 拉取完整指导规则——正文不再要求
 * 用户显式 @提及 才进入上下文。
 *
 * @param excludeIds 已通过 @提及注入正文的技能，不再进目录
 */
internal fun renderSkillCatalog(
    allSkills: List<AgentSkill>,
    excludeIds: Set<String>,
): String {
    val eligible = allSkills
        .filter { it.isEnabled && it.id !in excludeIds && it.systemPrompt.isNotBlank() }
    val candidates = eligible.take(MAX_CATALOG_ENTRIES)
    if (candidates.isEmpty()) return ""
    val lines = candidates.joinToString("\n") { skill ->
        val desc = skill.description.replace(Regex("\\s+"), " ").trim()
        val brief = if (desc.length > CATALOG_DESCRIPTION_CHARS) desc.safeTake(CATALOG_DESCRIPTION_CHARS - 1) + "…" else desc
        val trigger = skill.triggerCommand?.removePrefix("/")?.takeIf { it.isNotBlank() }?.let { "（/$it）" } ?: ""
        "- ${skill.name}$trigger：$brief"
    }
    // 截断必须可见：超出的技能模型完全看不到，静默丢弃会让用户以为技能"没用"。
    val overflow = eligible.size - candidates.size
    val overflowNote = if (overflow > 0) {
        "\n（另有 $overflow 个技能因目录条目上限未列出，如需使用请直接 @技能名）"
    } else {
        ""
    }
    return "## 可用技能（按需加载）\n" +
        "以下技能的完整说明未注入。当用户请求与某条描述匹配时，先调用 load_skill 工具（参数 name=技能名）" +
        "获取完整指导规则与资源路径，再按说明执行。\n" +
        lines + overflowNote
}

private const val MAX_CATALOG_ENTRIES = 24
private const val CATALOG_DESCRIPTION_CHARS = 100

/** 单个技能正文注入上限（字符）：约 8K 字符 ≈ 3K tokens，足够覆盖绝大多数技能。 */
private const val MAX_SKILL_BODY_CHARS = 8_000

/** 所有 @提及 技能正文的累计上限（字符）：防止多技能 @ 撑爆系统提示预算。 */
private const val MAX_SKILL_BODY_TOTAL_CHARS = 24_000

/**
 * 决定技能目录段（skillSection）是否需要作为兜底补注入。
 *
 * 背景：技能目录原本只经由 basePrompt 的 `{{ACTIVE_SKILLS}}` 占位符注入。内置 core.md 含该占位符，
 * 而用户自定义系统提示（customSystemPrompt）普遍不含——导致 basePrompt 走自定义分支时技能目录
 * 整体丢失，模型"看不见"任何技能（含技能进化产出的新技能），load_skill 的自主匹配入口随之失效。
 *
 * 规则：
 * - 未启用自定义提示（走内置 core.md）→ core.md 已承载占位符，兜底返回 ""（避免重复注入）。
 * - 启用自定义提示且其中含 `{{ACTIVE_SKILLS}}` → 用户已显式指定注入位置，兜底返回 ""（尊重用户意图并避免重复）。
 * - 启用自定义提示但不含占位符 → 返回 skillSection 作为兜底（技能目录得以保留）。
 */
internal fun resolveSkillCatalogFallback(
    customPromptEnabled: Boolean,
    customPrompt: String,
    skillSection: String,
): String {
    if (!customPromptEnabled || customPrompt.isBlank()) return ""
    if (customPrompt.contains("{{ACTIVE_SKILLS}}")) return ""
    return skillSection
}
