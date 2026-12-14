import com.android.build.api.dsl.ApplicationExtension
import com.android.build.api.variant.ApplicationAndroidComponentsExtension
import java.io.FileInputStream
import java.security.MessageDigest
import java.util.Properties
import java.util.zip.ZipFile
import javax.inject.Inject
import org.gradle.process.ExecOperations
import org.gradle.kotlin.dsl.configure
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

// 语义化版本号：x.y.z，可带 -rc1 / -dev 之类预发布后缀。
// 不用 \d+\.\d+\.\d+ 之外的花样，是为了让客户端的 parts() 分段比较有确定语义。
val SEMVER_PATTERN = Regex("""\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?""")

// 版本号真源在根 gradle.properties（tianxuan.versionName / tianxuan.versionCode）。
// 曾经写死在这里，而 release.sh 另收一个位置参数、CI 再 grep 本文件反解一次，
// 三处独立来源会各自漂移——最坏情况是构建出 versionName 与 tag 不符的 APK，
// 客户端「检查更新」按 versionName 语义比对，会判定不出该有的更新。
val appVersionName: String = providers.gradleProperty("tianxuan.versionName").orNull?.trim().orEmpty()
val appVersionCodeRaw: String = providers.gradleProperty("tianxuan.versionCode").orNull?.trim().orEmpty()

require(SEMVER_PATTERN.matches(appVersionName)) {
    "tianxuan.versionName 必须形如 0.21.0（x.y.z，可带 -rc1 预发布后缀），实际为 \"$appVersionName\""
}
val appVersionCode: Int = appVersionCodeRaw.toIntOrNull()
    ?: error("tianxuan.versionCode 必须是正整数，实际为 \"$appVersionCodeRaw\"")
require(appVersionCode > 0) {
    "tianxuan.versionCode 必须为正整数（Android 用它判断能否覆盖安装），实际为 $appVersionCode"
}

// 是否对 release 变体启用 R8 混淆与资源压缩。
// 内测阶段为 false —— 混淆会让「崩溃堆栈不可读」，内测期排障本就依赖可读堆栈，
// 关掉同时也把构建时间从十分钟级压回分钟级。对外正式发布前改回 true 即可。
val tianxuanMinify: Boolean = providers.gradleProperty("tianxuan.minify")
    .orNull?.trim()?.toBooleanStrictOrNull()
    ?: false

// release 变体是否带 LeakCanary。默认 false，**不要因为「内测期需要排障」而默认打开**。
//
// 它是开发工具，装进给用户用的包会有三个直接后果（都不是理论风险，v0.21.0/v0.21.1 都实测到了）：
//
// 1. 桌面上多出一个「Leaks」小鸟图标应用。LeakCanary 通过自己注册的
//    LeakLauncherActivity 声明了 LAUNCHER intent-filter，用户点开它会启动
//    天玄进程。这是给开发者用的入口，不该出现在内测用户手机上——
//    内测群里的用户不是开发者，他们只会当成一个多余的 App。
// 2. 它靠 manifest 里的 ContentProvider（PlumberInstaller /
//    MainProcessAppWatcherInstaller）在 attachBaseContext 阶段自动初始化，
//    且会注册自己的 ComponentCallbacks2 与独立分析进程，
//    与宿主的 Application 初始化顺序、WorkManager Configuration.Provider
//    都存在冲突面——这是 release 包启动即闪退的高概率来源之一。
// 3. 每次泄漏都会 dump hprof 并解析，几十 MB 写入 + 强制 GC，
//    在平板上会明显卡顿，用户会归因为「天玄太耗电/太卡」。
//
// 真要在 release 包里排障，正确做法不是把 LeakCanary 打开，而是：
// 用 debug 包（带 .debug 后缀）复现后看报告；或看天玄自研的 crashReporter
// 与 logcat。release 包应保持干净。需要临时开启时用
// -Ptianxuan.leakcanary=true 构建，**不要改这里的默认值**。
val tianxuanLeakCanary: Boolean = providers.gradleProperty("tianxuan.leakcanary")
    .orNull?.trim()?.toBooleanStrictOrNull()
    ?: false

