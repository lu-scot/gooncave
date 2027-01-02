import { readFileSync, writeFileSync } from 'node:fs';

const app = 'src-tauri/gen/android/app';
const manifest = `${app}/src/main/AndroidManifest.xml`;
const gradle = `${app}/build.gradle.kts`;
const xml = readFileSync(manifest, 'utf8');
const build = readFileSync(gradle, 'utf8');
const lock = readFileSync('../Cargo.lock', 'utf8');
const version = lock.match(/^name = "rustls-platform-verifier-android"\r?\nversion = "([\d.]+)"/m)?.[1];
if (!version) throw new Error('Check the Android verifier dependency in Cargo.lock');
const settings = 'android:allowBackup="false" android:networkSecurityConfig="@xml/network_security_config"';
let configured = xml.replace('android:usesCleartextTraffic="${usesCleartextTraffic}"', settings);
if (!configured.includes(settings)) throw new Error('Check the Tauri Android manifest template');
if (!configured.includes('android.permission.USE_BIOMETRIC')) {
  configured = configured.replace('<application', '<uses-permission android:name="android.permission.USE_BIOMETRIC" />\n    <uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />\n    <application');
}
if (!configured.includes('android.permission.POST_NOTIFICATIONS')) {
  configured = configured.replace('<application', '<uses-permission android:name="android.permission.POST_NOTIFICATIONS" />\n    <application');
}
if (!configured.includes('android.permission.RECEIVE_BOOT_COMPLETED')) {
  configured = configured.replace('<application', '<uses-permission android:name="android.permission.RECEIVE_BOOT_COMPLETED" />\n    <application');
}
if (!configured.includes('.SyncJob')) {
  configured = configured.replace('</application>', `
        <service android:name=".SyncJob" android:permission="android.permission.BIND_JOB_SERVICE" android:exported="true"/>
    </application>`);
}
if (!configured.includes('.SignInActivity')) {
  configured = configured.replace('</application>', `
        <activity android:name=".SignInActivity" android:exported="false" android:process=":login" android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|density|keyboard|keyboardHidden|navigation|uiMode|locale|layoutDirection|fontScale"/>
    </application>`);
}
if (!configured.includes('.ReceiveActivity')) {
  configured = configured.replace('</application>', `
        <activity android:name=".ReceiveActivity" android:exported="true" android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|density|keyboard|keyboardHidden|navigation|uiMode|locale|layoutDirection|fontScale">
            <intent-filter>
                <action android:name="android.intent.action.SEND"/>
                <action android:name="android.intent.action.SEND_MULTIPLE"/>
                <category android:name="android.intent.category.DEFAULT"/>
                <data android:mimeType="image/*"/>
                <data android:mimeType="video/*"/>
            </intent-filter>
        </activity>
    </application>`);
}
writeFileSync(manifest, configured);
const marker = '// Android certificate verifier';
writeFileSync(gradle, `${build.split(marker)[0].trimEnd()}

${marker}
repositories {
    maven {
        url = uri("https://raw.githubusercontent.com/rustls/rustls-platform-verifier/maven-archive/android-release-support/maven/")
        content { includeGroup("org.rustls") }
    }
}
val verifier = "org.rustls:rustls-platform-verifier:${version}"
dependencies {
    implementation(verifier)
    implementation("com.google.android.play:app-update:2.1.0")
    implementation("com.google.android.gms:play-services-auth:21.4.0")
    implementation("com.microsoft.onnxruntime:onnxruntime-android:1.30.0")
}
// Compressed libraries make the download less than half the size. Android extracts them at install.
android.packaging.jniLibs.useLegacyPackaging = true

// An app resource replaces the verifier's entire policy, including its revocation hosts.
val archive = configurations.detachedConfiguration(dependencies.create("$verifier@aar"))
val policyPath = "res/xml/network_security_config.xml"
val policy = zipTree(archive.singleFile).matching { include(policyPath) }.singleFile.readText()
val end = "</network-security-config>"
check(policy.contains(end) && policy.contains("<domain ")) { "Check the verifier network policy" }
val output = file("src/main/$policyPath")
output.parentFile.mkdirs()
output.writeText(policy.replace(end, """
    <domain-config cleartextTrafficPermitted="true">
        <domain includeSubdomains="false">127.0.0.1</domain>
        <domain includeSubdomains="false">tauri.localhost</domain>
    </domain-config>
</network-security-config>"""))
`);
