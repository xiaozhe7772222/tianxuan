package top.wkbin.tianxuan.core.database

import androidx.room.testing.MigrationTestHelper
import androidx.sqlite.db.SupportSQLiteDatabase
import androidx.sqlite.db.framework.FrameworkSQLiteOpenHelperFactory
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** 天玄与太墟在 Room 53 后分叉。不要用相同的版本号推断两个库的表结构相同。 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class FusionDataContinuityTest {
    @get:Rule
    val helper = MigrationTestHelper(
        InstrumentationRegistry.getInstrumentation(),
        AppDatabase::class.java,
        emptyList(),
        FrameworkSQLiteOpenHelperFactory(),
    )

    private fun path(name: String) =
        InstrumentationRegistry.getInstrumentation().targetContext.getDatabasePath(name).absolutePath

    private fun upgrade(path: String) =
        helper.runMigrationsAndValidate(path, SCHEMA_VERSION, true, *ALL_MIGRATIONS.toTypedArray())

    private fun SupportSQLiteDatabase.scalar(sql: String) =
        query(sql).use { cursor ->
            assertTrue("missing row: $sql", cursor.moveToFirst())
            cursor.getString(0).also { assertFalse("duplicate row: $sql", cursor.moveToNext()) }
        }

    @Test
    fun oldSessionAndCustomSkillPreserveTextAndIntent() {
        val dbPath = path("fusion-prompt-53.db")
        val prompt = "  保留原文🌌\r\n{{PROJECT}} 'quoted'\n\t"
        val queued = """{"text":"继续 📚","mode":"plan"}"""
        helper.createDatabase(dbPath, 53).use { db ->
            db.execSQL(
                "INSERT INTO agent_skills " +
                    "(id,name,description,systemPrompt,iconName,isEnabled,isBuiltin,isImmutable,category) " +
                    "VALUES ('skill','自定义','说明',?,'Star',1,0,0,'dev')",
                arrayOf(prompt),
            )
            db.execSQL(
                "INSERT INTO harness_sessions " +
                    "(id,title,createdAt,updatedAt,workspace,projectType,approvalMode,runMode) " +
                    "VALUES ('s','保留标题',1,2,'/home/工作区','android','ask','plan')",
            )
            db.execSQL(
                "INSERT INTO harness_queue_items (id,sessionId,laneName,queueType,createdAt,payloadJson) " +
                    "VALUES ('q','s','main','followup',3,?)",
                arrayOf(queued),
            )
            db.execSQL(
                "INSERT INTO terminal_sessions (id,label,workingDirectory,createdAt,sortOrder,distributionId) " +
                    "VALUES ('t','终端','/home/工作区',4,0,'debian')",
            )
        }

        upgrade(dbPath).use { db ->
            assertEquals(prompt, db.scalar("SELECT systemPrompt FROM agent_skills WHERE id='skill'"))
            assertEquals(queued, db.scalar("SELECT payloadJson FROM harness_queue_items WHERE id='q'"))
            assertEquals(
                "debian:/home/工作区",
                db.scalar("SELECT distributionId || ':' || workingDirectory FROM terminal_sessions WHERE id='t'"),
            )
            assertEquals(
                "ask:plan",
                db.scalar(
                    "SELECT approvalMode || ':' || runMode FROM harness_sessions WHERE id='s' " +
                        "AND parentSessionId IS NULL AND isSeeded=0 AND origin IS NULL AND delegationDepth IS NULL",
                ),
            )
        }
    }

    @Test
    fun tianXuanOnlyRecordsSurviveLineageMigration() {
        val dbPath = path("fusion-knowledge-56.db")
        val vector = byteArrayOf(0, -1, 42, 7)
        helper.createDatabase(dbPath, 56).use { db ->
            db.execSQL(
                "INSERT INTO kb_documents (id,name,source,contentHash,status,chunkCount,createdAt,updatedAt) " +
                    "VALUES ('doc','保留文档','text','abc','ready',1,1,2)",
            )
            db.execSQL(
                "INSERT INTO kb_chunks (id,docId,chunkIndex,text,embedding,tokenCount) " +
                    "VALUES ('chunk','doc',0,'原始片段',?,4)",
                arrayOf(vector),
            )
            db.execSQL(
                "INSERT INTO subagent_tasks " +
                    "(id,sessionId,laneName,taskName,status,description,profileId,currentStep,createdAt,updatedAt) " +
                    "VALUES ('task','s','main','检查','pending','文本','profile',3,1,2)",
            )
            db.execSQL(
                "INSERT INTO workflows (id,name,description,category,isBuiltin,jsonContent,updatedAt) " +
                    "VALUES ('flow','例程','','custom',0,'{}',1)",
            )
            db.execSQL(
                "INSERT INTO workflow_schedules " +
                    "(id,workflowId,name,enabled,repeatType,cronExpression,variablesJson,workspacePath,createdAt) " +
                    "VALUES ('sched','flow','日程',0,'CRON','0 7 * * 1','{}','/home/工作区',1)",
            )
        }

        upgrade(dbPath).use { db ->
            db.query("SELECT c.embedding FROM kb_chunks c JOIN kb_documents d ON d.id=c.docId WHERE c.id='chunk'").use {
                assertTrue(it.moveToFirst())
                assertArrayEquals(vector, it.getBlob(0))
            }
            assertEquals("3", db.scalar("SELECT currentStep FROM subagent_tasks WHERE id='task' AND status='pending'"))
            assertEquals(
                "0 7 * * 1",
                db.scalar("SELECT cronExpression FROM workflow_schedules WHERE id='sched' AND enabled=0"),
            )
            db.query("PRAGMA foreign_key_check").use { assertFalse(it.moveToFirst()) }
        }
    }
}
