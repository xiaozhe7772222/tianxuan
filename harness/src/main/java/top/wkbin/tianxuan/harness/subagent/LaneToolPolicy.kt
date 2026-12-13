package top.wkbin.tianxuan.harness.subagent

import top.wkbin.tianxuan.harness.ApiToolCallSpec
import top.wkbin.tianxuan.harness.ModelConfig
import top.wkbin.tianxuan.harness.TextToolCallCodec
import top.wkbin.tianxuan.harness.ToolCallMode

/**
 * 发送请求时不带工具定义，并不能保证服务端不返回调用。以本轮实际模型配置为准，
 * 不把纯聊天、工具停用或收束轮的响应交给执行器；原始调用仍交给结论判定，避免误报完成。
 */
internal fun dispatchableLaneCalls(
    model: ModelConfig,
    structuredCalls: List<ApiToolCallSpec>,
    textNormalization: TextToolCallCodec.Normalization,
): List<ApiToolCallSpec> {
    if (model.pureChatMode || model.toolCallMode == ToolCallMode.DISABLED) return emptyList()
    return TextToolCallCodec.resolveCalls(structuredCalls, textNormalization)
}
