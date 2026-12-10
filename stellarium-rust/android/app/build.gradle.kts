plugins {
    id("com.android.application")
}

val appVersion = System.getenv("STELLARIUM_VERSION")?.takeIf { it.isNotBlank() } ?: "5.7.1"
val appCode = System.getenv("STELLARIUM_VERSION_CODE")?.toIntOrNull() ?: 571

android {
    namespace = "dev.vzxen.stellarium"
    compileSdk = 35

    defaultConfig {
        applicationId = "dev.vzxen.stellarium"
        minSdk = 29
        targetSdk = 35
        versionCode = appCode
        versionName = appVersion
    }

    signingConfigs {
        create("release") {
            val ksFile = file("stellarium.jks")
            val pwd = System.getenv("KS_PWD")
            val alias = System.getenv("KS_ALIAS")
            if (ksFile.exists() && ksFile.length() > 0 &&
                !pwd.isNullOrEmpty() && !alias.isNullOrEmpty()
            ) {
                storeFile = ksFile
                storePassword = pwd
                keyAlias = alias
                keyPassword = pwd
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            isShrinkResources = false
            vcsInfo.include = false
            val rel = signingConfigs.getByName("release")
            signingConfig = if (rel.storeFile != null) rel else signingConfigs.getByName("debug")
        }
        debug {
            val rel = signingConfigs.getByName("release")
            signingConfig = if (rel.storeFile != null) rel else signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        buildConfig = false
    }

    // Trunk output is copied into the APK here by copyWebAssets.
    sourceSets["main"].assets.srcDir(
        layout.buildDirectory.dir("generated/webassets").get().asFile
    )
}

val checkWebAssets by tasks.registering {
    doLast {
        if (!rootProject.file("../dist/index.html").isFile) {
            throw GradleException(
                "dist/index.html is missing; run `trunk build --release --public-url ./` first"
            )
        }
    }
}

val copyWebAssets by tasks.registering(Sync::class) {
    dependsOn(checkWebAssets)
    from(rootProject.file("../dist")) {
        exclude(".trunk-lock")
    }
    into(layout.buildDirectory.dir("generated/webassets/www"))
}

tasks.matching {
    it.name == "preBuild" || (it.name.startsWith("merge") && it.name.endsWith("Assets"))
}.configureEach {
    dependsOn(copyWebAssets)
}
