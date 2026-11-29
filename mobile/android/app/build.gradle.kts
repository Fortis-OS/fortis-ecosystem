plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

// Wake-up push (docs/architecture §5.11) uses the user's own Firebase project. Its
// google-services.json is not committed: it is read from $FORTIS_FCM_CONFIG or
// ~/.config/fortis/google-services.json and turned into the string resources Firebase reads at
// start-up (what the google-services plugin would generate). Without it, push is off.
@Suppress("UNCHECKED_CAST")
val fcm: Map<String, String>? = run fcm@{
    val f = file(System.getenv("FORTIS_FCM_CONFIG") ?: "${System.getProperty("user.home")}/.config/fortis/google-services.json")
    if (!f.isFile) return@fcm null
    val gs = groovy.json.JsonSlurper().parse(f) as Map<String, Any>
    val info = gs["project_info"] as Map<String, Any>
    val client = (gs["client"] as List<Map<String, Any>>).firstOrNull {
        ((it["client_info"] as Map<String, Any>)["android_client_info"] as Map<String, Any>)["package_name"] == "com.fortis.mobile"
    } ?: run {
        logger.warn("${f.path} has no Android app com.fortis.mobile: building with push off")
        return@fcm null
    }
    mapOf(
        "google_app_id" to (client["client_info"] as Map<String, Any>)["mobilesdk_app_id"] as String,
        "gcm_defaultSenderId" to info["project_number"] as String,
        "google_api_key" to ((client["api_key"] as List<Map<String, Any>>)[0])["current_key"] as String,
        "project_id" to info["project_id"] as String,
    )
}

android {
    namespace = "com.fortis.mobile"
    compileSdk {
        version = release(36) {
            minorApiLevel = 1
        }
    }

    defaultConfig {
        applicationId = "com.fortis.mobile"
        minSdk = 28
        targetSdk = 36
        versionCode = 1
        versionName = "1.0"

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"

        fcm?.forEach { (name, value) -> resValue("string", name, value) }
        buildConfigField("boolean", "PUSH_ENABLED", (fcm != null).toString())
    }

    buildTypes {
        release {
            optimization {
                enable = false
            }
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_11
        targetCompatibility = JavaVersion.VERSION_11
    }
    buildFeatures {
        compose = true
        buildConfig = true
        resValues = true
    }
}

dependencies {
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.graphics)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    testImplementation(libs.junit)
    // Real org.json for JVM unit tests (Android's is a stub there)
    testImplementation("org.json:json:20240303")
    androidTestImplementation(platform(libs.androidx.compose.bom))
    androidTestImplementation(libs.androidx.compose.ui.test.junit4)
    androidTestImplementation(libs.androidx.espresso.core)
    androidTestImplementation(libs.androidx.junit)
    debugImplementation(libs.androidx.compose.ui.test.manifest)
    debugImplementation(libs.androidx.compose.ui.tooling)
    
    // fortis-bindings (UniFFI) — run scripts/build-rust.sh to produce jniLibs/
    implementation("net.java.dev.jna:jna:5.14.0@aar")

    // FortisMobile Dependencies
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    implementation("com.google.code.gson:gson:2.10.1")

    // Wake-up push (FCM); inert unless built with the user's google-services.json
    implementation("com.google.firebase:firebase-messaging:24.1.2")

    // ViewModel Compose
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.6.1")

    // CameraX
    val camerax_version = "1.4.0-rc01"
    implementation("androidx.camera:camera-core:${camerax_version}")
    implementation("androidx.camera:camera-camera2:${camerax_version}")
    implementation("androidx.camera:camera-lifecycle:${camerax_version}")
    implementation("androidx.camera:camera-view:${camerax_version}")

    // Navigation
    implementation("androidx.navigation:navigation-compose:2.7.7")

    // Biometrics and Security
    implementation("androidx.biometric:biometric-ktx:1.2.0-alpha05")

    // AppCompat and UI
    implementation("androidx.appcompat:appcompat:1.6.1")
    implementation("androidx.compose.material:material-icons-extended:1.6.0")
    
    // WorkManager
    implementation("androidx.work:work-runtime-ktx:2.9.0")
    
    // QR Scanning
    implementation("com.journeyapps:zxing-android-embedded:4.3.0")
    implementation("com.google.zxing:core:3.4.1")
}