// TianXuanDev 双包构建开关：CI（.github/workflows/tianxuandev-build.yml）设 TIANXUAN_DEV_BUILD=1 时，
// 产出独立预览包 top.wkbin.tianxuan.dev / 应用名 TianXuanDev / 版本后缀 -dev，
// 与正式版（top.wkbin.tianxuan）及本地调试包（top.wkbin.tianxuan.debug）完全共存互不干扰。
val tianXuanDevBuild = System.getenv("TIANXUAN_DEV_BUILD") == "1"
// 只有拿不到旧预览签名时才走并行安装的 Debug 变体，不能冒充 .dev 的覆盖更新。
val tianXuanWorkbenchPreview = providers.gradleProperty("tianxuan.workbenchPreview").orNull == "true"
check(!tianXuanDevBuild || !tianXuanWorkbenchPreview) {
    "The regular dev preview and workbench side-by-side preview are mutually exclusive."
}

val tianXuanFlutterFrontend = providers.gradleProperty("tianxuan.flutterFrontend").orNull == "true"
check(!tianXuanFlutterFrontend || (tianXuanWorkbenchPreview && !tianXuanDevBuild)) {
    "The Flutter front-end is only available in its side-by-side preview."
}

val tianXuanFlutterLite = providers.gradleProperty("tianxuan.flutterLite").orNull == "true"
check(!tianXuanFlutterLite || tianXuanFlutterFrontend) {
    "Flutter Lite requires the side-by-side Flutter preview."
}

plugins {
    alias(libs.plugins.tianxuan.android.application)
    alias(libs.plugins.tianxuan.android.application.compose)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.androidx.baselineprofile)
}

