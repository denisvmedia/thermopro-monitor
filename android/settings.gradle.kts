pluginManagement {
    repositories {
        google()
        mavenCentral {
            val mirror = providers.environmentVariable("HEATPLAN_MAVEN_CENTRAL_MIRROR").orNull
            if (mirror != null) url = uri(mirror)
        }
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral {
            val mirror = providers.environmentVariable("HEATPLAN_MAVEN_CENTRAL_MIRROR").orNull
            if (mirror != null) url = uri(mirror)
        }
        maven {
            url = uri("https://raw.githubusercontent.com/rustls/rustls-platform-verifier/maven-archive/android-release-support/maven/")
            content { includeModule("org.rustls", "rustls-platform-verifier") }
        }
    }
}

rootProject.name = "HeatPlan"
include(":app")
