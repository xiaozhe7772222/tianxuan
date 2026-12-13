package top.wkbin.tianxuan.harness

import top.wkbin.tianxuan.harness.skill.SkillDefinition

/** 目录可能早于设置变更；以提供者本次加载的调用策略为准。拒绝时不回退到同名技能。 */
internal fun modelSkillToolResult(skill: SkillDefinition): Pair<Boolean, String> {
    if (!skill.summary.invocation.modelInvocable) return false to "该技能当前不可用于模型调用。"
    return true to "【技能已加载：${skill.summary.name}】（来源：${skill.summary.provider}）\n" +
        skill.content.trim()
}