extensions.configure<ApplicationExtension> {
    namespace = "top.wkbin.tianxuan"
    resourcePrefix = "tianxuan_"
    ndkVersion = "30.0.15729638"

    defaultConfig {
        applicationId = if (tianXuanDevBuild) "top.wkbin.tianxuan.dev" else "top.wkbin.tianxuan"
        minSdk = 29
        targetSdk = 37
        versionCode = appVersionCode
        versionName = appVersionName
        // 应用名统一走 manifest placeholder：TianXuanDev 构建显示 "TianXuanDev"，其余显示 "天玄"。
        manifestPlaceholders["appLabel"] = if (tianXuanDevBuild) "TianXuanDev" else "天玄"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk {
            abiFilters += "arm64-v8a"
        }
    }

    val keystorePropertiesFile = rootProject.file("keystore.properties").takeIf { it.exists() }
        ?: project.file("keystore.properties").takeIf { it.exists() }
    val keystoreProperties = Properties()
    if (keystorePropertiesFile != null) {
        keystoreProperties.load(FileInputStream(keystorePropertiesFile))
    }

    fun signingValue(environmentVariable: String, propertyName: String): String? =
        System.getenv(environmentVariable)?.takeIf { it.isNotBlank() }
            ?: keystoreProperties.getProperty(propertyName)?.takeIf { it.isNotBlank() }

    val signingStoreFilePath = signingValue("TIANXUAN_RELEASE_STORE_FILE", "storeFile")
    val signingStorePassword = signingValue("TIANXUAN_RELEASE_STORE_PASSWORD", "storePassword")
    val signingKeyAlias = signingValue("TIANXUAN_RELEASE_KEY_ALIAS", "keyAlias")
    val signingKeyPassword = signingValue("TIANXUAN_RELEASE_KEY_PASSWORD", "keyPassword")
    val signingValues = listOf(
        signingStoreFilePath,
        signingStorePassword,
        signingKeyAlias,
        signingKeyPassword,
    )
    //noinspection WrongGradleMethod
    val signingRequested = signingValues.any { it != null }
    //noinspection WrongGradleMethod
    val signingConfigured = signingValues.all { it != null }
    check(!signingRequested || signingConfigured) {
        "Release signing is only partially configured. Provide all TIANXUAN_RELEASE_* environment variables " +
            "or all entries in keystore.properties."
    }

    signingConfigs {
        create("release") {
            if (signingConfigured) {
                val storeFilePath = requireNotNull(signingStoreFilePath)
                val resolvedStoreFile = if (storeFilePath.startsWith("/") || storeFilePath.contains(":\\")) {
                    file(storeFilePath)
                } else {
                    rootProject.file(storeFilePath).takeIf { it.exists() } ?: project.file(storeFilePath)
                }
                storeFile = resolvedStoreFile
                storePassword = signingStorePassword
                keyAlias = signingKeyAlias
                keyPassword = signingKeyPassword
                // v3 签名（密钥轮换支持）。minSdk 29 只需 v2，但 v3 让日后更换密钥时
                // 新旧包可共存安装，不必强制用户先卸载——内测期就把这个能力装上，
                // 免得真要轮换密钥时才发现签名方案没跟上。
                enableV3Signing = true
            }
        }
    }

    if (tianXuanFlutterFrontend) {
        sourceSets.getByName("debug").apply {
            // AGP 9 built-in Kotlin does not compile .kt files from custom Java source directories.
            kotlin.srcDir("src/flutterFrontend/java")
            manifest.srcFile("src/flutterFrontend/AndroidManifest.xml")
        }
        sourceSets.getByName("testDebug").kotlin.srcDir("src/testFlutterFrontend/java")
    }

    buildTypes {
        debug {
            // TianXuanDev 双包构建：包名与应用名已在 defaultConfig 按 tianXuanDevBuild 分流，
            // 此处只控制后缀——本地调试包保持 top.wkbin.tianxuan.debug/-debug，
            // TianXuanDev 预览包（top.wkbin.tianxuan.dev）不再叠加额外后缀，版本后缀为 -dev。
            when {
                tianXuanFlutterFrontend -> {
                    applicationIdSuffix = if (tianXuanFlutterLite) ".flutterpreview.lite" else ".flutterpreview"
                    manifestPlaceholders["appLabel"] =
                        if (tianXuanFlutterLite) "天玄 · 朱雀轻量预览" else "天玄 · 朱雀预览"
                    versionNameSuffix = "-flutterpreview"
                }
                tianXuanWorkbenchPreview -> {
                    applicationIdSuffix = ".workbench"
                    manifestPlaceholders["appLabel"] = "天玄 工作台预览"
                    versionNameSuffix = "-workbench"
                }
                tianXuanDevBuild -> versionNameSuffix = "-dev"
                else -> {
                    applicationIdSuffix = ".debug"
                    versionNameSuffix = "-debug"
                }
            }
            if (signingConfigured && !tianXuanFlutterLite) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
        release {
            manifestPlaceholders["appLabel"] = if (tianXuanDevBuild) "TianXuanDev" else "天玄"
            // 内测阶段不开R8 混淆与资源压缩。
            //
            // 关闭的是「防反编译」，不是签名：签名是 Android 的安装前提，
            // 与保密无关，下面照样用 release keystore 签。
            //
            // 为什么仍要走 release 变体而不是直接发 debug 包：
            // debug 带 applicationIdSuffix=".debug"，包名是 top.wkbin.tianxuan.debug，
            // 与正式包 top.wkbin.tianxuan 是两个不同应用。用户先装内测包再装正式版时，
            // 会出现两个「天玄」并存、互相抢无障碍与输入法权限，且无法覆盖升级。
            //
            // 开关放在 gradle.properties：正式对外发布前把 tianxuan.minify 置 true 即可
            // 恢复混淆（proguard 规则已就绪，无需再改代码）。
            isMinifyEnabled = tianxuanMinify
            isShrinkResources = tianxuanMinify
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
            if (signingConfigured) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }

    packaging {
        dex {
            useLegacyPackaging = true
        }
        jniLibs {
            // PRoot is launched as an extracted ARM64 executable on Android 10+.
            useLegacyPackaging = true
            // TianXuan only supports arm64-v8a; Android AARs may also publish legacy/x86 ABIs.
            excludes += listOf(
                "**/armeabi-v7a/*.so",
                "**/x86/*.so",
                "**/x86_64/*.so",
            )
            // The PRoot tracee loader is an executable payload, not a JNI library.
            // Preserve the official package bytes instead of running AGP's strip tool.
            keepDebugSymbols += "**/libproot-loader.so"
        }
        resources {
            excludes += listOf(
                "/META-INF/{AL2.0,LGPL2.1}",
                "META-INF/LICENSE.md",
                "META-INF/LICENSE-notice.md",
                "META-INF/license.txt",
                "META-INF/notice.txt"
            )
        }
    }
}

// Generate just the Lite ARM64 engine from the same Flutter Maven dependency as the AAR.
// MERGED_NATIVE_LIBS is read-only in AGP 9.4; do not mutate its outputs or the Gradle cache.
abstract class StripFlutterEngine @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.NONE)
    abstract val engineJar: ConfigurableFileCollection

    @get:InputFile @get:PathSensitive(PathSensitivity.NONE)
    abstract val llvmStrip: RegularFileProperty

    @get:OutputDirectory
    abstract val jni: DirectoryProperty

    @TaskAction
    fun strip() {
        val entry = "arm64-v8a/libflutter.so"
        val original = temporaryDir.resolve("libflutter.so")
        ZipFile(engineJar.singleFile).use { jar ->
            val lib = checkNotNull(jar.getEntry("lib/$entry")) { "Missing Flutter ARM64 engine" }
            jar.getInputStream(lib).use { input ->
                original.outputStream().use { output -> input.copyTo(output) }
            }
        }
        val target = jni.file(entry).get().asFile
        target.parentFile.mkdirs()
        exec.exec { commandLine(llvmStrip.get().asFile, "--strip-unneeded", "-o", target, original) }
        check(target.length() in 1L until original.length()) { "Flutter engine did not shrink" }
    }
}

