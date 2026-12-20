use crate::doctor::find_in_path;
use crate::manifest::{AppManifest, xml_escape};
use craftui_core::{CraftError, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

fn is_valid_ndk_root(dir: &Path) -> bool {
    dir.join("toolchains")
        .join("llvm")
        .join("prebuilt")
        .is_dir()
}

pub fn discover_android_ndk() -> Option<PathBuf> {
    for var in ["ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"] {
        if let Ok(val) = std::env::var(var) {
            let p = PathBuf::from(val);
            if is_valid_ndk_root(&p) {
                return Some(p);
            }
        }
    }

    let mut sdk_roots = Vec::new();
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(val) = std::env::var(var) {
            sdk_roots.push(PathBuf::from(val));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let h = PathBuf::from(home);
        sdk_roots.push(h.join("Android").join("Sdk"));
        sdk_roots.push(h.join("Library").join("Android").join("sdk"));
    }

    let mut ndk_dirs = Vec::new();
    for sdk in sdk_roots {
        let ndk_parent = sdk.join("ndk");
        if let Ok(entries) = std::fs::read_dir(&ndk_parent) {
            for entry in entries.flatten() {
                let p = entry.path();
                if is_valid_ndk_root(&p) {
                    ndk_dirs.push(p);
                }
            }
        }
    }
    ndk_dirs.sort();
    ndk_dirs.pop()
}

pub fn discover_adb() -> Option<PathBuf> {
    if let Some(p) = find_in_path("adb") {
        return Some(p);
    }
    if let Ok(home) = std::env::var("HOME") {
        let h = PathBuf::from(home);
        for cand in [
            h.join("Android/Sdk/platform-tools/adb"),
            h.join("Library/Android/sdk/platform-tools/adb"),
        ] {
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn ndk_toolchain_bin(ndk_root: &Path) -> Option<PathBuf> {
    let prebuilt = ndk_root.join("toolchains").join("llvm").join("prebuilt");
    for host in [
        "linux-x86_64",
        "darwin-arm64",
        "darwin-x86_64",
        "windows-x86_64",
    ] {
        let bin = prebuilt.join(host).join("bin");
        if bin.is_dir() {
            return Some(bin);
        }
    }
    None
}

pub fn android_abi_to_rust_target(abi: &str) -> Result<&'static str> {
    match abi.trim() {
        "arm64-v8a" => Ok("aarch64-linux-android"),
        "armeabi-v7a" => Ok("armv7-linux-androideabi"),
        "x86_64" => Ok("x86_64-linux-android"),
        "x86" => Ok("i686-linux-android"),
        other => Err(CraftError::Platform(format!(
            "unsupported Android ABI '{other}' (expected arm64-v8a, armeabi-v7a, x86_64, or x86)"
        ))),
    }
}

#[allow(dead_code)]
pub fn configure_android_ndk_env(cmd: &mut Command, ndk_root: &Path) -> Option<(PathBuf, PathBuf)> {
    configure_android_ndk_env_for_target(cmd, ndk_root, "aarch64-linux-android")
}

pub fn configure_android_ndk_env_for_target(
    cmd: &mut Command,
    ndk_root: &Path,
    rust_target: &str,
) -> Option<(PathBuf, PathBuf)> {
    let bin = ndk_toolchain_bin(ndk_root)?;
    let clang_prefix = match rust_target {
        "armv7-linux-androideabi" => "armv7a-linux-androideabi",
        other => other,
    };
    let mut best_api: Option<(u32, PathBuf, PathBuf)> = None;
    if let Ok(entries) = std::fs::read_dir(&bin) {
        for entry in entries.flatten() {
            let p = entry.path();
            let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(rest) = fname.strip_prefix(clang_prefix) else {
                continue;
            };
            let Some(api_str) = rest.strip_suffix("-clang++") else {
                continue;
            };
            if let Ok(api) = api_str.parse::<u32>() {
                let cc = bin.join(format!("{clang_prefix}{api}-clang"));
                if cc.is_file()
                    && best_api.as_ref().is_none_or(|(b, _, _)| {
                        api > *b && *b < 24 || (api >= 24 && (*b < 24 || api < *b))
                    })
                {
                    best_api = Some((api, cc, p));
                }
            }
        }
    }
    let (_, cc, cxx) = best_api?;
    let ar = bin.join("llvm-ar");
    let env_slug = rust_target.replace('-', "_");
    let upper_slug = env_slug.to_ascii_uppercase();
    for var in [format!("CC_{env_slug}"), format!("CC_{rust_target}")] {
        if std::env::var_os(&var).is_none() {
            cmd.env(var, &cc);
        }
    }
    for var in [format!("CXX_{env_slug}"), format!("CXX_{rust_target}")] {
        if std::env::var_os(&var).is_none() {
            cmd.env(var, &cxx);
        }
    }
    if ar.is_file() {
        for var in [format!("AR_{env_slug}"), format!("AR_{rust_target}")] {
            if std::env::var_os(&var).is_none() {
                cmd.env(var, &ar);
            }
        }
    }
    let linker_var = format!("CARGO_TARGET_{upper_slug}_LINKER");
    if std::env::var_os(&linker_var).is_none() {
        cmd.env(linker_var, &cc);
    }
    Some((cc, cxx))
}

#[allow(dead_code)]
pub fn emit_android_template(
    out_dir: &Path,
    app_name: &str,
    rust_lib_name: &str,
    built_so: Option<&Path>,
) -> Result<()> {
    emit_android_template_with_manifest(out_dir, app_name, rust_lib_name, built_so, None)
}

pub fn emit_android_template_with_manifest(
    out_dir: &Path,
    app_name: &str,
    rust_lib_name: &str,
    built_so: Option<&Path>,
    manifest_opt: Option<&AppManifest>,
) -> Result<()> {
    let abis = vec!["arm64-v8a".to_string()];
    let abi_sos: Vec<(String, PathBuf)> = built_so
        .map(|p| vec![("arm64-v8a".to_string(), p.to_path_buf())])
        .unwrap_or_default();
    emit_android_template_with_manifest_and_abis(
        out_dir,
        app_name,
        rust_lib_name,
        &abis,
        &abi_sos,
        manifest_opt,
    )
}

pub fn emit_android_template_with_manifest_and_abis(
    out_dir: &Path,
    app_name: &str,
    rust_lib_name: &str,
    abis: &[String],
    abi_sos: &[(String, PathBuf)],
    manifest_opt: Option<&AppManifest>,
) -> Result<()> {
    let effective_manifest = manifest_opt
        .cloned()
        .unwrap_or_else(|| AppManifest::with_app(app_name, AppManifest::sanitize_id(app_name)));

    let effective_abis: Vec<String> = if abis.is_empty() {
        vec!["arm64-v8a".to_string()]
    } else {
        abis.iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };
    let abi_filters_kotlin = effective_abis
        .iter()
        .map(|a| format!("\"{}\"", a.replace('"', "")))
        .collect::<Vec<_>>()
        .join(", ");

    let app_display_name = xml_escape(&effective_manifest.app.name);
    let app_id = effective_manifest.app.id.clone();
    let app_version = effective_manifest.app.version.clone();
    let min_sdk = effective_manifest.android.min_sdk;
    let target_sdk = effective_manifest.android.target_sdk;
    let version_code = effective_manifest.android.version_code;
    let permission_xml = effective_manifest.render_android_manifest_permissions_xml();

    let java_dir = out_dir.join("app/src/main/kotlin/dev/craftui/app");
    let res_values_dir = out_dir.join("app/src/main/res/values");
    std::fs::create_dir_all(&java_dir)
        .and_then(|_| std::fs::create_dir_all(&res_values_dir))
        .map_err(|e| CraftError::Platform(format!("failed creating android dirs: {e}")))?;
    for abi in &effective_abis {
        let jni_dir = out_dir.join("app/src/main/jniLibs").join(abi);
        std::fs::create_dir_all(&jni_dir)
            .map_err(|e| CraftError::Platform(format!("failed creating jniLibs/{abi}: {e}")))?;
    }

    let settings_gradle = format!(
        r#"pluginManagement {{
    repositories {{
        google()
        mavenCentral()
        gradlePluginPortal()
    }}
}}
dependencyResolutionManagement {{
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {{
        google()
        mavenCentral()
    }}
}}
rootProject.name = "{}"
include(":app")
"#,
        effective_manifest.app.name.replace('"', "\\\"")
    );
    let root_gradle = r#"plugins {
    id("com.android.application") version "8.6.1" apply false
    id("org.jetbrains.kotlin.android") version "2.0.21" apply false
}
"#;
    let app_gradle = format!(
        r#"plugins {{
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}}

