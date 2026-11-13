plugins {
    kotlin("jvm") version "2.4.21"
    id("org.jetbrains.kotlin.plugin.compose") version "2.4.21"
    id("org.jetbrains.compose") version "1.12.2"
    application
}

kotlin {
    jvmToolchain(21)
}

dependencyLocking {
    lockAllConfigurations()
}

dependencies {
    implementation(compose.desktop.currentOs)
}

application {
    mainClass.set("BenchmarkKt")
    applicationDefaultJvmArgs = listOf("-Dfile.encoding=UTF-8", "-Xms256m", "-Xmx2048m")
}
