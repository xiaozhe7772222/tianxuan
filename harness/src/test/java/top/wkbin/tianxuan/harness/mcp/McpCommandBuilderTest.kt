package top.wkbin.tianxuan.harness.mcp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertNotEquals
import org.junit.Test
import top.wkbin.tianxuan.core.model.McpServerConfig
import top.wkbin.tianxuan.core.model.McpTransportType

class McpCommandBuilderTest {
    private val builder = McpCommandBuilder()

    private fun gitServer(repository: String = "/workspace") = McpServerConfig(
        id = "mcp_git",
        name = "Git",
        transportType = McpTransportType.STDIO,
        command = "python3",
        args = listOf("-u", "/opt/tianxuan/scripts/git_mcp_server.py", "--repository", repository),
    )

    @Test
    fun distinctArgumentAndEnvironmentBoundariesNeverReuseAProcess() {
        val first = gitServer().copy(args = listOf("one,two"))
        val second = first.copy(args = listOf("one", "two"))
        assertNotEquals(builder.fingerprint(first), builder.fingerprint(second))
        val a = first.copy(env = mapOf("X" to "one,Y=two"))
        val b = first.copy(env = mapOf("X" to "one", "Y" to "two"))
        assertNotEquals(builder.fingerprint(a), builder.fingerprint(b))
        assertEquals(builder.fingerprint(b), builder.fingerprint(b.copy(env = mapOf("Y" to "two", "X" to "one"))))
    }

    @Test
    fun `bindWorkspaceRepository rewrites default workspace placeholder`() {
        val bound = builder.bindWorkspaceRepository(gitServer(), "/workspace/RelayGo")
        assertEquals("/workspace/RelayGo", bound.args.last())
    }

    @Test
    fun `bindWorkspaceRepository leaves custom repository untouched`() {
        val custom = gitServer("/home/user/repo")
        assertSame(custom, builder.bindWorkspaceRepository(custom, "/workspace/RelayGo"))
    }

    @Test
    fun `bindWorkspaceRepository no-ops for blank or root workspace`() {
        val server = gitServer()
        assertSame(server, builder.bindWorkspaceRepository(server, ""))
        assertSame(server, builder.bindWorkspaceRepository(server, "/workspace"))
        assertSame(server, builder.bindWorkspaceRepository(server, "/workspace/"))
    }
}
