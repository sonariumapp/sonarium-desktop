package com.nuclearplayer

import android.Manifest
import android.app.UiModeManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.os.SystemClock
import android.view.KeyEvent
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsControllerCompat
import android.content.ContentUris
import android.content.ContentValues
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.net.Uri
import android.os.Environment
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.Settings
import android.util.Log
import android.webkit.JavascriptInterface
import androidx.core.content.FileProvider
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import org.json.JSONObject
import kotlin.math.sqrt



private fun isTelevisionDevice(context: Context): Boolean {
  return try {
    val uiModeManager = context.getSystemService(Context.UI_MODE_SERVICE) as? UiModeManager
    uiModeManager?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION ||
      context.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)
  } catch (_: Throwable) {
    false
  }
}

/** Android bridge shared by the foss and github flavors. */
class NuclearAndroidBridge(
  private val context: Context,
  private val onShakeConfig: (Boolean, String) -> Unit,
  private val onLightSystemBars: (Boolean) -> Unit,
  private val onDownloadAndInstallApk: (String) -> Unit,
) {
  @JavascriptInterface
  fun isTvDevice(): Boolean = isTelevisionDevice(context)

  @JavascriptInterface
  fun isPowerSaveMode(): Boolean {
    return try {
      val pm = context.getSystemService(Context.POWER_SERVICE) as? PowerManager
      pm?.isPowerSaveMode ?: false
    } catch (_: Throwable) {
      false
    }
  }

  @JavascriptInterface
  fun getAudioOutputInfo(): String {
    return try {
      val am = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
      val devices = am.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
      val usb = devices.firstOrNull {
        it.type == AudioDeviceInfo.TYPE_USB_DEVICE || it.type == AudioDeviceInfo.TYPE_USB_HEADSET
      }
      val hdmi = devices.firstOrNull {
        it.type == AudioDeviceInfo.TYPE_HDMI ||
          it.type == AudioDeviceInfo.TYPE_HDMI_ARC ||
          (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && it.type == AudioDeviceInfo.TYPE_HDMI_EARC)
      }
      val active = usb ?: hdmi ?: devices.firstOrNull()
      val type = when {
        active?.type == AudioDeviceInfo.TYPE_USB_DEVICE || active?.type == AudioDeviceInfo.TYPE_USB_HEADSET -> "usb"
        hdmi != null && active == hdmi -> "hdmi"
        active?.type == AudioDeviceInfo.TYPE_BLUETOOTH_A2DP || active?.type == AudioDeviceInfo.TYPE_BLUETOOTH_SCO -> "bluetooth"
        active?.type == AudioDeviceInfo.TYPE_WIRED_HEADPHONES || active?.type == AudioDeviceInfo.TYPE_WIRED_HEADSET -> "wired"
        active?.type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> "speaker"
        else -> "system"
      }
      JSONObject()
        .put("deviceName", active?.productName?.toString() ?: "System output")
        .put("deviceType", type)
        .put("isUsbDac", usb != null)
        .put("sampleRate", am.getProperty(AudioManager.PROPERTY_OUTPUT_SAMPLE_RATE)?.toIntOrNull() ?: 0)
        .put("framesPerBuffer", am.getProperty(AudioManager.PROPERTY_OUTPUT_FRAMES_PER_BUFFER)?.toIntOrNull() ?: 0)
        .put("supportedSampleRates", active?.sampleRates?.joinToString(",") ?: "")
        .toString()
    } catch (e: Exception) {
      JSONObject().put("error", e.message ?: "unavailable").toString()
    }
  }

  @JavascriptInterface
  fun isIgnoringBatteryOptimizations(): Boolean {
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
      val pm = context.getSystemService(Context.POWER_SERVICE) as? PowerManager
      pm?.isIgnoringBatteryOptimizations(context.packageName) ?: true
    } else {
      true
    }
  }

  @JavascriptInterface
  fun requestIgnoreBatteryOptimizations() {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
      try {
        val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
          data = Uri.parse("package:${context.packageName}")
          addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
      } catch (_: Exception) {
        try {
          val fallback = Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
          }
          context.startActivity(fallback)
        } catch (_: Exception) {}
      }
    }
  }

  @JavascriptInterface
  fun setShakeToSkip(enabled: Boolean, sensitivity: String) {
    onShakeConfig(enabled, sensitivity)
  }

  @JavascriptInterface
  fun setLightSystemBars(light: Boolean) {
    onLightSystemBars(light)
  }


  @JavascriptInterface
  fun downloadAndInstallApk(apkUrl: String) {
    onDownloadAndInstallApk(apkUrl)
  }

  /** Decodes a PNG data URL, saves to cache + Pictures/Nuclear, and opens Android Share Sheet. */
  @JavascriptInterface
  fun shareImageBase64(dataUrl: String, fileName: String, caption: String): String {
    return try {
      val base64Part = dataUrl.substringAfter("base64,", dataUrl)
      val bytes = android.util.Base64.decode(base64Part, android.util.Base64.DEFAULT)
      val safeName = fileName
        .replace(Regex("[/\\\\:*?\"<>|]"), "_")
        .trim()
        .ifEmpty { "nuclear-card.png" }

      val cacheDir = File(context.cacheDir, "cards").apply { mkdirs() }
      val shareFile = File(cacheDir, safeName)
      shareFile.writeBytes(bytes)

      try {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
          val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, safeName)
            put(MediaStore.Images.Media.MIME_TYPE, "image/png")
            put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/Nuclear")
            put(MediaStore.Images.Media.IS_PENDING, 1)
          }
          val uri = context.contentResolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
          if (uri != null) {
            context.contentResolver.openOutputStream(uri)?.use { it.write(bytes) }
            val done = ContentValues().apply { put(MediaStore.Images.Media.IS_PENDING, 0) }
            context.contentResolver.update(uri, done, null, null)
          }
        }
      } catch (_: Exception) {
        // Gallery copy is best-effort
      }

      val contentUri = androidx.core.content.FileProvider.getUriForFile(
        context,
        "${context.packageName}.fileprovider",
        shareFile,
      )
      val shareIntent = Intent(Intent.ACTION_SEND).apply {
        type = "image/png"
        putExtra(Intent.EXTRA_STREAM, contentUri)
        if (caption.isNotBlank()) {
          putExtra(Intent.EXTRA_TEXT, caption)
        }
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      }
      val chooser = Intent.createChooser(shareIntent, "Share Nuclear Vibe Card").apply {
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      }
      context.startActivity(chooser)
      "OK"
    } catch (e: Exception) {
      "ERROR:${e.message ?: e.toString()}"
    }
  }

  @JavascriptInterface
  fun updateMediaSession(
    title: String,
    artist: String,
    album: String,
    artworkUrl: String,
    isPlaying: Boolean,
    positionMs: Double,
    durationMs: Double,
    hasPrevious: Boolean,
    hasNext: Boolean,
  ) {
    updateMediaSession(
      title,
      artist,
      album,
      artworkUrl,
      isPlaying,
      positionMs,
      durationMs,
      hasPrevious,
      hasNext,
      "",
      "",
      0.0,
    )
  }

  /** Opens the native Android Share Sheet for sharing a song or playlist link/text. */
  @JavascriptInterface
  fun shareText(title: String, text: String): String {
    return try {
      val shareIntent = Intent(Intent.ACTION_SEND).apply {
        type = "text/plain"
        if (title.isNotBlank()) {
          putExtra(Intent.EXTRA_SUBJECT, title)
          putExtra(Intent.EXTRA_TITLE, title)
        }
        putExtra(Intent.EXTRA_TEXT, text)
      }
      val chooser = Intent.createChooser(
        shareIntent,
        title.ifBlank { "Share from Nuclear" },
      ).apply {
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      }
      context.startActivity(chooser)
      "OK"
    } catch (e: Exception) {
      "ERROR:${e.message ?: e.toString()}"
    }
  }

  @JavascriptInterface
  fun updateMediaSession(
    title: String,
    artist: String,
    album: String,
    artworkUrl: String,
    isPlaying: Boolean,
    positionMs: Double,
    durationMs: Double,
    hasPrevious: Boolean,
    hasNext: Boolean,
    lyricsLrc: String,
    lyricsPlain: String,
    lyricsOffsetMs: Double,
  ) {
    NuclearMediaService.update(
      context,
      NuclearMediaService.NowPlaying(
        title = title.ifBlank { "Unknown track" },
        artist = artist,
        album = album,
        artworkUrl = artworkUrl,
        isPlaying = isPlaying,
        positionMs = positionMs.toLong().coerceAtLeast(0),
        durationMs = durationMs.toLong().coerceAtLeast(0),
        hasPrevious = hasPrevious,
        hasNext = hasNext,
        lyricsLrc = lyricsLrc,
        lyricsPlain = lyricsPlain,
        lyricsOffsetMs = lyricsOffsetMs.toLong(),
      ),
    )
  }

  /**
   * Lyrics usually arrive after the track metadata. Keep the session extras
   * current without re-sending the whole NowPlaying snapshot.
   */
  @JavascriptInterface
  fun updateMediaSessionLyrics(lrc: String, plain: String, offsetMs: Double) {
    NuclearMediaService.updateLyrics(lrc, plain, offsetMs.toLong())
  }

  @JavascriptInterface
  fun openExternalUrl(url: String) {
    // Only allow web links out of the bridge; never intent schemes.
    val uri = Uri.parse(url)
    if (uri.scheme?.lowercase() !in setOf("http", "https")) return
    try {
      val intent = Intent(Intent.ACTION_VIEW, uri).apply {
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      }
      context.startActivity(intent)
    } catch (_: Throwable) {}
  }

  @JavascriptInterface
  fun clearMediaSession() {
    NuclearMediaService.stop(context)
  }

  // Native playback (Media3/ExoPlayer). The WebView stays the UI + queue owner;
  // audio itself is played by NuclearMediaService.
  @JavascriptInterface
  fun playbackSetSource(url: String, startPositionMs: Double) {
    try {
      NuclearMediaService.setSource(context, url, startPositionMs.toLong())
    } catch (_: Throwable) {}
  }

  @JavascriptInterface
  fun playbackPlay() {
    try { NuclearMediaService.play(context) } catch (_: Throwable) {}
  }

  @JavascriptInterface
  fun playbackPause() {
    try { NuclearMediaService.pause(context) } catch (_: Throwable) {}
  }

  @JavascriptInterface
  fun playbackSeek(positionMs: Double) {
    try { NuclearMediaService.seekTo(context, positionMs.toLong()) } catch (_: Throwable) {}
  }

  @JavascriptInterface
  fun playbackStop() {
    try { NuclearMediaService.stopNativePlayback(context) } catch (_: Throwable) {}
  }

  @JavascriptInterface
  fun playbackSetVolume(volume: Double) {
    try { NuclearMediaService.setVolume(context, volume.toFloat()) } catch (_: Throwable) {}
  }

  @JavascriptInterface
  fun playbackPosition(): Double = try {
    NuclearMediaService.positionMs().toDouble()
  } catch (_: Throwable) {
    0.0
  }

  @JavascriptInterface
  fun playbackDuration(): Double = try {
    NuclearMediaService.durationMs().toDouble()
  } catch (_: Throwable) {
    0.0
  }


  @JavascriptInterface
  fun savePublicLog(fileName: String, content: String): String {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
      return "ERROR: android 10 or newer is required for the public log folder"
    }
    return try {
      val relativePath = "${Environment.DIRECTORY_DOCUMENTS}/nuclear-logs/"
      val resolver = context.contentResolver
      val collection = MediaStore.Files.getContentUri(MediaStore.VOLUME_EXTERNAL)
      val projection = arrayOf(MediaStore.MediaColumns._ID)
      val selection =
        "${MediaStore.MediaColumns.RELATIVE_PATH}=? AND ${MediaStore.MediaColumns.DISPLAY_NAME}=?"
      val args = arrayOf(relativePath, fileName)
      val existing = resolver.query(collection, projection, selection, args, null)?.use { cursor ->
        if (cursor.moveToFirst()) {
          ContentUris.withAppendedId(collection, cursor.getLong(0))
        } else {
          null
        }
      }
      val bytes = content.toByteArray(Charsets.UTF_8)
      if (existing != null) {
        resolver.openOutputStream(existing, "wt")?.use { it.write(bytes) }
          ?: return "ERROR: cannot write log"
      } else {
        val values = ContentValues().apply {
          put(MediaStore.MediaColumns.DISPLAY_NAME, fileName)
          put(MediaStore.MediaColumns.MIME_TYPE, "text/plain")
          put(MediaStore.MediaColumns.RELATIVE_PATH, relativePath)
          put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val uri = resolver.insert(collection, values) ?: return "ERROR: cannot create log"
        try {
          resolver.openOutputStream(uri)?.use { it.write(bytes) }
            ?: return "ERROR: cannot write log"
          values.clear()
          values.put(MediaStore.MediaColumns.IS_PENDING, 0)
          resolver.update(uri, values, null, null)
        } catch (e: Exception) {
          resolver.delete(uri, null, null)
          return "ERROR: ${e.message}"
        }
      }
      "OK"
    } catch (e: Exception) {
      "ERROR: ${e.message}"
    }
  }

  @JavascriptInterface
  fun openPublicLogsFolder(): String {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
      return "ERROR: android 10 or newer is required for the public log folder"
    }
    val docId = "primary:${Environment.DIRECTORY_DOCUMENTS}/nuclear-logs"
    val uri = DocumentsContract.buildDocumentUri(
      "com.android.externalstorage.documents",
      docId,
    )
    val folderIntents = listOf(
      Intent(Intent.ACTION_VIEW).apply {
        setDataAndType(uri, DocumentsContract.Document.MIME_TYPE_DIR)
      },
      Intent(Intent.ACTION_VIEW).apply { setDataAndType(uri, "resource/folder") },
    )
    for (intent in folderIntents) {
      intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
      try {
        context.startActivity(intent)
        return "OK"
      } catch (_: Exception) {
        // Try the next viewer.
      }
    }

    // Fall back to opening the log file itself, which many file managers do
    // support even when folder URIs are rejected.
    return try {
      val collection = MediaStore.Files.getContentUri(MediaStore.VOLUME_EXTERNAL)
      val projection = arrayOf(MediaStore.MediaColumns._ID)
      val selection =
        "${MediaStore.MediaColumns.RELATIVE_PATH}=? AND ${MediaStore.MediaColumns.DISPLAY_NAME}=?"
      val args = arrayOf(
        "${Environment.DIRECTORY_DOCUMENTS}/nuclear-logs/",
        "nuclear-logs.txt",
      )
      val fileUri = context.contentResolver.query(
        collection,
        projection,
        selection,
        args,
        null,
      )?.use { cursor ->
        if (cursor.moveToFirst()) {
          ContentUris.withAppendedId(collection, cursor.getLong(0))
        } else {
          null
        }
      }
      if (fileUri == null) {
        return "ERROR: no nuclear-logs folder yet"
      }
      val intent = Intent(Intent.ACTION_VIEW).apply {
        setDataAndType(fileUri, "text/plain")
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
      }
      context.startActivity(intent)
      "OK"
    } catch (e: Exception) {
      "ERROR: ${e.message}"
    }
  }

  @JavascriptInterface
  fun deletePublicLogs(): String {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
      return "OK"
    }
    return try {
      val relativePath = "${Environment.DIRECTORY_DOCUMENTS}/nuclear-logs/"
      val resolver = context.contentResolver
      val collection = MediaStore.Files.getContentUri(MediaStore.VOLUME_EXTERNAL)
      val selection = "${MediaStore.MediaColumns.RELATIVE_PATH}=?"
      resolver.delete(collection, selection, arrayOf(relativePath))
      // MediaStore tracks files, not folders. Remove the now-empty folder so
      // opting out leaves nothing behind on devices that allow it.
      try {
        @Suppress("DEPRECATION")
        val folder = File(
          Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOCUMENTS),
          "nuclear-logs",
        )
        if (folder.isDirectory && folder.list()?.isEmpty() == true) {
          folder.delete()
        }
      } catch (_: Exception) {
        // Scoped storage can refuse direct folder deletes; the empty folder is
        // harmless and the log file itself is gone.
      }
      "OK"
    } catch (e: Exception) {
      "ERROR: ${e.message}"
    }
  }


  @JavascriptInterface
  fun scanLocalMusic(): String {
    return try {
      val collection =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
          MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL)
        } else {
          @Suppress("DEPRECATION")
          MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
        }
      val projection = arrayOf(
        MediaStore.Audio.Media._ID,
        MediaStore.Audio.Media.TITLE,
        MediaStore.Audio.Media.ARTIST,
        MediaStore.Audio.Media.ALBUM,
        MediaStore.Audio.Media.DURATION,
        MediaStore.Audio.Media.DISPLAY_NAME,
        MediaStore.Audio.Media.MIME_TYPE,
        MediaStore.Audio.Media.DATA,
      )
      val selection = "${MediaStore.Audio.Media.IS_MUSIC} != 0"
      val items = org.json.JSONArray()
      context.contentResolver.query(
        collection,
        projection,
        selection,
        null,
        "${MediaStore.Audio.Media.TITLE} COLLATE NOCASE ASC",
      )?.use { cursor ->
        val idColumn = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media._ID)
        val titleColumn = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.TITLE)
        val artistColumn = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ARTIST)
        val albumColumn = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ALBUM)
        val durationColumn = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.DURATION)
        val nameColumn = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.DISPLAY_NAME)
        val mimeColumn = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.MIME_TYPE)
        @Suppress("DEPRECATION")
        val dataColumn = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.DATA)
        while (cursor.moveToNext()) {
          @Suppress("DEPRECATION")
          val path = cursor.getString(dataColumn) ?: continue
          val entry = org.json.JSONObject()
          entry.put("id", cursor.getLong(idColumn).toString())
          entry.put("path", path)
          entry.put("title", cursor.getString(titleColumn) ?: "")
          entry.put("artist", cursor.getString(artistColumn) ?: "")
          entry.put("album", cursor.getString(albumColumn) ?: "")
          entry.put("durationMs", cursor.getLong(durationColumn))
          entry.put("fileName", cursor.getString(nameColumn) ?: "")
          entry.put("mimeType", cursor.getString(mimeColumn) ?: "")
          items.put(entry)
        }
      }
      items.toString()
    } catch (e: Exception) {
      Log.w("NuclearBridge", "scanLocalMusic failed: ${e.message}")
      "[]"
    }
  }

  /** Short haptic tick. kind: "light" | "medium" | "heavy" */
  @JavascriptInterface
  fun haptic(kind: String) {
    try {
      val vibrator = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        (context.getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as VibratorManager).defaultVibrator
      } else {
        @Suppress("DEPRECATION") context.getSystemService(Context.VIBRATOR_SERVICE) as Vibrator
      }
      if (!vibrator.hasVibrator()) return
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        val effect = when (kind) {
          "heavy" -> VibrationEffect.EFFECT_HEAVY_CLICK
          "medium" -> VibrationEffect.EFFECT_CLICK
          else -> VibrationEffect.EFFECT_TICK
        }
        vibrator.vibrate(VibrationEffect.createPredefined(effect))
      } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        val ms = when (kind) { "heavy" -> 30L; "medium" -> 18L; else -> 8L }
        vibrator.vibrate(VibrationEffect.createOneShot(ms, VibrationEffect.DEFAULT_AMPLITUDE))
      } else {
        @Suppress("DEPRECATION") vibrator.vibrate(10L)
      }
    } catch (_: Exception) {
    }
  }

  @JavascriptInterface
  fun exportToPublicDownloads(sourcePath: String, displayName: String, mimeType: String): String {
    return try {
      val srcFile = try {
        File(sourcePath).canonicalFile
      } catch (_: Exception) {
        return "ERROR: invalid source file"
      }
      if (!srcFile.exists() || !srcFile.isFile) {
        return "ERROR: source file not found"
      }
      val appRoots = listOfNotNull(
        context.filesDir,
        context.cacheDir,
        context.noBackupFilesDir,
        context.getExternalFilesDir(null),
      ).map { it.canonicalPath }
      if (appRoots.none { root ->
          srcFile.path == root || srcFile.path.startsWith(root + File.separator)
        }) {
        return "ERROR: source outside app storage"
      }
      val safeName = displayName
        .replace(Regex("[/\\\\:*?\"<>|]"), "_")
        .trim()
        .ifEmpty { srcFile.name }

      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        val resolver = context.contentResolver
        val values = ContentValues().apply {
          put(MediaStore.Downloads.DISPLAY_NAME, safeName)
          put(MediaStore.Downloads.MIME_TYPE, mimeType)
          put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/Nuclear")
          put(MediaStore.Downloads.IS_PENDING, 1)
        }
        val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
          ?: return "ERROR: MediaStore insert returned null"
        resolver.openOutputStream(uri)?.use { out ->
          srcFile.inputStream().use { input ->
            input.copyTo(out)
          }
        } ?: return "ERROR: failed to open MediaStore output stream"
        val doneValues = ContentValues().apply {
          put(MediaStore.Downloads.IS_PENDING, 0)
        }
        resolver.update(uri, doneValues, null, null)
        "OK:$uri"
      } else {
        @Suppress("DEPRECATION")
        val pubDir = File(
          Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS),
          "Nuclear",
        )
        pubDir.mkdirs()
        val destFile = File(pubDir, safeName)
        srcFile.copyTo(destFile, overwrite = true)
        "OK:${destFile.absolutePath}"
      }
    } catch (e: Exception) {
      "ERROR:${e.message ?: e.toString()}"
    }
  }
}

