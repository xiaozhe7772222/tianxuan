plugins {
    alias(libs.plugins.tianxuan.android.feature)
}

android {
    namespace = "top.wkbin.tianxuan.feature.settings"
}

dependencies {
    implementation(project(":feature:theme"))
    implementation(project(":core:datastore"))
    implementation(project(":core:database"))
    implementation(project(":core:network"))
    implementation(project(":core:model"))
    implementation(project(":runtime"))
    implementation(project(":tools"))
    implementation(project(":harness"))
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.appcompat)
    implementation(libs.androidx.activity.compose)
    implementation("androidx.documentfile:documentfile:1.0.1")
    implementation(libs.kotlinx.serialization.json)
    // LocalLiquidGlassBackdrop 的类型 LayerBackdrop 来自该库，类型推断需要它在 classpath 上
    implementation(libs.backdrop)
    implementation(libs.bundles.coil)

    testImplementation(libs.bundles.test.robolectric)
    testImplementation(libs.androidx.compose.ui.test.junit4)
    // Align Compose UI tests with androidx.test:core 1.7 (as in :feature:chat), not its older runner.
    constraints {
        testImplementation("androidx.test.espresso:espresso-core:3.7.0")
    }
    debugImplementation(libs.androidx.compose.ui.test.manifest)
}
