plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

dependencies {
    // WebViewAssetLoader serves the bundled web UI from a secure origin
    // (https://appassets.androidplatform.net) instead of file:// (which
    // Chromium CORS-blocks for scripts/styles).
    implementation("androidx.webkit:webkit:1.12.1")
}

android {
    namespace = "app.tarkiz"
    compileSdk = 35

    defaultConfig {
        applicationId = "app.tarkiz"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }
    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }
}

// Copy the shared web UI build into assets so the APK is self-contained.
// Run `npm run web:build` first (scripts/build-all.ps1 does this for you).
val copyWebAssets by tasks.registering(Copy::class) {
    val webDist = file("../../web/dist")
    if (webDist.exists()) {
        from(webDist)
    }
    into("src/main/assets/web")
}

tasks.named("preBuild") {
    dependsOn(copyWebAssets)
}