class MainActivity : TauriActivity() {
  private var appWebView: WebView? = null
  private var sensorManager: SensorManager? = null
  private var shakeEnabled = false
  private var shakeThresholdG = 2.6f
  private var lastShakeAtMs = 0L
  private var wakeLock: PowerManager.WakeLock? = null
  @Volatile private var apkUpdating = false
  @Volatile private var pendingUpdateApk: File? = null

  private fun notifyUpdateProgress(pct: Int, status: String, message: String = "") {
    val escaped = message
      .replace("\\", "\\\\")
      .replace("'", "\\'")
      .replace("\n", " ")
      .replace("\r", " ")
    runOnUiThread {
      appWebView?.evaluateJavascript(
        "window.__NUCLEAR_UPDATE_PROGRESS__ && window.__NUCLEAR_UPDATE_PROGRESS__($pct, '$status', '$escaped')",
        null,
      )
    }
  }

  private fun triggerApkInstaller(apkFile: File) {
    try {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !packageManager.canRequestPackageInstalls()) {
        pendingUpdateApk = apkFile
        notifyUpdateProgress(100, "permission", "Allow installing updates once, then return to Nuclear")
        val settingsIntent = Intent(
          Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
          Uri.parse("package:$packageName"),
        ).apply {
          addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        startActivity(settingsIntent)
        return
      }
      pendingUpdateApk = null
      val contentUri = FileProvider.getUriForFile(
        this,
        "$packageName.fileprovider",
        apkFile,
      )
      val installIntent = Intent(Intent.ACTION_VIEW).apply {
        setDataAndType(contentUri, "application/vnd.android.package-archive")
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
      }
      startActivity(installIntent)
      notifyUpdateProgress(100, "installing", "")
    } catch (e: Throwable) {
      notifyUpdateProgress(0, "error", e.message ?: "Failed to launch installer")
    }
  }