android {{
    namespace = "dev.craftui.app"
    compileSdk = {target_sdk}

    defaultConfig {{
        applicationId = "{app_id}"
        minSdk = {min_sdk}
        targetSdk = {target_sdk}
        versionCode = {version_code}
        versionName = "{app_version}"
        ndk {{
            abiFilters += listOf({abi_filters_kotlin})
        }}
    }}

    buildFeatures {{
        prefab = true
    }}

    compileOptions {{
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }}
    kotlinOptions {{
        jvmTarget = "17"
    }}
}}

dependencies {{
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.activity:activity-ktx:1.9.3")
    implementation("androidx.biometric:biometric:1.1.0")
    implementation("androidx.games:games-activity:3.0.5")
}}
"#
    );

    let android_manifest = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android">
{permission_xml}    <application
        android:label="{app_display_name}"
        android:allowBackup="true"
        android:supportsRtl="true"
        android:theme="@style/Theme.CraftUI">
        <activity
            android:name=".MainActivity"
            android:exported="true"
            android:launchMode="singleTask"
            android:windowSoftInputMode="adjustResize"
            android:configChanges="orientation|keyboardHidden|keyboard|screenSize|smallestScreenSize|locale|layoutDirection|fontScale|screenLayout|density|uiMode">
            <meta-data
                android:name="android.app.lib_name"
                android:value="{rust_lib_name}" />
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"#
    );

    let styles_xml = r#"<?xml version="1.0" encoding="utf-8"?>
<resources>
    <style name="Theme.CraftUI" parent="Theme.AppCompat.DayNight.NoActionBar" />
