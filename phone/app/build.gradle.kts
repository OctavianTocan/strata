plugins {
    id("com.android.application") version "9.4.1"
    id("org.jetbrains.kotlin.plugin.compose") version "2.5.0"
}

// Given by the update server, see server/build-phone. Without them the app builds for development and never updates itself.
fun given(name: String) = providers.gradleProperty(name).orNull ?: ""

android {
    namespace = "strata"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    defaultConfig {
        applicationId = "com.octaviantocan.strata"
        minSdk = 33
        targetSdk = 36
        versionCode = given("strata.number").ifEmpty { "1" }.toInt()
        versionName = given("strata.name").ifEmpty { "development" }
        buildConfigField("String", "UPDATES", "\"${given("strata.updates")}\"")
        // Every phone with Android 13 is 64-bit, and iroh's library is the largest part of the app.
        ndk { abiFilters += "arm64-v8a" }
    }
    buildFeatures { compose = true; buildConfig = true }
    signingConfigs {
        if (given("strata.keystore").isNotEmpty()) create("own") {
            storeFile = file(given("strata.keystore"))
            storePassword = file(given("strata.password")).readText().trim()
            keyAlias = "strata"
            keyPassword = storePassword
        }
    }
    buildTypes {
        // A test build stands next to the real app, with its own computers and entries.
        debug { applicationIdSuffix = ".test" }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "rules.pro")
            signingConfig = signingConfigs.findByName("own") ?: signingConfigs.getByName("debug")
        }
    }
    androidResources { localeFilters += "en" }
    // iroh also brings its Windows, Mac and Linux libraries along.
    packaging { resources.excludes += setOf("win32*/**", "darwin*/**", "linux*/**", "META-INF/**") }
}

kotlin {
    compilerOptions { optIn.addAll("androidx.compose.material3.ExperimentalMaterial3Api", "androidx.compose.material3.ExperimentalMaterial3ExpressiveApi", "kotlinx.coroutines.ExperimentalCoroutinesApi") }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("computer.iroh:iroh-android:2.0.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
    implementation("com.google.zxing:core:3.6.0")
}