  private fun startApkUpdateDownload(apkUrl: String) {
    if (apkUpdating) return
    apkUpdating = true
    notifyUpdateProgress(0, "downloading", "")

    Thread {
      val updatesDir = File(cacheDir, "updates").apply { mkdirs() }
      val partFile = File(updatesDir, "nuclear-update.apk.part")
      val finalFile = File(updatesDir, "nuclear-update.apk")
      try {
        var currentUrl = apkUrl
        var conn: HttpURLConnection? = null
        for (hop in 0..6) {
          val candidate = (URL(currentUrl).openConnection() as HttpURLConnection).apply {
            instanceFollowRedirects = false
            connectTimeout = 20_000
            readTimeout = 60_000
            setRequestProperty("User-Agent", "Nuclear-Android-Updater/1.0")
          }
          val code = candidate.responseCode
          if (code == 301 || code == 302 || code == 303 || code == 307 || code == 308) {
            val location = candidate.getHeaderField("Location")
            candidate.disconnect()
            if (location.isNullOrBlank()) {
              throw IllegalStateException("Redirect without Location header (HTTP $code)")
            }
            currentUrl = URL(URL(currentUrl), location).toString()
            continue
          }
          conn = candidate
          break
        }

        val activeConn = conn ?: throw IllegalStateException("Too many HTTP redirects")
        try {
          val status = activeConn.responseCode
          if (status !in 200..299) {
            throw IllegalStateException("Download failed (HTTP $status)")
          }

          val contentLen = activeConn.contentLengthLong
          val buffer = ByteArray(32 * 1024)
          val magic = ByteArray(4)
          var magicLen = 0
          var totalBytes = 0L
          var lastPct = -1

          activeConn.inputStream.use { input ->
            partFile.outputStream().use { out ->
              while (true) {
                val read = input.read(buffer)
                if (read <= 0) break
                if (magicLen < 4) {
                  val take = (4 - magicLen).coerceAtMost(read)
                  System.arraycopy(buffer, 0, magic, magicLen, take)
                  magicLen += take
                }
                out.write(buffer, 0, read)
                totalBytes += read
                if (contentLen > 0) {
                  val pct = ((totalBytes * 100L) / contentLen).toInt().coerceIn(0, 99)
                  if (lastPct < 0 || pct - lastPct >= 2) {
                    lastPct = pct
                    notifyUpdateProgress(pct, "downloading", "")
                  }
                }
              }
            }
          }

          if (
            magicLen < 4 ||
            magic[0] != 0x50.toByte() ||
            magic[1] != 0x4B.toByte() ||
            magic[2] != 0x03.toByte() ||
            magic[3] != 0x04.toByte()
          ) {
            throw IllegalStateException("Downloaded file is not a valid APK")
          }
          if (totalBytes <= 5_000_000L) {
            throw IllegalStateException("Downloaded APK is unexpectedly small ($totalBytes bytes)")
          }

          if (finalFile.exists()) {
            finalFile.delete()
          }
          if (!partFile.renameTo(finalFile)) {
            partFile.copyTo(finalFile, overwrite = true)
            partFile.delete()
          }
        } finally {
          activeConn.disconnect()
        }

        apkUpdating = false
        runOnUiThread {
          triggerApkInstaller(finalFile)
        }
      } catch (e: Throwable) {
        partFile.delete()
        apkUpdating = false
        notifyUpdateProgress(0, "error", e.message ?: "Download failed")
      }
    }.start()
  }