val flutterAar = "top.wkbin.tianxuan.flutterfront:flutter_release:1.0"
dependencies {
    if (tianXuanFlutterFrontend) {
        debugImplementation(flutterAar) {
            if (tianXuanFlutterLite) exclude(group = "io.flutter", module = "arm64_v8a_release")
        }
        add("debugImplementation", project(":runtime:browser"))
    }
    // Baseline Profile 运行时安装器：首帧前将打包进 APK 的 profile 提交给 ART 预编译。
    implementation(libs.androidx.profileinstaller)
    // 生成者模块：generateBaselineProfile 时由此拉起 macrobenchmark 采集
    baselineProfile(project(":baselineprofile"))
}

dependencies {
    // LeakCanary：排障主力。默认全关闭——避免桌面出现「Leaks」小鸟图标入口
    // （LeakCanary 2.x 会自动注册带 LAUNCHER intent-filter 的入口 Activity）。
    // 排障时用 -Ptianxuan.leakcanary=true 显式开启（debug 与 release 同时生效），
    // 内测包与本地调试包都不应默认带上该图标。
    if (tianxuanLeakCanary) {
        debugImplementation(libs.leakcanary.android)
        releaseImplementation(libs.leakcanary.android)
    }
    implementation(project(":core:common"))
    implementation(project(":core:model"))
    implementation(project(":core:database"))
    implementation(project(":core:network"))
    implementation(project(":core:security"))
    implementation(project(":core:datastore"))
    implementation(project(":runtime"))
    implementation(project(":project-template"))
    implementation(project(":tools"))
    implementation(project(":harness"))
    implementation(project(":feature:components"))
    implementation(project(":feature:chat"))
    implementation(project(":feature:workspace"))
    implementation(project(":feature:workflow"))
    implementation(project(":feature:navigation"))
    implementation(project(":feature:custom_iteration"))
    implementation(project(":feature:onboarding"))
    implementation(project(":feature:theme"))
    implementation(project(":feature:git"))

    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.core.splashscreen)
    implementation(libs.androidx.appcompat)
    implementation(libs.androidx.activity.compose)

    implementation(libs.bundles.compose.ui)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.lifecycle.runtime.compose)

    implementation(libs.bundles.koin.compose)
    // 工作流定时计划：WorkManager 到点触发 + Koin Worker 注入
    implementation(libs.androidx.work.runtime.ktx)
    implementation(libs.koin.workmanager)

    implementation(libs.bundles.room)

    implementation(libs.shizuku.provider)

    implementation(libs.okhttp)
    implementation(libs.ktor.client.core)
    // Android must use the AAR; the default JVM JAR does not package Android JNI libraries.
    implementation(libs.zstd) {
        artifact { type = "aar" }
    }
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.bundles.coroutines)

    testImplementation(libs.bundles.test.robolectric)
    testImplementation(libs.koin.test)
    testImplementation(libs.androidx.work.testing)
    // Robolectric on Java 25 requires the same ASM override as core:database.
    testImplementation(libs.bundles.asm.test)

    // ReleasePackageCleanlinessTest 直接读 gradle.properties 做断言，但 .properties
    // 不是 Kotlin 源文件，Gradle 不认为它是 testDebugUnitTest 的输入。
    // 于是改完 tianxuan.leakcanary 再跑测试，任务被判为 UP-TO-DATE 并复用旧结果——
    // 明明配置已改坏，8 项守卫依然全绿（实测踩过：改回 true 后仍是 BUILD SUCCESSFUL，
    // 读结果 XML 才发现文件时间戳还是改动前那次）。
    // 声明它为输入，配置一变就强制重跑，守卫才是真的。
    tasks.withType<Test>().configureEach {
        inputs.file(rootProject.file("gradle.properties"))
            .withPropertyName("gradleProperties")
            .withPathSensitivity(PathSensitivity.RELATIVE)
    }
}

