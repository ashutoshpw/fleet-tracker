plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// CI passes these as environment variables. Without a keystore the release
// build falls back to the debug key, so it installs but can't update an
// install signed with a different key.
val keystorePath: String? = System.getenv("FLEET_KEYSTORE_PATH")
val versionCodeFromCi: Int = System.getenv("FLEET_VERSION_CODE")?.toIntOrNull() ?: 1
val versionNameFromCi: String = System.getenv("FLEET_VERSION_NAME") ?: "0.1.0"

android {
    namespace = "app.w3dev.fleet"
    compileSdk = 36

    defaultConfig {
        applicationId = "app.w3dev.fleet"
        minSdk = 26
        targetSdk = 36
        versionCode = versionCodeFromCi
        versionName = versionNameFromCi
    }

    signingConfigs {
        if (keystorePath != null) {
            create("release") {
                storeFile = file(keystorePath)
                storePassword = System.getenv("FLEET_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("FLEET_KEY_ALIAS")
                keyPassword = System.getenv("FLEET_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = if (keystorePath != null) {
                signingConfigs.getByName("release")
            } else {
                signingConfigs.getByName("debug")
            }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    lint {
        abortOnError = true
        warningsAsErrors = false
    }
}

kotlin {
    jvmToolchain(17)
}

dependencies {
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.appcompat:appcompat:1.7.0")
    testImplementation("junit:junit:4.13.2")
}
