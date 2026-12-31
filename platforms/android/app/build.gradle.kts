plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "com.muzixy.clash"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.muzixy.clash"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.9"
        // 与 Clash-App/VERSION 同步；发布流水线从根目录 VERSION 注入。
        buildConfigField("String", "CORE_VERSION", "\"0.1.9\"")
    }

    buildFeatures {
        buildConfig = true
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildToolsVersion = "35.0.0"
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")

    // S-A1 PoC：由 gomobile bind 生成后放入 app/libs/clash-core.aar 并启用：
    // implementation(files("libs/clash-core.aar"))
    // 生成命令：gomobile bind -target=android -androidapi=26 \
    //   -javapkg=com.muzixy.clashcore -o platforms/android/app/libs/clash-core.aar ./mobile
}