val bundledProot = layout.projectDirectory.file(
    "src/main/jniLibs/arm64-v8a/libproot.so",
)
val bundledProotLoader = layout.projectDirectory.file(
    "src/main/jniLibs/arm64-v8a/libproot-loader.so",
)
val bundledPtyNative = layout.projectDirectory.file(
    "src/main/jniLibs/arm64-v8a/libpty_native.so",
)
val bundledRtk = layout.projectDirectory.file("src/main/assets/bin/rtk")
val bundledRtkSha256 = "ce9a4847940ea26169df818d6907cd99bac0257a59ed4cc6c4b647e41277ad94"

tasks.configureEach {
    if (name == "preBuild") {
        dependsOn(rootProject.tasks.named("architectureCheck"))
        doFirst {
            check(bundledProot.asFile.isFile && bundledProot.asFile.length() > 4096L) {
                "Missing ARM64 PRoot tracer. Run tools/prepare-proot-runtime.ps1 before building."
            }
            check(bundledProotLoader.asFile.isFile && bundledProotLoader.asFile.length() > 4096L) {
                "Missing ARM64 PRoot loader. Run tools/prepare-proot-runtime.ps1 before building."
            }
            if (bundledRtk.asFile.exists()) {
                check(bundledRtk.asFile.isFile && bundledRtk.asFile.length() > 1_000_000L) {
                    "Bundled RTK executable in app/src/main/assets/bin/rtk is corrupted or too small."
                }
                val rtkBytes = bundledRtk.asFile.readBytes()
                check(
                    rtkBytes.size >= 20 &&
                        rtkBytes[0] == 0x7F.toByte() && rtkBytes[1] == 'E'.code.toByte() &&
                        rtkBytes[2] == 'L'.code.toByte() && rtkBytes[3] == 'F'.code.toByte() &&
                        rtkBytes[18] == 0xB7.toByte() && rtkBytes[19] == 0x00.toByte(),
                ) {
                    "Bundled RTK must be an ELF AArch64 Linux executable."
                }
                val rtkSha256 = MessageDigest.getInstance("SHA-256")
                    .digest(rtkBytes)
                    .joinToString("") { "%02x".format(it) }
                check(rtkSha256 == bundledRtkSha256) {
                    "Bundled RTK SHA-256 mismatch. Expected $bundledRtkSha256, got $rtkSha256."
                }
            }
            // libpty_native 必须是 NDK/Bionic 构建：若依赖 glibc 的 libc.so.6，设备上
            // dlopen 必失败并静默回退到 script PTY 路径（PTY 回显问题会随之复发）。
            val ptyNativeBytes = bundledPtyNative.asFile.readBytes()
            val glibcMarker = "libc.so.6".toByteArray()
            check(ptyNativeBytes.size < glibcMarker.size ||
                (0..ptyNativeBytes.size - glibcMarker.size).none { offset ->
                    glibcMarker.indices.all { ptyNativeBytes[offset + it] == glibcMarker[it] }
                }) {
                "libpty_native.so is linked against glibc (libc.so.6). Rebuild it with the NDK " +
                    "aarch64-linux-android clang (see app/src/main/cpp/CMakeLists.txt)."
            }
        }
    }
}

extensions.configure<ApplicationAndroidComponentsExtension> {
    if (tianXuanFlutterLite) {
        // Resolve the engine version from the AAR's own POM, never from an independent version pin.
        val flutter = configurations.detachedConfiguration(dependencies.create(flutterAar))
        flutter.exclude(group = "io.flutter", module = "flutter_embedding_release")
        val engine = flutter.incoming.artifactView {
            componentFilter {
                it is org.gradle.api.artifacts.component.ModuleComponentIdentifier &&
                    it.group == "io.flutter" && it.module == "arm64_v8a_release"
            }
        }
        val stripPath = providers.gradleProperty("tianxuan.llvmStrip")
        val strip = tasks.register<StripFlutterEngine>("stripLiteFlutterEngine") {
            engineJar.from(engine.files)
            llvmStrip.fileProvider(stripPath.map { File(it) })
        }
        onVariants(selector().withBuildType("debug")) { variant ->
            checkNotNull(variant.sources.jniLibs).addGeneratedSourceDirectory(strip, StripFlutterEngine::jni)
        }
    }
    onVariants { variant ->
        val buildAppName = "tianxuan-v${appVersionName}-${variant.name}.apk"
        variant.outputs.forEach { output ->
            output.outputFileName.set(buildAppName)
        }
    }
}
