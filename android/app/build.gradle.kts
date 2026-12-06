plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "io.github.taegyu11.hidway"
    compileSdk = 35

    defaultConfig {
        applicationId = "io.github.taegyu11.hidway"
        minSdk = 30          // Android 11: wireless debugging, which Shizuku needs without a PC
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
        ndk { abiFilters += "arm64-v8a" }   // the bundled core is built for arm64 only
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            // Test signing; replace with your own key before sharing the APK.
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    // The core (jniLibs/arm64-v8a/libhidway.so) is an executable, not a JNI
    // library: keep it extracted on disk so it can be copied and run.
    packaging { jniLibs { useLegacyPackaging = true } }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
}

// Build the Rust core before packaging when cargo is installed. Without Rust,
// put a prebuilt core at src/main/jniLibs/arm64-v8a/libhidway.so instead.
val coreSo = projectDir.resolve("src/main/jniLibs/arm64-v8a/libhidway.so")
val hasCargo = try {
    ProcessBuilder("cargo", "--version").start().waitFor() == 0
} catch (e: Exception) {
    false
}
val buildCore by tasks.registering(Exec::class) {
    onlyIf { hasCargo }
    workingDir = rootProject.projectDir.parentFile
    commandLine("cargo", "build", "--release", "-p", "hidway-core", "--target", "aarch64-unknown-linux-musl")
    doLast {
        copy {
            from(rootProject.projectDir.parentFile.resolve("target/aarch64-unknown-linux-musl/release/hidway"))
            into(coreSo.parentFile)
            rename { "libhidway.so" }
        }
    }
}
val checkCore by tasks.registering {
    dependsOn(buildCore)
    doLast {
        if (!coreSo.exists()) throw GradleException("Rust core missing: install Rust or copy libhidway.so to $coreSo")
    }
}
tasks.named("preBuild") { dependsOn(checkCore) }

dependencies {
    implementation("dev.rikka.shizuku:api:13.1.5")
    implementation("dev.rikka.shizuku:provider:13.1.5")
    testImplementation("junit:junit:4.13.2")
    // android.jar only has stubs of org.json; unit tests need the real one.
    testImplementation("org.json:json:20240303")
}