</resources>
"#;

    let main_activity = format!(
        r#"package dev.craftui.app

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.BatteryManager
import android.os.Build
import android.os.Bundle
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.provider.Settings
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.view.HapticFeedbackConstants
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import androidx.activity.result.contract.ActivityResultContracts
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import androidx.core.app.ActivityCompat
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import com.google.androidgamesdk.GameActivity
import org.json.JSONObject

class MainActivity : GameActivity() {{
    companion object {{
        init {{
            System.loadLibrary("{rust_lib_name}")
        }}
        var instance: MainActivity? = null

        @JvmStatic
        fun launchCameraFromNative() {{
            instance?.launchCameraWithPermission()
        }}

        @JvmStatic
        fun launchGalleryFromNative() {{
            instance?.launchGalleryWithPermission()
        }}

        @JvmStatic
        fun showTauriWebViewNative() {{
            instance?.showWebView()
        }}

        @JvmStatic
        fun hideTauriWebViewNative() {{
            instance?.hideWebView()
        }}

        @JvmStatic
        fun dispatchMethodChannelFromNative(
            requestId: Long,
            channel: String,
            method: String,
            argsJson: String
        ) {{
            instance?.dispatchCraftUiMethodChannel(requestId, channel, method, argsJson)
        }}
    }}

    private var pendingPermRequestId: Long = 0L
    private var pendingFileRequestId: Long = 0L
    private var pendingCameraRequestId: Long = 0L
    private val pendingNotifRunnables = mutableMapOf<String, Runnable>()
    private val mediaPlayers = java.util.concurrent.ConcurrentHashMap<Long, android.media.MediaPlayer>()
    private val mediaMuted = java.util.concurrent.ConcurrentHashMap<Long, Boolean>()
    private val mediaVolumes = java.util.concurrent.ConcurrentHashMap<Long, Float>()
    private var lastReportedInsetsKey: String = ""

    private val cameraPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) {{ isGranted ->
        if (isGranted) {{
            openCameraIntent()
        }} else if (pendingCameraRequestId != 0L) {{
            val reqId = pendingCameraRequestId
            pendingCameraRequestId = 0L
            onNativeMethodChannelResult(
                reqId,
                false,
                JSONObject().put("error", "camera permission denied").toString()
            )
        }}
    }}

    private val galleryPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) {{ isGranted ->
        if (isGranted) {{
            openGalleryIntent()
        }} else if (pendingCameraRequestId != 0L) {{
            val reqId = pendingCameraRequestId
            pendingCameraRequestId = 0L
            onNativeMethodChannelResult(
                reqId,
                false,
                JSONObject().put("error", "gallery permission denied").toString()
            )
        }}
    }}

    private val takePictureLauncher = registerForActivityResult(
        ActivityResultContracts.TakePicturePreview()
    ) {{ bitmap ->
        val reqId = pendingCameraRequestId
        if (reqId != 0L) {{
            pendingCameraRequestId = 0L
            val out = JSONObject().put("source", "camera")
            if (bitmap != null) {{
                try {{
                    val file = java.io.File(cacheDir, "craftui_capture_${{System.currentTimeMillis()}}.png")
                    java.io.FileOutputStream(file).use {{ fos ->
                        bitmap.compress(android.graphics.Bitmap.CompressFormat.PNG, 95, fos)
                    }}
                    out.put("uri", Uri.fromFile(file).toString())
                    out.put("cancelled", false)
                    onNativeMethodChannelResult(reqId, true, out.toString())
                }} catch (e: Exception) {{
                    onNativeMethodChannelResult(
                        reqId,
                        false,
                        JSONObject().put("error", e.message ?: "failed saving captured image").toString()
                    )
                }}
            }} else {{
                out.put("uri", JSONObject.NULL)
                out.put("cancelled", true)
                onNativeMethodChannelResult(reqId, true, out.toString())
            }}
        }}
    }}

    private val pickImageLauncher = registerForActivityResult(
        ActivityResultContracts.GetContent()
    ) {{ uri ->
        val reqId = pendingCameraRequestId
        if (reqId != 0L) {{
            pendingCameraRequestId = 0L
            val out = JSONObject().put("source", "gallery")
            if (uri != null) {{
                out.put("uri", uri.toString())
                out.put("cancelled", false)
            }} else {{
                out.put("uri", JSONObject.NULL)
                out.put("cancelled", true)
            }}
            onNativeMethodChannelResult(reqId, true, out.toString())
        }}
    }}

    fun launchCameraWithPermission() {{
        runOnUiThread {{
            if (ContextCompat.checkSelfPermission(this, android.Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {{
                openCameraIntent()
            }} else {{
                cameraPermissionLauncher.launch(android.Manifest.permission.CAMERA)
            }}
        }}
    }}

    fun launchGalleryWithPermission() {{
        runOnUiThread {{
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {{
                openGalleryIntent()
            }} else if (ContextCompat.checkSelfPermission(this, android.Manifest.permission.READ_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED) {{
                openGalleryIntent()
            }} else {{
                galleryPermissionLauncher.launch(android.Manifest.permission.READ_EXTERNAL_STORAGE)
            }}
        }}
    }}

    private var overlayWebView: android.webkit.WebView? = null

    fun showWebView(url: String? = null, html: String? = null, xPx: Int = 0, yPx: Int = 0, wPx: Int = -1, hPx: Int = -1) {{
        runOnUiThread {{
            val wv = overlayWebView ?: android.webkit.WebView(this).also {{ view ->
                view.settings.javaScriptEnabled = true
                view.settings.domStorageEnabled = true
                view.addJavascriptInterface(object {{
                    @android.webkit.JavascriptInterface
                    fun postMessage(payloadJson: String) {{
                        try {{
                            nativeOnMethodChannelResult(0L, true, payloadJson)
                        }} catch (_: UnsatisfiedLinkError) {{}}
                    }}
                }}, "craftui_native")
                val root = window.decorView.findViewById<android.view.ViewGroup>(android.R.id.content)
                root.addView(view)
                overlayWebView = view
            }}
            val lp = android.widget.FrameLayout.LayoutParams(
                if (wPx > 0) wPx else android.view.ViewGroup.LayoutParams.MATCH_PARENT,
                if (hPx > 0) hPx else android.view.ViewGroup.LayoutParams.MATCH_PARENT
            ).apply {{
                leftMargin = xPx
                topMargin = yPx
            }}
            wv.layoutParams = lp
            wv.visibility = android.view.View.VISIBLE
            when {{
                !url.isNullOrBlank() -> wv.loadUrl(url)
                !html.isNullOrBlank() -> wv.loadDataWithBaseURL("https://craftui.local/", html, "text/html", "utf-8", null)
            }}
        }}
    }}

    fun hideWebView() {{
        runOnUiThread {{
            overlayWebView?.visibility = android.view.View.GONE
        }}
    }}

    private fun openCameraIntent() {{
        try {{
            takePictureLauncher.launch(null)
        }} catch (e: Exception) {{
            val reqId = pendingCameraRequestId
            pendingCameraRequestId = 0L
            if (reqId != 0L) {{
                onNativeMethodChannelResult(
                    reqId,
                    false,
                    JSONObject().put("error", e.message ?: "camera launcher unavailable").toString()
                )
            }}
        }}
    }}

    private fun openGalleryIntent() {{
        try {{
            pickImageLauncher.launch("image/*")
        }} catch (e: Exception) {{
            val reqId = pendingCameraRequestId
            pendingCameraRequestId = 0L
            if (reqId != 0L) {{
                onNativeMethodChannelResult(
                    reqId,
                    false,
                    JSONObject().put("error", e.message ?: "gallery launcher unavailable").toString()
                )
            }}
        }}
    }}

    private val permissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions()
    ) {{ grants ->
        val rationales = grants.keys.associateWith {{ perm ->
            ActivityCompat.shouldShowRequestPermissionRationale(this, perm)
        }}
        onNativePermissionResults(pendingPermRequestId, grants, rationales)
    }}

    private val openFilesLauncher = registerForActivityResult(
        ActivityResultContracts.OpenMultipleDocuments()
    ) {{ uris: List<Uri> ->
        onNativeFileDialogResults(pendingFileRequestId, uris.map {{ it.toString() }})
    }}

    private val openDirectoryLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocumentTree()
    ) {{ uri: Uri? ->
        onNativeFileDialogResults(pendingFileRequestId, uri?.let {{ listOf(it.toString()) }} ?: emptyList())
    }}

    private val saveFileLauncher = registerForActivityResult(
        ActivityResultContracts.CreateDocument("*/*")
    ) {{ uri: Uri? ->
        onNativeFileDialogResults(pendingFileRequestId, uri?.let {{ listOf(it.toString()) }} ?: emptyList())
    }}

    override fun onCreate(savedInstanceState: Bundle?) {{
        super.onCreate(savedInstanceState)
        instance = this
        hydrateCraftUiSecrets()
        WindowCompat.setDecorFitsSystemWindows(window, false)
        ViewCompat.setOnApplyWindowInsetsListener(window.decorView) {{ _, insets ->
            val safe = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
            val key = "${{safe.top}},${{safe.right}},${{safe.bottom}},${{safe.left}},${{ime.bottom}}"
            if (key != lastReportedInsetsKey) {{
                lastReportedInsetsKey = key
                try {{
                    nativeOnWindowInsets(safe.top, safe.right, safe.bottom, safe.left, ime.bottom)
                }} catch (_: UnsatisfiedLinkError) {{
                    // Native library not yet initialized
                }}
            }}
            insets
        }}
    }}

    fun requestCraftUiPermissions(requestId: Long, manifestPermissions: Array<String>) {{
        runOnUiThread {{
            pendingPermRequestId = requestId
            permissionLauncher.launch(manifestPermissions)
        }}
    }}

    fun checkCraftUiPermissionGranted(manifestPermission: String): Boolean {{
        return ContextCompat.checkSelfPermission(this, manifestPermission) == PackageManager.PERMISSION_GRANTED
    }}

    fun openCraftUiAppSettings() {{
        runOnUiThread {{
            val intent = Intent(
                Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.fromParts("package", packageName, null)
            )
            startActivity(intent)
        }}
    }}

    fun openCraftUiDocuments(requestId: Long, mimeTypes: Array<String>) {{
        runOnUiThread {{
            pendingFileRequestId = requestId
            openFilesLauncher.launch(if (mimeTypes.isEmpty()) arrayOf("*/*") else mimeTypes)
        }}
    }}

    fun openCraftUiDirectory(requestId: Long) {{
        runOnUiThread {{
            pendingFileRequestId = requestId
            openDirectoryLauncher.launch(null)
        }}
    }}

    fun saveCraftUiDocument(requestId: Long, suggestedName: String) {{
        runOnUiThread {{
            pendingFileRequestId = requestId
            saveFileLauncher.launch(suggestedName)
        }}
    }}

    fun triggerCraftUiHaptic(style: String) {{
        runOnUiThread {{
            val view = window.decorView
            when (style) {{
                "selection" -> view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                "heavy" -> vibrateOneShot(35L, 220)
                "medium" -> vibrateOneShot(20L, 150)
                "success", "warning", "error" -> vibrateOneShot(28L, 180)
                else -> vibrateOneShot(12L, 90)
            }}
        }}
    }}

    private fun vibrateOneShot(durationMs: Long, amplitude: Int) {{
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {{
            val vm = getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as? VibratorManager
            vm?.defaultVibrator?.vibrate(VibrationEffect.createOneShot(durationMs, amplitude))
        }} else {{
            @Suppress("DEPRECATION")
            val v = getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {{
                v?.vibrate(VibrationEffect.createOneShot(durationMs, amplitude))
            }}
        }}
    }}

    fun shareCraftUiContent(title: String?, text: String?, filePaths: Array<String>) {{
        runOnUiThread {{
            val uris = ArrayList<Uri>()
            for (fp in filePaths) {{
                if (fp.startsWith("content://") || fp.startsWith("file://")) {{
                    uris.add(Uri.parse(fp))
                }}
            }}
            val send = if (uris.size > 1) {{
                Intent(Intent.ACTION_SEND_MULTIPLE).apply {{
                    type = "*/*"
                    putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }}
            }} else if (uris.size == 1) {{
                Intent(Intent.ACTION_SEND).apply {{
                    type = "*/*"
                    putExtra(Intent.EXTRA_STREAM, uris[0])
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }}
            }} else {{
                Intent(Intent.ACTION_SEND).apply {{
                    type = "text/plain"
                }}
            }}
            text?.let {{ send.putExtra(Intent.EXTRA_TEXT, it) }}
            title?.let {{ send.putExtra(Intent.EXTRA_SUBJECT, it) }}
            startActivity(Intent.createChooser(send, title ?: "Share"))
        }}
    }}

    fun queryNetworkClassification(): Int {{
        val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return 0
        val network = cm.activeNetwork ?: return 1
        val caps = cm.getNetworkCapabilities(network) ?: return 1
        return when {{
            caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> 2
            caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> 3
            caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> 4
            else -> 0
        }}
    }}

    fun queryBatteryPercentAndCharging(): Pair<Int, Boolean> {{
        val bm = getSystemService(Context.BATTERY_SERVICE) as? BatteryManager ?: return Pair(-1, false)
        val pct = bm.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)
        val charging = bm.isCharging
        return Pair(pct, charging)
    }}

    private fun getOrCreateKeystoreKey(): SecretKey {{
        val alias = "craftui_secure_aes_gcm_key"
        val ks = KeyStore.getInstance("AndroidKeyStore").apply {{ load(null) }}
        (ks.getKey(alias, null) as? SecretKey)?.let {{ return it }}
        val keyGen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        keyGen.init(
            KeyGenParameterSpec.Builder(
                alias,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        return keyGen.generateKey()
    }}

    private fun encryptSecret(value: String): String {{
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKeystoreKey())
        val iv = Base64.encodeToString(cipher.iv, Base64.NO_WRAP)
        val ct = Base64.encodeToString(cipher.doFinal(value.toByteArray(Charsets.UTF_8)), Base64.NO_WRAP)
        return "$iv:$ct"
    }}

    private fun decryptSecret(encoded: String): String? {{
        val sep = encoded.indexOf(':')
        if (sep <= 0) return null
        return try {{
            val iv = Base64.decode(encoded.substring(0, sep), Base64.NO_WRAP)
            val ct = Base64.decode(encoded.substring(sep + 1), Base64.NO_WRAP)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, getOrCreateKeystoreKey(), GCMParameterSpec(128, iv))
            String(cipher.doFinal(ct), Charsets.UTF_8)
        }} catch (_: Exception) {{
            null
        }}
    }}

    private fun hydrateCraftUiSecrets() {{
        val prefs = getSharedPreferences("craftui_secure_keystore", Context.MODE_PRIVATE)
        val keys = ArrayList<String>()
        val values = ArrayList<String>()
        for ((k, raw) in prefs.all) {{
            val encoded = raw as? String ?: continue
            val dec = decryptSecret(encoded) ?: continue
            keys.add(k)
            values.add(dec)
        }}
        if (keys.isNotEmpty()) {{
            try {{
                nativeHydrateSecureEntries(keys.toTypedArray(), values.toTypedArray())
            }} catch (_: UnsatisfiedLinkError) {{
                // Native library not yet initialized
            }}
        }}
    }}

    fun writeAppSecret(key: String, value: String) {{
        val encrypted = try {{
            encryptSecret(value)
        }} catch (_: Exception) {{
            return
        }}
        getSharedPreferences("craftui_secure_keystore", Context.MODE_PRIVATE)
            .edit()
            .putString(key, encrypted)
            .apply()
    }}

    fun deleteAppSecret(key: String) {{
        getSharedPreferences("craftui_secure_keystore", Context.MODE_PRIVATE)
            .edit()
            .remove(key)
            .apply()
    }}

    private fun onNativePermissionResults(
        requestId: Long,
        grants: Map<String, Boolean>,
        rationales: Map<String, Boolean>
    ) {{
        val names = grants.keys.toTypedArray()
        val results = grants.values.map {{ if (it) 0 else -1 }}.toIntArray()
        val ratList = rationales.values.map {{ it }}.toBooleanArray()
        try {{
            nativeOnPermissionResults(requestId, names, results, ratList)
        }} catch (_: UnsatisfiedLinkError) {{
            // Native library not yet initialized or bridge unavailable
        }}
    }}

    private fun onNativeFileDialogResults(requestId: Long, uris: List<String>) {{
        try {{
            nativeOnFileDialogResults(requestId, uris.toTypedArray())
        }} catch (_: UnsatisfiedLinkError) {{
            // Native library not yet initialized or bridge unavailable
        }}
    }}

    private fun onNativeMethodChannelResult(requestId: Long, ok: Boolean, payloadJson: String) {{
        try {{
            nativeOnMethodChannelResult(requestId, ok, payloadJson)
        }} catch (_: UnsatisfiedLinkError) {{
            // Native library not yet initialized or bridge unavailable
        }}
    }}

    fun dispatchCraftUiMethodChannel(
        requestId: Long,
        channel: String,
        method: String,
        argsJson: String
    ) {{
        runOnUiThread {{
            val args = try {{
                if (argsJson.isBlank()) JSONObject() else JSONObject(argsJson)
            }} catch (_: Exception) {{
                JSONObject()
            }}
            when (channel) {{
                "dev.craftui.camera" -> handleCameraChannel(requestId, method)
                "dev.craftui.biometrics" -> handleBiometricsChannel(requestId, method, args)
                "dev.craftui.notifications" -> handleNotificationsChannel(requestId, method, args)
                "dev.craftui.url_launcher" -> handleUrlLauncherChannel(requestId, method, args)
                "dev.craftui.media" -> handleMediaChannel(requestId, method, args)
                else -> onNativeMethodChannelResult(
                    requestId,
                    false,
                    JSONObject().put("error", "unknown method channel: $channel").toString()
                )
            }}
        }}
    }}

    private fun handleCameraChannel(requestId: Long, method: String) {{
        if (pendingCameraRequestId != 0L) {{
            onNativeMethodChannelResult(
                requestId,
                false,
                JSONObject().put("error", "another camera or gallery request is already in progress").toString()
            )
            return
        }}
        when (method) {{
            "capturePhoto" -> {{
                pendingCameraRequestId = requestId
                launchCameraWithPermission()
            }}
            "pickImage" -> {{
                pendingCameraRequestId = requestId
                launchGalleryWithPermission()
            }}
            else -> onNativeMethodChannelResult(
                requestId,
                false,
                JSONObject().put("error", "unknown camera method: $method").toString()
            )
        }}
    }}

    private fun handleBiometricsChannel(requestId: Long, method: String, args: JSONObject) {{
        val authenticators = BiometricManager.Authenticators.BIOMETRIC_WEAK or
            BiometricManager.Authenticators.DEVICE_CREDENTIAL
        when (method) {{
            "isAvailable" -> {{
                val status = BiometricManager.from(this).canAuthenticate(authenticators)
                val available = status == BiometricManager.BIOMETRIC_SUCCESS
                val btype = if (available) "biometric" else "none"
                onNativeMethodChannelResult(
                    requestId,
                    true,
                    JSONObject()
                        .put("available", available)
                        .put("biometryType", btype)
                        .toString()
                )
            }}
            "authenticate" -> {{
                val reason = args.optString("reason", "Authenticate to continue")
                val executor = ContextCompat.getMainExecutor(this)
                val prompt = BiometricPrompt(
                    this,
                    executor,
                    object : BiometricPrompt.AuthenticationCallback() {{
                        override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {{
                            onNativeMethodChannelResult(
                                requestId,
                                true,
                                JSONObject()
                                    .put("authenticated", true)
                                    .put("error", JSONObject.NULL)
                                    .toString()
                            )
                        }}

                        override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {{
                            onNativeMethodChannelResult(
                                requestId,
                                true,
                                JSONObject()
                                    .put("authenticated", false)
                                    .put("error", errString.toString())
                                    .toString()
                            )
                        }}

                        override fun onAuthenticationFailed() {{
                            // Prompt stays active until user cancels or succeeds
                        }}
                    }}
                )
                val info = BiometricPrompt.PromptInfo.Builder()
                    .setTitle(reason)
                    .setAllowedAuthenticators(authenticators)
                    .build()
                try {{
                    prompt.authenticate(info)
                }} catch (e: Exception) {{
                    onNativeMethodChannelResult(
                        requestId,
                        true,
                        JSONObject()
                            .put("authenticated", false)
                            .put("error", e.message ?: "biometric prompt error")
                            .toString()
                    )
                }}
            }}
            else -> onNativeMethodChannelResult(
                requestId,
                false,
                JSONObject().put("error", "unknown biometrics method: $method").toString()
            )
        }}
    }}

    private fun handleNotificationsChannel(requestId: Long, method: String, args: JSONObject) {{
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        if (nm == null) {{
            onNativeMethodChannelResult(
                requestId,
                false,
                JSONObject().put("error", "NotificationManager unavailable").toString()
            )
            return
        }}
        val channelId = "craftui_default"
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && nm.getNotificationChannel(channelId) == null) {{
            val ch = NotificationChannel(
                channelId,
                "CraftUI Notifications",
                NotificationManager.IMPORTANCE_DEFAULT
            )
            nm.createNotificationChannel(ch)
        }}
        when (method) {{
            "schedule" -> {{
                val id = args.optString("id", System.currentTimeMillis().toString())
                val title = args.optString("title", "CraftUI")
                val body = args.optString("body", "")
                val delaySec = args.optLong("delaySeconds", 0L).coerceAtLeast(0L)
                pendingNotifRunnables.remove(id)?.let {{ prev ->
                    window.decorView.removeCallbacks(prev)
                }}
                val postNotif = Runnable {{
                    pendingNotifRunnables.remove(id)
                    val notif = NotificationCompat.Builder(this, channelId)
                        .setSmallIcon(android.R.drawable.ic_dialog_info)
                        .setContentTitle(title)
                        .setContentText(body)
                        .setAutoCancel(true)
                        .build()
                    nm.notify(id.hashCode(), notif)
                }}
                if (delaySec == 0L) {{
                    postNotif.run()
                }} else {{
                    pendingNotifRunnables[id] = postNotif
                    window.decorView.postDelayed(postNotif, delaySec * 1000L)
                }}
                onNativeMethodChannelResult(
                    requestId,
                    true,
                    JSONObject().put("scheduled", true).put("id", id).toString()
                )
            }}
            "cancel" -> {{
                val id = args.optString("id", "")
                pendingNotifRunnables.remove(id)?.let {{ r ->
                    window.decorView.removeCallbacks(r)
                }}
                nm.cancel(id.hashCode())
                onNativeMethodChannelResult(
                    requestId,
                    true,
                    JSONObject().put("cancelled", true).put("id", id).toString()
                )
            }}
            "cancelAll" -> {{
                pendingNotifRunnables.values.forEach {{ r ->
                    window.decorView.removeCallbacks(r)
                }}
                pendingNotifRunnables.clear()
                nm.cancelAll()
                onNativeMethodChannelResult(
                    requestId,
                    true,
                    JSONObject().put("cancelledAll", true).toString()
                )
            }}
            else -> onNativeMethodChannelResult(
                requestId,
                false,
                JSONObject().put("error", "unknown notifications method: $method").toString()
            )
        }}
    }}

    private fun handleUrlLauncherChannel(requestId: Long, method: String, args: JSONObject) {{
        val url = args.optString("url", "")
        val lower = url.trim().lowercase()
        val allowedScheme = lower.startsWith("https://") ||
            lower.startsWith("http://") ||
            lower.startsWith("mailto:") ||
            lower.startsWith("tel:")
        when (method) {{
            "canLaunch" -> {{
                val ok = allowedScheme &&
                    Intent(Intent.ACTION_VIEW, Uri.parse(url)).resolveActivity(packageManager) != null
                onNativeMethodChannelResult(
                    requestId,
                    true,
                    JSONObject().put("canLaunch", ok).put("url", url).toString()
                )
            }}
            "launch" -> {{
                var launched = false
                if (allowedScheme) {{
                    try {{
                        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url))
                        startActivity(intent)
                        launched = true
                    }} catch (_: Exception) {{
                        launched = false
                    }}
                }}
                onNativeMethodChannelResult(
                    requestId,
                    true,
                    JSONObject().put("launched", launched).put("url", url).toString()
                )
            }}
            else -> onNativeMethodChannelResult(
                requestId,
                false,
                JSONObject().put("error", "unknown url_launcher method: $method").toString()
            )
        }}
    }}

    private fun handleMediaChannel(requestId: Long, method: String, args: JSONObject) {{
        val id = args.optLong("id", 0L)
        when (method) {{
            "openPlayer" -> {{
                val uriStr = args.optString("uri", "")
                val autoplay = args.optBoolean("autoplay", false)
                try {{
                    val mp = android.media.MediaPlayer()
                    mp.setDataSource(this, Uri.parse(uriStr))
                    mp.setOnPreparedListener {{ prepared ->
                        if (autoplay) prepared.start()
                    }}
                    mp.prepareAsync()
                    mediaPlayers[id]?.release()
                    mediaPlayers[id] = mp
                    mediaMuted[id] = false
                    mediaVolumes[id] = 1.0f
                    onNativeMethodChannelResult(requestId, true, JSONObject().put("opened", true).put("id", id).toString())
                }} catch (e: Exception) {{
                    onNativeMethodChannelResult(requestId, false, JSONObject().put("error", e.message ?: "failed opening player").toString())
                }}
            }}
            "setPlaying" -> {{
                val playing = args.optBoolean("playing", false)
                mediaPlayers[id]?.let {{ mp ->
                    try {{
                        if (playing && !mp.isPlaying) mp.start()
                        else if (!playing && mp.isPlaying) mp.pause()
                    }} catch (_: Exception) {{}}
                }}
                onNativeMethodChannelResult(requestId, true, JSONObject().put("playing", playing).put("id", id).toString())
            }}
            "seek" -> {{
                val posMs = (args.optDouble("positionSecs", 0.0) * 1000.0).toInt().coerceAtLeast(0)
                try {{ mediaPlayers[id]?.seekTo(posMs) }} catch (_: Exception) {{}}
                onNativeMethodChannelResult(requestId, true, JSONObject().put("seekMs", posMs).put("id", id).toString())
            }}
            "setVolume" -> {{
                val vol = args.optDouble("volume", 1.0).toFloat().coerceIn(0.0f, 1.0f)
                mediaVolumes[id] = vol
                val eff = if (mediaMuted[id] == true) 0.0f else vol
                try {{ mediaPlayers[id]?.setVolume(eff, eff) }} catch (_: Exception) {{}}
                onNativeMethodChannelResult(requestId, true, JSONObject().put("volume", vol.toDouble()).put("id", id).toString())
            }}
            "setMuted" -> {{
                val muted = args.optBoolean("muted", false)
                mediaMuted[id] = muted
                val eff = if (muted) 0.0f else (mediaVolumes[id] ?: 1.0f)
                try {{ mediaPlayers[id]?.setVolume(eff, eff) }} catch (_: Exception) {{}}
                onNativeMethodChannelResult(requestId, true, JSONObject().put("muted", muted).put("id", id).toString())
            }}
            "closePlayer" -> {{
                mediaPlayers.remove(id)?.let {{ mp ->
                    try {{ mp.stop() }} catch (_: Exception) {{}}
                    try {{ mp.release() }} catch (_: Exception) {{}}
                }}
                mediaMuted.remove(id)
                mediaVolumes.remove(id)
                onNativeMethodChannelResult(requestId, true, JSONObject().put("closed", true).put("id", id).toString())
            }}
            else -> onNativeMethodChannelResult(
                requestId,
                false,
                JSONObject().put("error", "unknown media method: $method").toString()
            )
        }}
    }}

    override fun onDestroy() {{
        mediaPlayers.values.forEach {{ mp ->
            try {{ mp.release() }} catch (_: Exception) {{}}
        }}
        mediaPlayers.clear()
        super.onDestroy()
    }}

    private external fun nativeOnPermissionResults(
        requestId: Long,
        permissions: Array<String>,
        grantResults: IntArray,
        rationales: BooleanArray
    )

    private external fun nativeOnFileDialogResults(
        requestId: Long,
        uris: Array<String>
    )

    private external fun nativeOnMethodChannelResult(
        requestId: Long,
        ok: Boolean,
        payloadJson: String
    )

    private external fun nativeOnWindowInsets(
        topPx: Int,
        rightPx: Int,
        bottomPx: Int,
        leftPx: Int,
        imeBottomPx: Int
    )

    private external fun nativeHydrateSecureEntries(
        keys: Array<String>,
        values: Array<String>
    )

    private external fun nativeGetA11yTreeJson(): String

    private external fun nativePerformA11yAction(
        nodeId: Long,
        action: Int,
        text: String
    ): Boolean

    fun installTalkBackAccessibilityProvider(target: android.view.View) {{
        target.accessibilityDelegate = object : android.view.View.AccessibilityDelegate() {{
            override fun getAccessibilityNodeProvider(host: android.view.View): android.view.accessibility.AccessibilityNodeProvider {{
                return object : android.view.accessibility.AccessibilityNodeProvider() {{
                    override fun createAccessibilityNodeInfo(virtualViewId: Int): android.view.accessibility.AccessibilityNodeInfo? {{
                        val info = if (virtualViewId == HOST_VIEW_ID) {{
                            android.view.accessibility.AccessibilityNodeInfo.obtain(host)
                        }} else {{
                            android.view.accessibility.AccessibilityNodeInfo.obtain(host, virtualViewId)
                        }}
                        try {{
                            val arr = org.json.JSONArray(nativeGetA11yTreeJson())
                            if (virtualViewId == HOST_VIEW_ID) {{
                                for (i in 0 until arr.length()) {{
                                    val obj = arr.getJSONObject(i)
                                    val nid = obj.getLong("id").toInt()
                                    if (obj.isNull("parent_id")) {{
                                        info.addChild(host, nid)
                                    }}
                                }}
                                return info
                            }}
                            for (i in 0 until arr.length()) {{
                                val obj = arr.getJSONObject(i)
                                val nid = obj.getLong("id").toInt()
                                if (nid == virtualViewId) {{
                                    info.contentDescription = obj.optString("label", "")
                                    info.text = obj.optString("value", "")
                                    val role = obj.optString("role", "container")
                                    info.className = when (role) {{
                                        "button" -> "android.widget.Button"
                                        "textbox", "multiline_textbox" -> "android.widget.EditText"
                                        "checkbox" -> "android.widget.CheckBox"
                                        "switch" -> "android.widget.Switch"
                                        else -> "android.view.View"
                                    }}
                                    val flags = obj.optJSONObject("flags")
                                    info.isFocusable = flags?.optBoolean("focusable", false) ?: false
                                    info.isFocused = flags?.optBoolean("focused", false) ?: false
                                    info.isClickable = role == "button" || role == "checkbox" || role == "switch"
                                    info.isEnabled = !(flags?.optBoolean("disabled", false) ?: false)
                                    val x = obj.optDouble("x", 0.0).toInt()
                                    val y = obj.optDouble("y", 0.0).toInt()
                                    val w = obj.optDouble("width", 0.0).toInt()
                                    val h = obj.optDouble("height", 0.0).toInt()
                                    info.setBoundsInScreen(android.graphics.Rect(x, y, x + w, y + h))
                                    val children = obj.optJSONArray("children")
                                    if (children != null) {{
                                        for (c in 0 until children.length()) {{
                                            info.addChild(host, children.getLong(c).toInt())
                                        }}
                                    }}
                                    return info
                                }}
                            }}
                        }} catch (_: Throwable) {{}}
                        return info
                    }}

                    override fun performAction(virtualViewId: Int, action: Int, arguments: Bundle?): Boolean {{
                        val txt = arguments?.getCharSequence(
                            android.view.accessibility.AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE
                        )?.toString() ?: ""
                        return try {{
                            nativePerformA11yAction(virtualViewId.toLong(), action, txt)
                        }} catch (_: UnsatisfiedLinkError) {{
                            false
                        }}
                    }}
                }}
            }}
        }}
    }}
}}
"#
    );

    for (abi, so_path) in abi_sos {
        if so_path.is_file() {
            let jni_dir = out_dir.join("app/src/main/jniLibs").join(abi);
            std::fs::create_dir_all(&jni_dir)
                .map_err(|e| CraftError::Platform(format!("failed creating jniLibs/{abi}: {e}")))?;
            if let Ok(entries) = std::fs::read_dir(&jni_dir) {
                for entry in entries.flatten() {
                    if entry.path().extension().is_some_and(|e| e == "so") {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }
            let target_so = jni_dir.join(format!("lib{rust_lib_name}.so"));
            std::fs::copy(so_path, &target_so).map_err(|e| {
                CraftError::Platform(format!("failed copying .so {}: {e}", so_path.display()))
            })?;
        }
    }

    std::fs::write(out_dir.join("settings.gradle.kts"), settings_gradle)
        .and_then(|_| std::fs::write(out_dir.join("build.gradle.kts"), root_gradle))
        .and_then(|_| std::fs::write(out_dir.join("app/build.gradle.kts"), app_gradle))
        .and_then(|_| {
            std::fs::write(
                out_dir.join("app/src/main/AndroidManifest.xml"),
                android_manifest,
            )
        })
        .and_then(|_| std::fs::write(res_values_dir.join("styles.xml"), styles_xml))
        .and_then(|_| std::fs::write(java_dir.join("MainActivity.kt"), main_activity))
        .map_err(|e| CraftError::Platform(format!("failed writing android template: {e}")))?;

    // `local.properties` tells Gradle where the Android SDK is. When it cannot
    // be worked out, the file is left out and Gradle falls back to ANDROID_HOME
    // or reports a clear "SDK location not found" error.
    let sdk_dir = std::env::var("ANDROID_HOME")
        .or_else(|_| std::env::var("ANDROID_SDK_ROOT"))
        .or_else(|_| std::env::var("HOME").map(|home| format!("{home}/Android/Sdk")));
    if let Ok(sdk_dir) = sdk_dir {
        let _ = std::fs::write(
            out_dir.join("local.properties"),
            format!("sdk.dir={}\n", sdk_dir.replace('\\', "/")),
        );
    }
    let _ = std::fs::write(
        out_dir.join("gradle.properties"),
        "android.useAndroidX=true\n",
    );

    Ok(())
}
