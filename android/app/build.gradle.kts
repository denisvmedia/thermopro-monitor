plugins {
    id("com.android.application") version "8.13.2"
    id("org.jetbrains.kotlin.android") version "2.2.21"
    id("org.jetbrains.kotlin.plugin.compose") version "2.2.21"
}

val repository = rootDir.parentFile
val lockFile = repository.resolve("Cargo.lock")
val verifierVersion = Regex(
    """(?m)^name = "rustls-platform-verifier-android"\nversion = "([^"]+)"$""",
).find(lockFile.readText())?.groupValues?.get(1)
    ?: error("No Android certificate verifier version found in Cargo.lock")
val nativeOutput = layout.buildDirectory.dir("generated/heatplan")
val appVersionCode = providers.environmentVariable("HEATPLAN_ANDROID_VERSION_CODE").orNull?.let { value ->
    value.toIntOrNull()?.takeIf { it in 1..2_100_000_000 }
        ?: error("HEATPLAN_ANDROID_VERSION_CODE must be an integer from 1 to 2100000000.")
} ?: 1
val appVersionName = providers.environmentVariable("HEATPLAN_ANDROID_VERSION_NAME").orElse("0.1.0").get()
require(appVersionName.isNotBlank()) { "HEATPLAN_ANDROID_VERSION_NAME must not be blank." }

android {
    namespace = "uk.vojt.denis.thermopro.monitor"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    ndkVersion = "30.0.16248370"

    defaultConfig {
        applicationId = "uk.vojt.denis.thermopro.monitor"
        minSdk = 26
        targetSdk = 36
        versionCode = appVersionCode
        versionName = appVersionName
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { compose = true; buildConfig = true }
    sourceSets.named("main") {
        java.srcDir(nativeOutput.map { it.dir("kotlin") })
        jniLibs.srcDir(nativeOutput.map { it.dir("jniLibs") })
        assets.srcDir(nativeOutput.map { it.dir("assets") })
    }
    packaging {
        jniLibs.useLegacyPackaging = false
        resources.excludes += setOf("META-INF/AL2.0", "META-INF/LGPL2.1")
    }
}

kotlin { jvmToolchain(17) }

val ndkDirectory = androidComponents.sdkComponents.ndkDirectory
val buildRust = tasks.register<Exec>("buildRust") {
    workingDir(repository)
    inputs.files(
        repository.resolve("Cargo.toml"), lockFile,
        rootDir.resolve("scripts/build-rust.sh"), rootDir.resolve("LICENSE"),
    )
    inputs.dir(repository.resolve("core"))
    inputs.dir(repository.resolve("ffi"))
    inputs.property("ndkVersion", android.ndkVersion)
    outputs.dir(nativeOutput)
    doFirst {
        commandLine(
            "bash", rootDir.resolve("scripts/build-rust.sh").absolutePath,
            ndkDirectory.get().asFile.absolutePath,
            nativeOutput.get().asFile.absolutePath,
            layout.buildDirectory.dir("cargo").get().asFile.absolutePath,
        )
    }
}
tasks.named("preBuild") { dependsOn(buildRust) }

dependencies {
    val compose = platform("androidx.compose:compose-bom:2025.10.00")
    implementation(compose)
    androidTestImplementation(compose)
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("androidx.core:core-ktx:1.16.0")
    implementation("androidx.lifecycle:lifecycle-viewmodel-ktx:2.9.4")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.9.4")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.9.4")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.ui:ui")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    implementation("net.java.dev.jna:jna:5.18.1@aar")
    implementation("org.rustls:rustls-platform-verifier:$verifierVersion")

    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}