  private val powerSaveReceiver = object : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
      applyRefreshRate()
    val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager
    wakeLock = pm?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Nuclear::AudioPlaybackWakeLock")?.apply {
      setReferenceCounted(false)
      acquire()
    }
      val saving = (getSystemService(Context.POWER_SERVICE) as? PowerManager)?.isPowerSaveMode == true
      appWebView?.evaluateJavascript(
        "window.__NUCLEAR_POWER_SAVE__ && window.__NUCLEAR_POWER_SAVE__($saving)",
        null,
      )
    }
  }

  private fun applyRefreshRate() {
    try {
      val display = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        display
      } else {
        @Suppress("DEPRECATION")
        windowManager.defaultDisplay
      }
      val saving = (getSystemService(Context.POWER_SERVICE) as? PowerManager)?.isPowerSaveMode == true
      val modes = display.supportedModes
      val target = if (saving) {
        modes.filter { it.refreshRate <= 60f }.maxByOrNull { it.refreshRate } ?: modes.firstOrNull()
      } else {
        modes.maxByOrNull { it.refreshRate }
      } ?: return
      window.attributes = window.attributes.apply {
        preferredDisplayModeId = target.modeId
        preferredRefreshRate = target.refreshRate
      }
    } catch (_: Throwable) {
      // Some OEMs reject mode changes; the system default still applies.
    }
  }

  private val shakeListener = object : SensorEventListener {
    override fun onSensorChanged(event: SensorEvent) {
      if (!shakeEnabled || event.sensor.type != Sensor.TYPE_ACCELEROMETER) return
      val gx = event.values[0] / SensorManager.GRAVITY_EARTH
      val gy = event.values[1] / SensorManager.GRAVITY_EARTH
      val gz = event.values[2] / SensorManager.GRAVITY_EARTH
      val gForce = sqrt((gx * gx + gy * gy + gz * gz).toDouble()).toFloat()
      val now = SystemClock.elapsedRealtime()
      if (gForce > shakeThresholdG && now - lastShakeAtMs > 1400L) {
        lastShakeAtMs = now
        runOnUiThread {
          appWebView?.evaluateJavascript(
            "window.__NUCLEAR_SHAKE_SKIP__ && window.__NUCLEAR_SHAKE_SKIP__()",
            null,
          )
        }
      }
    }

    override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) {}
  }

  private fun updateShakeSensor(enabled: Boolean, sensitivity: String) {
    shakeThresholdG = when (sensitivity) {
      "high" -> 2.1f
      "low" -> 3.3f
      else -> 2.6f
    }
    if (shakeEnabled == enabled) return
    shakeEnabled = enabled
    runOnUiThread {
      val sm = sensorManager ?: (getSystemService(Context.SENSOR_SERVICE) as? SensorManager).also {
        sensorManager = it
      }
      if (sm == null) return@runOnUiThread
      if (enabled) {
        val accel = sm.getDefaultSensor(Sensor.TYPE_ACCELEROMETER)
        if (accel != null) {
          sm.registerListener(shakeListener, accel, SensorManager.SENSOR_DELAY_UI)
        }
      } else {
        sm.unregisterListener(shakeListener)
      }
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    WindowCompat.setDecorFitsSystemWindows(window, false)
    window.statusBarColor = Color.TRANSPARENT
    window.navigationBarColor = Color.TRANSPARENT
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      // Some OEMs paint an opaque gesture-nav scrim unless this is disabled;
      // the webview already owns the background and the safe-area padding.
      window.isStatusBarContrastEnforced = false
      window.isNavigationBarContrastEnforced = false
    }
    applyLightSystemBars(false)
    applyRefreshRate()
    val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager
    wakeLock = pm?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Nuclear::AudioPlaybackWakeLock")?.apply {
      setReferenceCounted(false)
      acquire()
    }
    ContextCompat.registerReceiver(
      this,
      powerSaveReceiver,
      IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED),
      ContextCompat.RECEIVER_NOT_EXPORTED,
    )
    val mediaPermission =
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        Manifest.permission.READ_MEDIA_AUDIO
      } else {
        Manifest.permission.READ_EXTERNAL_STORAGE
      }
    val isTv = isTelevisionDevice(this)
    val missing = buildList {
      if (
        !isTv &&
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
        checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
      ) {
        add(Manifest.permission.POST_NOTIFICATIONS)
      }
      if (checkSelfPermission(mediaPermission) != PackageManager.PERMISSION_GRANTED) {
        add(mediaPermission)
      }
    }
    if (missing.isNotEmpty()) {
      requestPermissions(missing.toTypedArray(), 1001)
    }
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        val wv = appWebView
        if (wv == null) {
          moveTaskToBack(true)
          return
        }
        wv.evaluateJavascript(
          "(function(){ try { if (window.__NUCLEAR_BACK__) { return Boolean(window.__NUCLEAR_BACK__()); } if (window.history.length > 1) { window.history.back(); return true; } } catch(e) {} return false; })()"
        ) { result ->
          if (result != "true") {
            moveTaskToBack(true)
          }
        }
      }
    })
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    appWebView = webView
    webView.settings.mediaPlaybackRequiresUserGesture = false
    webView.addJavascriptInterface(
      NuclearAndroidBridge(
        applicationContext,
        onShakeConfig = { enabled, sensitivity ->
          updateShakeSensor(enabled, sensitivity)
        },
        onLightSystemBars = { light -> applyLightSystemBars(light) },
        onDownloadAndInstallApk = { apkUrl -> startApkUpdateDownload(apkUrl) },
      ),
      "NuclearAndroid",
    )
    NuclearMediaService.actionListener = { action, positionMs ->
      runOnUiThread {
        appWebView?.evaluateJavascript(
          "window.__NUCLEAR_MEDIA_ACTION__ && window.__NUCLEAR_MEDIA_ACTION__('$action', $positionMs)",
          null,
        )
      }
    }
    NuclearMediaService.eventListener = { json ->
      runOnUiThread {
        appWebView?.evaluateJavascript(
          "window.__NUCLEAR_NATIVE_PLAYBACK__ && window.__NUCLEAR_NATIVE_PLAYBACK__($json)",
          null,
        )
      }
    }
  }

  private fun applyLightSystemBars(light: Boolean) {
    runOnUiThread {
      WindowInsetsControllerCompat(window, window.decorView).apply {
        isAppearanceLightStatusBars = light
        isAppearanceLightNavigationBars = light
      }
    }
  }

  override fun onResume() {
    super.onResume()
    val pending = pendingUpdateApk
    if (pending != null && pending.exists()) {
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O || packageManager.canRequestPackageInstalls()) {
        pendingUpdateApk = null
        triggerApkInstaller(pending)
      }
    }
    appWebView?.onResume()
    appWebView?.resumeTimers()
    appWebView?.requestFocus()
  }

  override fun onPause() {
    super.onPause()
    // Keep JS timers alive for background audio and queue transitions. Do not
    // call WebView.onResume() here: resuming a stopped view confuses the input
    // dispatcher and has caused "no focused window" ANRs on OxygenOS.
    appWebView?.resumeTimers()
  }

  override fun onStop() {
    super.onStop()
    // Keep timers alive with the screen off. Never force the WebView window to
    // VISIBLE here; that makes the window visible to SurfaceFlinger but not
    // focusable to InputDispatcher.
    appWebView?.resumeTimers()
  }

  override fun dispatchKeyEvent(event: KeyEvent): Boolean {
    if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
      val mediaAction = when (event.keyCode) {
        KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE -> "toggle"
        KeyEvent.KEYCODE_MEDIA_PLAY -> "play"
        KeyEvent.KEYCODE_MEDIA_PAUSE -> "pause"
        KeyEvent.KEYCODE_MEDIA_NEXT -> "next"
        KeyEvent.KEYCODE_MEDIA_PREVIOUS -> "previous"
        else -> null
      }
      if (mediaAction != null) {
        val wv = appWebView
        if (wv != null) {
          wv.evaluateJavascript(
            "window.__NUCLEAR_MEDIA_ACTION__ && window.__NUCLEAR_MEDIA_ACTION__('$mediaAction', 0)",
            null,
          )
          return true
        }
      }
    }
    return super.dispatchKeyEvent(event)
  }

  override fun onDestroy() {
    try {
      unregisterReceiver(powerSaveReceiver)
    } catch (_: Throwable) {
      // Already unregistered.
    }
    if (shakeEnabled) {
      sensorManager?.unregisterListener(shakeListener)
      shakeEnabled = false
    }
    NuclearMediaService.actionListener = null
    NuclearMediaService.eventListener = null
    NuclearMediaService.stop(applicationContext)
    wakeLock?.let {
      if (it.isHeld) {
        it.release()
      }
    }
    super.onDestroy()
  }
}
