import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

// The shared squirelworks debug keystore (byte-for-byte the one the HSK and
// JLPT apps commit). Not a Play upload key; the password is Android's standard
// debug password. Release signing is out of scope until Brian decides on it.
val debugKeystore = rootProject.file("debug.keystore")

android {
    namespace = "com.squirelworks.acorn"
    compileSdk = 37
    defaultConfig {
        applicationId = "com.squirelworks.acorn"
        minSdk = 24
        targetSdk = 36
        versionCode = 8
        versionName = "0.6.1"
    }
    signingConfigs {
        getByName("debug") {
            storeFile = debugKeystore
            storePassword = "android"
            keyAlias = "androiddebugkey"
            keyPassword = "android"
        }
    }
    buildTypes {
        getByName("debug") {
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    androidResources {
        // Disc media is already compressed; store it as-is (the wasm compresses well).
        noCompress += listOf("opus", "woff2", "webp")
    }
}

dependencies {
    implementation("androidx.activity:activity:1.10.1")
}
