plugins {
    alias(libs.plugins.tianxuan.android.feature)
}

android {
    namespace = "top.wkbin.tianxuan.feature.knowledge"
}

dependencies {
    implementation(project(":core:database"))
    implementation(project(":core:datastore"))
    implementation(project(":harness"))
    implementation(project(":tools"))
    implementation(libs.bundles.compose.ui)
    implementation(libs.androidx.activity.compose)
    testImplementation(libs.bundles.test.robolectric)
    testImplementation(libs.bundles.asm.test)
    implementation(libs.backdrop)
    testImplementation(libs.androidx.compose.ui.test.junit4)
    debugImplementation(libs.androidx.compose.ui.test.manifest)
}
