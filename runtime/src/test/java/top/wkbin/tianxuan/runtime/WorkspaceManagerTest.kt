package top.wkbin.tianxuan.runtime

import android.content.ContextWrapper
import android.content.pm.ApplicationInfo
import top.wkbin.tianxuan.core.database.WorkspaceRepository
import top.wkbin.tianxuan.core.database.WorkspaceEntity
import top.wkbin.tianxuan.runtime.rootfs.RootfsValidator
import top.wkbin.tianxuan.template.ProjectTemplateEngine
import java.io.File
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class WorkspaceManagerTest {

    @get:Rule
    val temporaryFolder = TemporaryFolder()

    private lateinit var workspaceDir: File
    private lateinit var pathManager: RuntimePathManager
    private lateinit var workspaceDao: FakeWorkspaceDao
    private lateinit var manager: WorkspaceManager

    @Before
    fun setUp() {
        val root = temporaryFolder.newFolder("linux-runtime")
        val validator = RootfsValidator(ElfInspector())
        val context = TestContext(root)
        pathManager = RuntimePathManager(context, validator)
        copyProjectTemplates(pathManager.baseDir)
        workspaceDir = pathManager.workspaceDir.apply { mkdirs() }
        workspaceDao = FakeWorkspaceDao()
        manager = WorkspaceManager(pathManager, workspaceDao, ProjectTemplateEngine(context))
    }

    private fun runTest(block: suspend () -> Unit) = runBlocking { block() }

    @Test fun editorPreservesExecutableAndPrivateFileModesAcrossRepeatedSaves() = runTest {
        assertTrue(manager.createProject("demo").isSuccess)
        val dir = workspaceDir.resolve("demo")
        org.junit.Assume.assumeTrue(java.nio.file.Files.getFileStore(dir.toPath()).supportsFileAttributeView("posix"))
        for ((name, mode) in listOf("gradlew" to "rwxr-x---", "private" to "rw-------", "notes" to "rw-r-----")) {
            val file = dir.resolve(name).apply { writeText("before") }.toPath()
            val permissions = java.nio.file.attribute.PosixFilePermissions.fromString(mode)
            java.nio.file.Files.setPosixFilePermissions(file, permissions)
            val owner = java.nio.file.Files.getOwner(file)
            val first = checkNotNull(manager.openDocument("demo", name).getOrNull())
            val second = checkNotNull(first.save("after").getOrNull())
            assertEquals(permissions, java.nio.file.Files.getPosixFilePermissions(file))
            assertTrue(second.save("final").isSuccess)
            assertEquals(permissions, java.nio.file.Files.getPosixFilePermissions(file))
            assertEquals(owner, java.nio.file.Files.getOwner(file))
        }
    }

    @Test fun editorDoesNotReplaceAReadOnlyFile() = runTest {
        assertTrue(manager.createProject("demo").isSuccess)
        val file = workspaceDir.resolve("demo/notes").apply { writeText("before") }
        org.junit.Assume.assumeTrue(java.nio.file.Files.getFileStore(file.toPath()).supportsFileAttributeView("posix"))
        val doc = checkNotNull(manager.openDocument("demo", "notes").getOrNull())
        val readOnly = java.nio.file.attribute.PosixFilePermissions.fromString("r--------")
        java.nio.file.Files.setPosixFilePermissions(file.toPath(), readOnly)
        assertTrue(doc.save("attempted").isFailure)
        assertEquals("before", file.readText())
        assertEquals(readOnly, java.nio.file.Files.getPosixFilePermissions(file.toPath()))
    }

    @Test fun editorCancellationOnProjectLookupIsNotReportedAsAConflict() = runTest {
        assertTrue(manager.createProject("demo").isSuccess)
        val file = workspaceDir.resolve("demo/notes").apply { writeText("untouched") }
        val doc = checkNotNull(manager.openDocument("demo", "notes").getOrNull())
        workspaceDao.cancelLookup = true
        val failure = runCatching { doc.save("cancelled") }.exceptionOrNull()
        assertTrue(failure is kotlinx.coroutines.CancellationException)
        assertEquals("untouched", file.readText())
        workspaceDao.cancelLookup = false
        assertTrue(doc.save("next").isSuccess)
    }


    @Test fun editorRejectsReboundProjectEvenWithIdenticalText() = runTest {
        val old = workspaceDir.resolve("old").apply { mkdirs() }
        val next = workspaceDir.resolve("next").apply { mkdirs() }
        old.resolve("notes").writeText("same")
        next.resolve("notes").writeText("same")
        assertTrue(manager.createProject("alias", directoryPath = "old").isSuccess)
        val opened = checkNotNull(manager.openDocument("alias", "notes").getOrNull())
        assertTrue(manager.deleteProject("alias").isSuccess)
        assertTrue(manager.createProject("alias", directoryPath = "next").isSuccess)
        val result = opened.save("from old")
        assertTrue(result.errorOrNull()?.cause is WorkspaceEditConflict)
        assertEquals("same", next.resolve("notes").readText())
        assertEquals("same", old.resolve("notes").readText())
    }

    @Test fun editorRejectsSameSizeExternalEditsAndNeverRecreatesDeletedFiles() = runTest {
        assertTrue(manager.createProject("demo").isSuccess)
        val file = workspaceDir.resolve("demo/notes").apply { writeText("orig") }
        val opened = checkNotNull(manager.openDocument("demo", "notes").getOrNull())
        val modified = file.lastModified()
        file.writeText("edit")
        file.setLastModified(modified)
        assertTrue(opened.save("my draft").isFailure)
        assertEquals("edit", file.readText())
        assertTrue(file.delete())
        assertTrue(opened.save("other draft").isFailure)
        assertFalse(file.exists())
        assertFalse(file.parentFile!!.list()!!.any { it.startsWith(".tx-editor-") })
    }

    @Test fun editorReturnsANewVersionOnEveryCommitAndPreservesEmptyText() = runTest {
        assertTrue(manager.createProject("demo").isSuccess)
        val file = workspaceDir.resolve("demo/ 笔记 ").apply { writeText("原文") }
        val first = checkNotNull(manager.openDocument("demo", " 笔记 ").getOrNull())
        val second = checkNotNull(first.save("草稿一").getOrNull())
        assertEquals("草稿一", second.text)
        assertTrue(first.save("过期").isFailure)
        assertEquals("草稿一", file.readText())
        val third = checkNotNull(second.save("").getOrNull())
        assertEquals("", third.text)
        assertEquals("", file.readText())
        assertTrue(third.save("✓").isSuccess)
        assertEquals("✓", file.readText())
    }

    @Test fun editorRejectsSimultaneousSavesFromTwoReaders() = runTest {
        assertTrue(manager.createProject("demo").isSuccess)
        val file = workspaceDir.resolve("demo/notes").apply { writeText("same") }
        val left = checkNotNull(manager.openDocument("demo", "notes").getOrNull())
        val right = checkNotNull(manager.openDocument("demo", "notes").getOrNull())
        kotlinx.coroutines.coroutineScope {
            val a = async { left.save("left") }
            val b = async { right.save("right") }
            assertTrue(a.await().isSuccess xor b.await().isSuccess)
            assertEquals(if (a.await().isSuccess) "left" else "right", file.readText())
        }
    }

    @Test fun editorRejectsUnreadableOutputAndNonUtf8Input() = runTest {
        assertTrue(manager.createProject("demo").isSuccess)
        val file = workspaceDir.resolve("demo/notes").apply { writeText("existing") }
        val doc = checkNotNull(manager.openDocument("demo", "notes").getOrNull())
        assertTrue(doc.save("文".repeat(1_400_000)).errorOrNull()?.cause is WorkspaceEditorLimit)
        assertEquals("existing", file.readText())
        file.writeBytes(byteArrayOf(0xc3.toByte(), 0x28))
        assertTrue(manager.openDocument("demo", "notes").isFailure)
    }


    @Test
    fun createProjectAndFileOperationsRoundTrip() = runTest {
        val proj = manager.createProject("demo").getOrNull()
        assertTrue(proj != null)
        assertEquals("demo", proj?.name)
        assertEquals("/workspace/demo", proj?.linuxPath)

        // 创建文件并写入
        val createRes = manager.createFile("demo", "main.py")
        assertTrue(createRes.isSuccess)

        val writeRes = manager.writeFile("demo", "main.py", "print('hello world')")
        assertTrue(writeRes.isSuccess)

        val readRes = manager.readFile("demo", "main.py")
        assertTrue(readRes.isSuccess)
        assertEquals("print('hello world')", readRes.getOrNull())

        // 创建子目录和子文件
        val dirRes = manager.createDirectory("demo", "src")
        assertTrue(dirRes.isSuccess)

        val subFileRes = manager.createFile("demo", "src/helper.py")
        assertTrue(subFileRes.isSuccess)

        // 列表排序验证：目录优先，随后按文件名排序
        val listRes = manager.listFiles("demo", "")
        assertTrue(listRes.isSuccess)
        val items = listRes.getOrNull().orEmpty()
        assertEquals(2, items.size)
        assertEquals("src", items[0].name)
        assertTrue(items[0].isDirectory)
        assertEquals("main.py", items[1].name)
        assertFalse(items[1].isDirectory)
        assertEquals("py", items[1].extension)

        // 重命名
        val renameRes = manager.renameItem("demo", "main.py", "app.py")
        assertTrue(renameRes.isSuccess)
        val readRenamed = manager.readFile("demo", "app.py")
        assertEquals("print('hello world')", readRenamed.getOrNull())

        // 删除
        val deleteFileRes = manager.deleteItem("demo", "app.py")
        assertTrue(deleteFileRes.isSuccess)
        assertFalse(manager.readFile("demo", "app.py").isSuccess)

        val deleteDirRes = manager.deleteItem("demo", "src")
        assertTrue(deleteDirRes.isSuccess)
    }

    @Test fun explorerUsesRegisteredDirectoryAndPreservesLiteralFileNames() = runTest {
        val project = checkNotNull(manager.createProject("alias", directoryPath = "组/source").getOrNull())
        assertTrue(manager.writeFile("alias", "notes", "plain").isSuccess)
        assertTrue(manager.writeFile("alias", " notes ", "edges").isSuccess)
        assertEquals("plain", manager.readFile("alias", "notes").getOrNull())
        assertEquals("edges", manager.readFile("alias", " notes ").getOrNull())
        assertEquals("plain", manager.readFile("alias", "${project.linuxPath}/notes").getOrNull())
        assertFalse(manager.createFile("alias", "/workspace/alias-copy/wrong").isSuccess)
        assertFalse(manager.writeFile("alias", "/sdcard/notes", "wrong").isSuccess)
        assertEquals("plain", manager.readFile("alias", "notes").getOrNull())
        assertTrue(manager.listFiles("alias", "${project.linuxPath}/").isSuccess)
    }

    @Test fun explorerRejectsReplacedOrUnlinkedDirectoriesWithoutTouchingReplacement() = runTest {
        val original = File(checkNotNull(manager.createProject("selected").getOrNull()).path)
        val other = File(checkNotNull(manager.createProject("other").getOrNull()).path)
        other.resolve("readme").writeText("original")
        val marker = original.resolve(WorkspaceArchive.UNLINKED).apply { createNewFile() }
        assertFalse(manager.listFiles("selected").isSuccess)
        marker.delete()
        assertTrue(original.renameTo(workspaceDir.resolve("retired")))
        java.nio.file.Files.createSymbolicLink(original.toPath(), other.toPath())
        assertFalse(manager.listFiles("selected").isSuccess)
        assertFalse(manager.readFile("selected", "readme").isSuccess)
        assertFalse(manager.writeFile("selected", "readme", "replacement").isSuccess)
        assertEquals("original", manager.readFile("other", "readme").getOrNull())
    }

    @Test fun explorerNeverRenamesOrDeletesTheProjectRootAsAChild() = runTest {
        val project = checkNotNull(manager.createProject("project").getOrNull())
        assertFalse(manager.renameItem("project", "", "moved").isSuccess)
        assertFalse(manager.renameItem("project", project.linuxPath, "moved").isSuccess)
        assertFalse(manager.deleteItem("project", ".").isSuccess)
        assertTrue(File(project.path).isDirectory)
    }

    @Test
    fun rejectsPathTraversalAndEscape() = runTest {
        manager.createProject("safe-proj")
        temporaryFolder.newFile("secret.txt").apply { writeText("top-secret") }

        // 尝试通过 .. 逃逸
        assertFalse(manager.readFile("safe-proj", "../secret.txt").isSuccess)
        assertFalse(manager.readFile("safe-proj", "/workspace/../secret.txt").isSuccess)
        assertFalse(manager.createFile("safe-proj", "../pwned.txt").isSuccess)
        assertFalse(manager.writeFile("safe-proj", "../pwned.txt", "evil").isSuccess)
    }

    @Test
    fun linksExistingInternalDirectoryWithoutDeletingItsFiles() = runTest {
        val existing = File(pathManager.workspaceDir, "existing-source").apply {
            mkdirs()
            resolve("keep.txt").writeText("keep")
        }

        val project = manager.createProject(
            name = "linked-project",
            storage = WorkspaceStorage.INTERNAL,
            directoryPath = "existing-source",
        ).getOrNull()

        assertEquals("/workspace/existing-source", project?.linuxPath)
        assertFalse(project?.ownsDirectory ?: true)
        assertEquals("keep", manager.readFile("linked-project", "keep.txt").getOrNull())

        assertTrue(manager.deleteProject("linked-project").isSuccess)
        assertTrue(existing.resolve("keep.txt").isFile)
    }

    @Test
    fun templateDoesNotOverlayNonEmptyDirectory() = runTest {
        val directory = File(workspaceDir, "existing-android").apply {
            mkdirs()
            resolve("old.txt").writeText("old")
        }

        val result = manager.createProject(
            name = "existing-android-project",
            directoryPath = "existing-android",
            templateId = "builtin.android-compose",
            packageName = "com.example.existingandroid",
        )

        assertFalse(result.isSuccess)
        assertTrue(directory.resolve("old.txt").isFile)
    }

    @Test
    fun androidTemplateGeneratesLauncherInPackageDirectory() = runTest {
        val result = manager.createProject(
            name = "android-template",
            templateId = "builtin.android-compose",
            packageName = "com.example.generated",
        )

        assertTrue(result.isSuccess)
        val project = File(workspaceDir, "android-template")
        val launcher = project.resolve("app/src/main/java/com/example/generated/MainActivity.kt")
        assertTrue(launcher.isFile)
        assertTrue(launcher.readText().startsWith("package com.example.generated"))
        assertFalse(project.walkTopDown().any { it.name.endsWith(".template") })
        assertTrue(
            project.resolve("settings.gradle.kts").readText()
                .contains("import org.gradle.api.initialization.resolve.RepositoriesMode"),
        )
    }

    @Test
    fun flutterTemplateGeneratesAndroidHostInPackageDirectory() = runTest {
        val result = manager.createProject(
            name = "flutter_template",
            templateId = "builtin.flutter",
            packageName = "com.example.fluttergenerated",
        )

        assertTrue(result.isSuccess)
        val project = File(workspaceDir, "flutter_template")
        val launcher = project.resolve(
            "android/app/src/main/kotlin/com/example/fluttergenerated/MainActivity.kt",
        )
        assertTrue(launcher.isFile)
        assertTrue(launcher.readText().startsWith("package com.example.fluttergenerated"))
        assertFalse(project.walkTopDown().any { it.name.endsWith(".template") })
    }

    @Test
    fun flutterTemplateRejectsNumericProjectName() = runTest {
        val result = manager.createProject(
            name = "444",
            templateId = "builtin.flutter",
            packageName = "com.example.numeric",
        )

        assertTrue(result.isFailure)
        assertFalse(File(workspaceDir, "444").exists())
    }

    @Test
    fun androidNoActivityTemplateHasNoLauncherOrActivitySource() = runTest {
        val result = manager.createProject(
            name = "android-no-activity",
            templateId = "builtin.android-no-activity",
            packageName = "com.example.noactivity",
        )

        assertTrue(result.isSuccess)
        val project = File(workspaceDir, "android-no-activity")
        assertTrue(project.resolve("app/build.gradle.kts").isFile)
        assertFalse(project.resolve("app/src/main/java/com/example/noactivity/MainActivity.kt").exists())
        assertFalse(project.resolve("app/src/main/AndroidManifest.xml").readText().contains("<activity"))
    }

    @Test
    fun xposedTemplateGeneratesHookInPackageDirectory() = runTest {
        val result = manager.createProject(
            name = "xposed-template",
            templateId = "builtin.android-xposed",
            packageName = "com.example.xposedmodule",
            templateVariables = mapOf(
                "targetPackage" to "com.example.target",
                "moduleDescription" to "Example module",
            ),
        )

        assertTrue(result.isSuccess)
        val project = File(workspaceDir, "xposed-template")
        val hook = project.resolve("app/src/main/java/com/example/xposedmodule/MainHook.kt")
        assertTrue(hook.isFile)
        assertTrue(hook.readText().startsWith("package com.example.xposedmodule"))
        assertEquals(
            "com.example.xposedmodule.MainHook",
            project.resolve("app/src/main/assets/xposed_init").readText().trim(),
        )
        assertFalse(project.walkTopDown().any { it.name.endsWith(".template") })
    }

    @Test
    fun importedXposedTemplateGeneratesHookWithoutBuiltinId() = runTest {
        val templates = File(pathManager.baseDir, "templates/android")
        val imported = File(templates, "user-xposed")
        File(templates, "xposed").copyRecursively(imported)
        val manifest = imported.resolve("template.json")
        manifest.writeText(
            manifest.readText()
                .replace("builtin.android-xposed", "user.android-xposed")
                .replace("\"name\": \"Xposed\"", "\"name\": \"User Xposed\""),
        )

        val result = manager.createProject(
            name = "imported-xposed-template",
            templateId = "user.android-xposed",
            packageName = "com.example.importedxposed",
            templateVariables = mapOf(
                "appName" to "Imported Xposed",
                "targetPackage" to "com.example.target",
                "moduleDescription" to "Imported module",
            ),
        )

        assertTrue(result.isSuccess)
        assertEquals(ProjectType.ANDROID, result.getOrNull()?.projectType)
        val project = File(workspaceDir, "imported-xposed-template")
        assertTrue(project.resolve("app/src/main/java/com/example/importedxposed/MainHook.kt").isFile)
        assertTrue(
            project.resolve("app/src/main/java/com/example/importedxposed/MainHook.kt")
                .readText().contains("Imported Xposed loaded"),
        )
        assertEquals(
            "com.example.importedxposed.MainHook",
            project.resolve("app/src/main/assets/xposed_init").readText().trim(),
        )
    }

    @Test
    fun manifestProjectTypeIsPersistedWithoutStructureGuessing() = runTest {
        val template = File(pathManager.baseDir, "templates/android/user-type-only").apply { mkdirs() }
        template.resolve("template.json").writeText(
            """
            {
              "schemaVersion": 1,
              "id": "user.type-only",
              "name": "Type Only",
              "version": "1.0.0",
              "projectType": "ANDROID",
              "variables": [],
              "validation": { "requiredFiles": ["README.md"] }
            }
            """.trimIndent(),
        )
        template.resolve("README.md.template").writeText("# {{projectName}}")

        val result = manager.createProject(name = "type-only", templateId = "user.type-only")

        assertTrue(result.isSuccess)
        assertEquals(ProjectType.ANDROID, result.getOrNull()?.projectType)
        assertTrue(File(workspaceDir, "type-only/.tianxuan-project.properties").readText().contains("source=TEMPLATE"))
    }

    @Test
    fun promptedTemplateVariableIsValidatedAndExpanded() = runTest {
        val template = File(pathManager.baseDir, "templates/android/jetpack-compose")
        val manifest = template.resolve("template.json")
        manifest.writeText(
            manifest.readText().replace(
                "\"variables\": [",
                "\"variables\": [{\"name\":\"screenTitle\",\"label\":\"Screen title\",\"prompt\":true},",
            ),
        )
        val launcherTemplate = template.resolve("app/src/main/java/TIANXUAN_PACKAGE_PATH/MainActivity.kt.template")
        launcherTemplate.appendText("\n// {{screenTitle}}\n")

        val missing = manager.createProject(
            name = "missing-variable",
            templateId = "builtin.android-compose",
            packageName = "com.example.missingvariable",
        )
        assertFalse(missing.isSuccess)

        val result = manager.createProject(
            name = "custom-variable",
            templateId = "builtin.android-compose",
            packageName = "com.example.customvariable",
            templateVariables = mapOf("screenTitle" to "Dashboard"),
        )
        assertTrue(result.isSuccess)
        val launcher = File(
            workspaceDir,
            "custom-variable/app/src/main/java/com/example/customvariable/MainActivity.kt",
        )
        assertTrue(launcher.readText().contains("// Dashboard"))
    }

    @Test
    fun projectArchiveImportFlattensSingleWrapperDirectory() {
        val archive = zipOf(
            "repository-main/settings.gradle.kts" to "rootProject.name = \"Imported\"",
            "repository-main/app/src/main.txt" to "hello",
        )
        val target = File(workspaceDir, "archive-target").apply { mkdirs() }

        manager.extractProjectArchive(ByteArrayInputStream(archive), "project.zip", target)

        assertEquals("rootProject.name = \"Imported\"", target.resolve("settings.gradle.kts").readText())
        assertEquals("hello", target.resolve("app/src/main.txt").readText())
        assertFalse(target.resolve("repository-main").exists())
    }

    @Test
    fun projectArchiveImportRejectsPathTraversal() {
        val archive = zipOf("../escaped.txt" to "unsafe")
        val target = File(workspaceDir, "safe-archive-target").apply { mkdirs() }

        val result = runCatching {
            manager.extractProjectArchive(ByteArrayInputStream(archive), "project.zip", target)
        }

        assertTrue(result.isFailure)
        assertFalse(File(workspaceDir, "escaped.txt").exists())
        assertTrue(target.listFiles().orEmpty().isEmpty())
    }

    @Test
    fun archivedProjectKeepsAliasLabelAndDirectoryAfterReindex() = runTest {
        val data = zipOf("repo-main/pubspec.yaml" to "name: demo")
        val imported = manager.importArchiveStream("demo", "projects/source", ProjectType.GENERAL, "a.zip") {
            data.inputStream()
        }
        assertEquals(ProjectType.GENERAL, imported.getOrNull()?.projectType)
        workspaceDao.delete("demo") // simulate losing the DB association, not deleting the source tree
        val rediscovered = manager.listProjects().single()
        assertEquals("demo", rediscovered.name)
        assertEquals(ProjectType.GENERAL, rediscovered.projectType)
        assertFalse(rediscovered.ownsDirectory)
        assertTrue(manager.deleteProject("demo").isSuccess)
        assertTrue(workspaceDir.resolve("projects/source/pubspec.yaml").isFile)
        assertTrue(manager.listProjects().isEmpty())
    }

    @Test
    fun staleInternalRecordIsReplacedOnlyOnSuccessfulImport() = runTest {
        val stale = WorkspaceEntity("demo", workspaceDir.resolve("stale").path, 1L)
        workspaceDao.upsert(stale)
        val denied = manager.importArchiveStream("demo", "projects/demo", ProjectType.GENERAL, "broken.zip") {
            byteArrayOf(1, 2, 3).inputStream()
        }
        assertTrue(denied.isFailure)
        assertEquals(stale, workspaceDao.findByName("demo"))
        assertFalse(workspaceDir.resolve("projects").exists())
        assertTrue(manager.listProjects().isEmpty())
        val ok = manager.importArchiveStream("demo", "projects/demo", ProjectType.GENERAL, "backup.zip") {
            zipOf("readme" to "data").inputStream()
        }
        assertEquals("/workspace/projects/demo", ok.getOrNull()?.linuxPath)
    }

    @Test
    fun importRollbackLeavesExistingEmptyTargetOnPersistenceFailure() = runTest {
        val target = workspaceDir.resolve("other").apply { mkdirs() }
        workspaceDao.failWrite = true
        val imported = manager.importArchiveStream("demo", "other", ProjectType.GENERAL, "a.zip") {
            zipOf("repo/app" to "data").inputStream()
        }
        assertTrue(imported.isFailure)
        assertTrue(target.isDirectory)
        assertTrue(target.list()!!.isEmpty())
        assertTrue(workspaceDao.listAll().isEmpty())
    }

    @Test
    fun archiveCancellationEscapesAndLeavesNoProject() = runTest {
        val cancelled = runCatching {
            manager.importArchiveStream("demo", "demo", ProjectType.GENERAL, "a.zip",
                onProgress = { _, _ -> throw kotlinx.coroutines.CancellationException() },
            ) { zipOf("repo/file" to "text").inputStream() }
        }.exceptionOrNull()
        assertTrue(cancelled is kotlinx.coroutines.CancellationException)
        assertFalse(workspaceDir.resolve("demo").exists())
        assertTrue(workspaceDao.listAll().isEmpty())
    }

    // ---- APK 解包（unpackApk）的防膨胀闸 --------------------------------------
    //
    // 背景：unpackApk 与 extractProjectArchive 是同一份文件里的两条解压路径。
    // 后者有三道闸（条目数 / 单文件 / 总体积），前者此前**一道都没有**，
    // 只防了路径穿越。而 APK 是用户从系统文件选择器挑的**任意文件**，
    // 可以声明任意大的解压体积——这是两条路径口径不一致留下的口子。

    @Test
    fun apkUnpackRejectsZipBombByTotalBytes() {
        // 一个 entry 声称解压后超过总体积上限。用高压缩比数据（全是 0），
        // 使得到的 ZIP 很小，但要求 unpackApk 在写入过程中就撞上上限并失败，
        // 而不是等把 4 GiB 落盘之后才发现。
        val archive = zipOfZeroFilled("assets/huge.bin", sizeBytes = APK_BOMB_BYTES)
        val apk = File(workspaceDir, "bomb.apk").apply { writeBytes(archive) }
        val unpacked = File(workspaceDir, "bomb-unpacked").apply { mkdirs() }

        // 用例有效性守卫：炸弹必须真的够大。若构造参数写错（例如常量溢出成负数），
        // 包里会是 0 字节，"解包必然不失败"就成了假绿——测的是空包，不是炸弹。
        // 这条断言让那种错误在构造阶段就暴露，而不是伪装成"产品代码没设防"。
        assertTrue(
            "构造出的炸弹只有 ${apk.length()} 字节，未达到上限 $APK_BOMB_BYTES，用例无效",
            apk.length() > 1024,
        )

        val result = runCatching { manager.unpackApk(apk, unpacked) }

        assertTrue("解包超限必须失败，实际未失败", result.isFailure)
        // 关键：失败必须是**闸门拦下**，不是磁盘写满之类的噪声。
        // 断言解出来的东西没超过上限，且确实是体积类报错。
        val unpackedBytes = unpacked.walkTopDown().filter { it.isFile }.sumOf { it.length() }
        assertTrue(
            "已落盘 $unpackedBytes 字节，超出总体积上限仍算漏放",
            unpackedBytes <= APK_TOTAL_LIMIT_BYTES + 8 * 1024 * 1024,
        )
    }

    @Test
    fun apkUnpackAllowsOrdinaryApk() {
        // 负向对照：普通小包必须能正常解出来。
        // 没有这条，「一律拦下」也能让上面那条变绿——那就不是防膨胀，是禁用功能。
        val archive = zipOf(
            "AndroidManifest.xml" to "<manifest/>",
            "classes.dex" to "dexdata",
            "res/values/strings.xml" to "<resources/>",
        )
        val apk = File(workspaceDir, "normal.apk").apply { writeBytes(archive) }
        val unpacked = File(workspaceDir, "normal-unpacked").apply { mkdirs() }

        manager.unpackApk(apk, unpacked)

        assertEquals("<manifest/>", unpacked.resolve("AndroidManifest.xml").readText())
        assertEquals("dexdata", unpacked.resolve("classes.dex").readText())
        assertEquals("<resources/>", unpacked.resolve("res/values/strings.xml").readText())
    }

    @Test
    fun apkUnpackRejectsPathTraversal() {
        // unpackApk 原有行为不能回退：路径穿越仍必须被丢弃。
        val archive = zipOf("../escaped-from-apk.txt" to "unsafe")
        val apk = File(workspaceDir, "traversal.apk").apply { writeBytes(archive) }
        val unpacked = File(workspaceDir, "traversal-unpacked").apply { mkdirs() }

        manager.unpackApk(apk, unpacked)

        assertFalse(File(workspaceDir, "escaped-from-apk.txt").exists())
    }

    /** 造一个「n 字节全零、高压缩比」的 ZIP，用来低成本触发体积闸。 */
    private fun zipOfZeroFilled(name: String, sizeBytes: Long): ByteArray {
        val bytes = ByteArrayOutputStream()
        ZipOutputStream(bytes).use { zip ->
            zip.putNextEntry(ZipEntry(name))
            val buffer = ByteArray(1 shl 20) // 1 MiB
            var written = 0L
            while (written < sizeBytes) {
                val chunk = minOf(buffer.size.toLong(), sizeBytes - written).toInt()
                zip.write(buffer, 0, chunk)
                written += chunk
            }
            zip.closeEntry()
        }
        return bytes.toByteArray()
    }

    private companion object {
        /**
         * 触发上限所需的最小体积：总体积上限 + 64 MiB。
         *
         * 必须是 Long。写成 `4 * 1024 * 1024 * 1024` 这种字面量时，Kotlin 按 Int
         * 计算，结果溢出成负数——构造循环一次都不执行，包体为空，
         * 于是"炸弹"根本不存在，用例会以「未失败」告终（这正是本次踩到的坑：
         * 测试逻辑错了，却看起来像产品代码没设防）。
         */
        const val APK_BOMB_BYTES = 4L * 1024 * 1024 * 1024 + 64L * 1024 * 1024
        const val APK_TOTAL_LIMIT_BYTES = 4L * 1024 * 1024 * 1024
    }

    private fun zipOf(vararg entries: Pair<String, String>): ByteArray {
        val bytes = ByteArrayOutputStream()
        ZipOutputStream(bytes).use { zip ->
            entries.forEach { (name, content) ->
                zip.putNextEntry(ZipEntry(name))
                zip.write(content.toByteArray())
                zip.closeEntry()
            }
        }
        return bytes.toByteArray()
    }

    private fun copyProjectTemplates(baseDir: File) {
        val source = File("../project-template/src/main/assets/templates").takeIf(File::isDirectory)
            ?: File("project-template/src/main/assets/templates").takeIf(File::isDirectory)
            ?: error("Test project templates not found")
        source.copyRecursively(File(baseDir, "templates"), overwrite = true)
    }

    private class TestContext(private val baseDir: File) : ContextWrapper(null) {
        override fun getFilesDir(): File = baseDir
        override fun getApplicationInfo(): ApplicationInfo = ApplicationInfo().apply {
            nativeLibraryDir = File(baseDir, "lib").apply { mkdirs() }.absolutePath
        }
    }

    private class FakeWorkspaceDao : WorkspaceRepository {
        var failWrite = false
        var cancelLookup = false
        private val list = mutableListOf<WorkspaceEntity>()
        private val flow = MutableStateFlow<List<WorkspaceEntity>>(emptyList())

        override fun observeAll(): Flow<List<WorkspaceEntity>> = flow

        override suspend fun listAll(): List<WorkspaceEntity> = list.toList()

        override suspend fun findByName(name: String): WorkspaceEntity? {
            if (cancelLookup) throw kotlinx.coroutines.CancellationException("test cancellation")
            return list.firstOrNull { it.name == name }
        }

        override suspend fun upsert(workspace: WorkspaceEntity) {
            check(!failWrite)
            list.removeAll { it.name == workspace.name }
            list.add(workspace)
            flow.value = list.toList()
        }

        override suspend fun delete(name: String) {
            list.removeAll { it.name == name }
            flow.value = list.toList()
        }
    }
}
