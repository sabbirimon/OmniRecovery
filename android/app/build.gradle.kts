plugins {
    id("com.android.application") version "9.2.1"
}

android {
    namespace = "local.omnirecovery.phone"
    compileSdk = 36

    defaultConfig {
        applicationId = "local.omnirecovery.phone"
        minSdk = 26
        targetSdk = 36
        versionCode = 15
        versionName = "0.3.15"
    }
}

dependencies {
    testImplementation("junit:junit:4.13.2")
}
