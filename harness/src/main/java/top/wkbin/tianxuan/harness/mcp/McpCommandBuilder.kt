package top.wkbin.tianxuan.harness.mcp

import top.wkbin.tianxuan.core.model.McpServerConfig

/**
 * Quoting helpers for the MCP STDIO PTY invocation. Kept separate so unit tests can lock down
 * command-line construction without spinning up a Linux session.
 */
class McpCommandBuilder() {
    fun commandLine(server: McpServerConfig): String {
        require(server.command.isNotBlank()) { "MCP STDIO server requires a non-blank command" }
        val argv = (listOf(server.command) + server.args).joinToString(" ", transform = ::shellQuote)
        return "stty raw -echo; exec " + argv
    }

    /** 长度分帧避免逗号、等号或空参数把不同的进程配置拼成同一指纹。 */
    fun fingerprint(server: McpServerConfig): String = buildString {
        fun part(value: String) { append(value.length).append(':').append(value) }
        part(server.command)
        append(server.args.size).append(';')
        server.args.forEach(::part)
        server.env.toSortedMap().forEach { (key, value) -> part(key); part(value) }
    }

    /**
     * 将内置 MCP 的默认 `--repository /workspace` 绑定到当前会话工作区。
     * 用户自定义路径保持不动；工作区为空或仍是 `/workspace` 时原样返回。
     */
    fun bindWorkspaceRepository(server: McpServerConfig, workspace: String): McpServerConfig {
        val repo = workspace.trim().trimEnd('/').takeIf { it.isNotBlank() } ?: return server
        val idx = server.args.indexOf("--repository")
        if (idx < 0 || idx + 1 >= server.args.size) return server
        if (server.args[idx + 1] != DEFAULT_REPOSITORY) return server
        if (repo == DEFAULT_REPOSITORY) return server
        return server.copy(args = server.args.toMutableList().also { it[idx + 1] = repo })
    }

    fun shellQuote(value: String): String {
        val escaped = value.replace("'", "'" + "\"" + "'" + "\"" + "'")
        return "'" + escaped + "'"
    }

    private companion object {
        const val DEFAULT_REPOSITORY = "/workspace"
    }
}
