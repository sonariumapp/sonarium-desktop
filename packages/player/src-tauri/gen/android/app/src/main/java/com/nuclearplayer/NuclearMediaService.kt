package com.nuclearplayer

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.content.IntentFilter
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.Icon
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.session.MediaNotification
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import androidx.media3.session.MediaStyleNotificationHelper
import androidx.core.app.NotificationCompat
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.SessionResult
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import kotlin.concurrent.thread

/**
 * Media3 media session service.
 *
 * Audio plays in the WebView by default (hifi <audio> + Web Audio DSP); this
 * service owns the system-facing surfaces and forwards transport commands to
 * the WebView through [actionListener]. When `core.playback.nativeAudio` is
 * on, an ExoPlayer inside this service plays the resolved url instead and the
 * mirror tracks that player. In both modes the session stays the single owner
 * of the notification, lock screen, Bluetooth/headset transport and widgets.
 */
class NuclearMediaService : MediaSessionService() {

  data class NowPlaying(
    val title: String,
    val artist: String,
    val album: String,
    val artworkUrl: String,
    val isPlaying: Boolean,
    val positionMs: Long,
    val durationMs: Long,
    val hasPrevious: Boolean,
    val hasNext: Boolean,
    // Lyrics travel with the mirrored state so controllers (MediaController
    // session extras) can read the full track text and sync it themselves.
    val lyricsLrc: String = "",
    val lyricsPlain: String = "",
    val lyricsOffsetMs: Long = 0L,
  )

  companion object {
    private const val CHANNEL_ID = "nuclear_playback"
    private const val NOTIFICATION_ID = 4242
    private const val MEDIA_ID = "nuclear-current"
    private const val ARTWORK_MAX_DIMENSION = 512
    // Refuse anything above this: real covers compress far smaller, so hitting
    // the cap means the body is not a cover we should spend memory on.
    private const val ARTWORK_MAX_BYTES = 8 * 1024 * 1024
    const val ACTION_PLAY = "com.nuclearplayer.media.PLAY"
    const val ACTION_PAUSE = "com.nuclearplayer.media.PAUSE"
    const val ACTION_NEXT = "com.nuclearplayer.media.NEXT"
    const val ACTION_PREVIOUS = "com.nuclearplayer.media.PREVIOUS"
    const val ACTION_STOP = "com.nuclearplayer.media.STOP"

    /** (action, positionMs) -> forwarded to the WebView by MainActivity. */
    @Volatile var actionListener: ((String, Long) -> Unit)? = null

    /** JSON playback events (ready/ended/error/position) -> WebView. */
    @Volatile var eventListener: ((String) -> Unit)? = null

    @Volatile private var instance: NuclearMediaService? = null
    @Volatile private var pending: NowPlaying? = null
    @Volatile private var pendingSource: Pair<String, Long>? = null

    private fun start(context: Context, forPlayback: Boolean) {
      if (instance != null) return
      if (!forPlayback) return
      val intent = Intent(context, NuclearMediaService::class.java)
      try {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
          context.startForegroundService(intent)
        } else {
          context.startService(intent)
        }
      } catch (_: Exception) {
        // Background-start restrictions: will retry on next update from foreground.
      }
    }

    fun update(context: Context, state: NowPlaying) {
      val svc = instance
      if (svc != null) {
        svc.mainHandler.post { svc.apply(state) }
        return
      }
      pending = state
      start(context, state.isPlaying)
    }

    /** Lyrics may resolve after the metadata push; update extras in place. */
    fun updateLyrics(lrc: String, plain: String, offsetMs: Long) {
      val svc = instance ?: return
      svc.mainHandler.post { svc.applyLyrics(lrc, plain, offsetMs) }
    }

    fun setSource(context: Context, url: String, startPositionMs: Long) {
      val svc = instance
      if (svc != null) {
        svc.mainHandler.post { svc.setNativeSource(url, startPositionMs) }
      } else {
        pendingSource = url to startPositionMs
        start(context, true)
      }
    }

    fun play(context: Context) {
      val svc = instance
      if (svc != null) {
        svc.mainHandler.post { svc.playNow() }
      } else {
        start(context, true)
      }
    }

    fun pause(context: Context) {
      instance?.mainHandler?.post { instance?.pauseNow() }
    }

    fun seekTo(context: Context, positionMs: Long) {
      instance?.mainHandler?.post { instance?.seekNow(positionMs) }
    }

    fun stopNativePlayback(context: Context) {
      instance?.mainHandler?.post { instance?.stopNative() }
    }

    fun setVolume(context: Context, volume: Float) {
      instance?.mainHandler?.post { instance?.nativePlayer?.volume = volume.coerceIn(0f, 1f) }
    }

    fun stopPlayback(context: Context) {
      val svc = instance ?: return
      svc.mainHandler.post { svc.stopPlaybackInternal() }
    }

    fun positionMs(): Long = instance?.mirrorPositionNow() ?: 0L

    fun durationMs(): Long = instance?.currentDurationMs() ?: 0L

    fun stop(context: Context) {
      instance?.let { svc -> svc.mainHandler.post { svc.shutdown() } }
        ?: context.stopService(Intent(context, NuclearMediaService::class.java))
    }

    private fun ensureStarted(context: Context): NuclearMediaService? {
      instance?.let { return it }
      start(context, true)
      return instance
    }
  }

  private val mainHandler = Handler(Looper.getMainLooper())
  private val artworkExecutor = Executors.newSingleThreadExecutor()
  @Volatile private var artworkRequestId = 0
  private var wakeLock: PowerManager.WakeLock? = null
  private lateinit var session: MediaSession
  private lateinit var player: MirrorPlayer
  private var nativePlayer: ExoPlayer? = null
  private var nativeMode = false
  private var nativeSourceUrl: String? = null
  private var current: NowPlaying? = null
  private var artworkUrl: String? = null
  private var artwork: Bitmap? = null
  private var widgetHasNext = true
  private var widgetHasPrevious = true
  private var isForeground = false
  private var metadataState: MediaMetadata? = null

  private var mirrorPlaying = false
  private var mirrorPositionMs = 0L
  private var mirrorDurationMs = 0L
  private var mirrorPositionSetAt = SystemClock.elapsedRealtime()

  private val detachForegroundRunnable = Runnable {
    if (current?.isPlaying != true && isForeground) {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
        stopForeground(STOP_FOREGROUND_DETACH)
      } else {
        @Suppress("DEPRECATION") stopForeground(false)
      }
      isForeground = false
    }
  }

  private val noisyReceiver = object : BroadcastReceiver() {
    override fun onReceive(context: Context?, intent: Intent?) {
      if (intent?.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) {
        pauseFromSystem()
      }
    }
  }
  private var noisyRegistered = false

  /**
   * State-only player. It never renders audio; it exists so Media3 exposes an
   * accurate lock screen/notification transport state, and so every command
   * from the system can be forwarded to the WebView player that actually owns
   * the stream.
   */
  private inner class MirrorPlayer(looper: Looper) : SimpleBasePlayer(looper) {
    fun update(state: NowPlaying) {
      mirrorPlaying = state.isPlaying
      mirrorPositionMs = state.positionMs.coerceAtLeast(0)
      mirrorDurationMs = state.durationMs.coerceAtLeast(0)
      mirrorPositionSetAt = SystemClock.elapsedRealtime()
      invalidateState()
    }

    fun updateFromNative(isPlaying: Boolean, positionMs: Long, durationMs: Long) {
      mirrorPlaying = isPlaying
      mirrorPositionMs = positionMs.coerceAtLeast(0)
      mirrorDurationMs = durationMs.coerceAtLeast(0)
      mirrorPositionSetAt = SystemClock.elapsedRealtime()
      invalidateState()
    }

    fun positionNow(): Long =
      if (mirrorPlaying) {
        mirrorPositionMs + (SystemClock.elapsedRealtime() - mirrorPositionSetAt)
      } else {
        mirrorPositionMs
      }

    override fun getState(): State {
      val hasItem = current != null
      val md = metadataState ?: MediaMetadata.EMPTY
      val playlist = if (!hasItem) {
        emptyList()
      } else {
        listOf(
          MediaItemData.Builder(MEDIA_ID)
            .setMediaItem(
              MediaItem.Builder()
                .setMediaId(MEDIA_ID)
                .setMediaMetadata(md)
                .build(),
            )
            .setMediaMetadata(md)
            .setDurationUs(
              if (mirrorDurationMs > 0) mirrorDurationMs * 1000 else C.TIME_UNSET,
            )
            .setIsSeekable(true)
            .build(),
        )
      }

      return State.Builder()
        .setAvailableCommands(Player.Commands.Builder().addAllCommands().build())
        .setPlayWhenReady(
          mirrorPlaying,
          Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST,
        )
        .setPlaybackState(if (hasItem) Player.STATE_READY else Player.STATE_IDLE)
        .setPlaylist(playlist)
        .setCurrentMediaItemIndex(0)
        .setContentPositionMs(
          SimpleBasePlayer.PositionSupplier.getExtrapolating(
            mirrorPositionMs,
            if (mirrorPlaying) 1f else 0f,
          ),
        )
        .build()
    }

    override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
      mirrorPositionMs = positionNow()
      mirrorPositionSetAt = SystemClock.elapsedRealtime()
      mirrorPlaying = playWhenReady
      invalidateState()
      if (nativeMode) {
        if (playWhenReady) nativePlayer?.play() else nativePlayer?.pause()
      } else {
        dispatch(if (playWhenReady) "play" else "pause")
      }
      return Futures.immediateFuture(null)
    }

    override fun handleSeek(
      mediaItemIndex: Int,
      positionMs: Long,
      seekCommand: Int,
    ): ListenableFuture<*> {
      when (seekCommand) {
        // next/previous are dispatched by sessionCallback below; seeking the
        // single-item mirror would only fight the queue that lives in JS.
        Player.COMMAND_SEEK_TO_NEXT,
        Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
        Player.COMMAND_SEEK_TO_PREVIOUS,
        Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> Unit
        else -> {
          mirrorPositionMs = positionMs.coerceAtLeast(0)
          mirrorPositionSetAt = SystemClock.elapsedRealtime()
          invalidateState()
          if (nativeMode) nativePlayer?.seekTo(positionMs) else dispatch("seek", positionMs)
        }
      }
      return Futures.immediateFuture(null)
    }

    override fun handleStop(): ListenableFuture<*> {
      pauseNow()
      return Futures.immediateFuture(null)
    }

    override fun handleRelease(): ListenableFuture<*> = Futures.immediateFuture(null)

    fun pauseNow() {
      mirrorPositionMs = positionNow()
      mirrorPositionSetAt = SystemClock.elapsedRealtime()
      mirrorPlaying = false
      invalidateState()
      dispatch("pause")
    }

    fun refresh() {
      invalidateState()
    }
  }

  private fun mirrorPositionNow(): Long = player.positionNow()

  private fun currentDurationMs(): Long = mirrorDurationMs

  private fun pauseFromSystem() {
    player.pauseNow()
  }

  private val sessionCallback = object : MediaSession.Callback {
    // Play/pause/seek go straight to the player. The queue lives in the web
    // UI, so next/previous are intercepted and handed over to it instead.
    override fun onPlayerCommandRequest(
      session: MediaSession,
      controller: MediaSession.ControllerInfo,
      command: Int,
    ): Int = when (command) {
      Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM -> {
        dispatch("next")
        SessionResult.RESULT_SUCCESS
      }
      Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> {
        dispatch("previous")
        SessionResult.RESULT_SUCCESS
      }
      Player.COMMAND_STOP -> {
        dispatch("pause")
        SessionResult.RESULT_INFO_SKIPPED
      }
      else -> SessionResult.RESULT_SUCCESS
    }
  }

  private val notificationProvider = object : MediaNotification.Provider {
    override fun createNotification(
      mediaSession: MediaSession,
      customLayout: ImmutableList<androidx.media3.session.CommandButton>,
      actionFactory: MediaNotification.ActionFactory,
      onNotificationChangedCallback: MediaNotification.Provider.Callback,
    ): MediaNotification {
      return MediaNotification(
        NOTIFICATION_ID,
        buildNotification(nowPlayingFromPlayer(), mediaSession, actionFactory),
      )
    }

    override fun handleCustomCommand(
      session: MediaSession,
      action: String,
      extras: android.os.Bundle,
    ): Boolean = false
  }

  override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession = session

  override fun onCreate() {
    super.onCreate()
    instance = this
    createChannel()

    player = MirrorPlayer(Looper.getMainLooper())
    nativePlayer = ExoPlayer.Builder(this)
      .setAudioAttributes(
        AudioAttributes.Builder()
          .setUsage(C.USAGE_MEDIA)
          .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
          .build(),
        true,
      )
      .setHandleAudioBecomingNoisy(true)
      .build()
      .apply {
        addListener(object : Player.Listener {
          override fun onPlaybackStateChanged(state: Int) {
            when (state) {
              Player.STATE_READY -> emit("ready")
              Player.STATE_ENDED -> {
                emit("ended")
                syncMirrorFromNative()
              }
            }
          }

          override fun onIsPlayingChanged(isPlaying: Boolean) {
            syncMirrorFromNative()
            if (isPlaying) startTicking() else stopTicking()
          }

          override fun onPlayerError(error: androidx.media3.common.PlaybackException) {
            emit(
              "error",
              "code" to (error.errorCodeName),
              "message" to (error.message ?: "Native playback failed"),
            )
            syncMirrorFromNative()
          }
        })
      }
    val powerManager = getSystemService(Context.POWER_SERVICE) as? PowerManager
    wakeLock = powerManager?.newWakeLock(
      PowerManager.PARTIAL_WAKE_LOCK,
      "Nuclear::Playback",
    )?.apply { setReferenceCounted(false) }
    registerNoisy()

    session = MediaSession.Builder(this, player)
      // media3 1.8 requires unique session ids; a per-instance uuid keeps
      // restarts from colliding with a session that was not yet released.
      .setId(UUID.randomUUID().toString())
      .setSessionActivity(contentIntent())
      .setCallback(sessionCallback)
      .build()
    setMediaNotificationProvider(notificationProvider)

    pendingSource?.let { (url, position) ->
      pendingSource = null
      setNativeSource(url, position)
    }
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    when (intent?.action) {
      ACTION_PLAY -> {
        dispatch("play")
        goForeground(buildNotification(nowPlayingFromPlayer(), session))
        return START_NOT_STICKY
      }
      ACTION_PAUSE -> {
        dispatch("pause")
        goForeground(buildNotification(nowPlayingFromPlayer(), session))
        return START_NOT_STICKY
      }
      ACTION_NEXT -> {
        dispatch("next")
        goForeground(buildNotification(nowPlayingFromPlayer(), session))
        return START_NOT_STICKY
      }
      ACTION_PREVIOUS -> {
        dispatch("previous")
        goForeground(buildNotification(nowPlayingFromPlayer(), session))
        return START_NOT_STICKY
      }
      ACTION_STOP -> {
        dispatch("pause")
        shutdown()
        return START_NOT_STICKY
      }
      else -> {
        // Started via startForegroundService (metadata update) or a media
        // button press. Apply the first snapshot so the session is not left
        // empty, but never invent a playing state for a null-intent restart.
        val state = pending ?: current
        pending = null
        if (state == null) {
          stopSelf()
          return START_NOT_STICKY
        }
        apply(state)
        super.onStartCommand(intent, flags, startId)
        return START_NOT_STICKY
      }
    }
  }

  override fun onDestroy() {
    instance = null
    mainHandler.removeCallbacks(detachForegroundRunnable)
    artworkExecutor.shutdownNow()
    releaseWakeLock()
    unregisterNoisy()
    // release the session so media3's unique-id registry frees it; without
    // this the next onCreate throws "Session ID must be unique" and kills
    // the whole app.
    nativePlayer?.release()
    nativePlayer = null
    session.release()
    player.release()
    super.onDestroy()
  }

  // ---- Playback source ---------------------------------------------------

  private fun stopPlaybackInternal() {
    current = null
    metadataState = null
    artwork = null
    artworkUrl = null
    setSessionExtras("", "", 0L)
    player.stop()
    player.refresh()
  }

  // ---- Metadata / notification mirror ------------------------------------

  private fun apply(state: NowPlaying) {
    current = state
    widgetHasNext = state.hasNext
    widgetHasPrevious = state.hasPrevious

    if (state.artworkUrl != artworkUrl) {
      artworkUrl = state.artworkUrl
      artwork = null
      if (state.artworkUrl.isNotBlank()) loadArtwork(state.artworkUrl)
    }

    metadataState = mediaMetadataFrom(state)
    player.update(state)
    setSessionExtras(state.lyricsLrc, state.lyricsPlain, state.lyricsOffsetMs)
    if (state.isPlaying) acquireWakeLock() else releaseWakeLock()

    try {
      NuclearWidgetProvider.updateAll(this, state.title, state.artist, state.isPlaying, artwork)
    } catch (_: Exception) {}
    if (state.isPlaying) {
      mainHandler.removeCallbacks(detachForegroundRunnable)
      goForeground(buildNotification(nowPlayingFromPlayer(), session))
    } else {
      notificationManager().notify(NOTIFICATION_ID, buildNotification(nowPlayingFromPlayer(), session))
      mainHandler.removeCallbacks(detachForegroundRunnable)
      mainHandler.postDelayed(detachForegroundRunnable, 60_000L)
    }
  }

  private fun acquireWakeLock() {
    wakeLock?.let { if (!it.isHeld) it.acquire() }
  }

  private fun releaseWakeLock() {
    wakeLock?.let { if (it.isHeld) it.release() }
  }

  private fun applyLyrics(lrc: String, plain: String, offsetMs: Long) {
    current = current?.copy(
      lyricsLrc = lrc,
      lyricsPlain = plain,
      lyricsOffsetMs = offsetMs,
    )
    setSessionExtras(lrc, plain, offsetMs)
  }

  private fun setSessionExtras(lrc: String, plain: String, offsetMs: Long) {
    if (!::session.isInitialized) return
    val hasLyrics = lrc.isNotBlank() || plain.isNotBlank()
    val extras = Bundle()
    if (lrc.isNotBlank()) extras.putString("lyrics.lrc", lrc)
    if (plain.isNotBlank()) extras.putString("lyrics.plain", plain)
    if (hasLyrics) extras.putLong("lyrics.offset_ms", offsetMs)
    try {
      session.setSessionExtras(extras)
    } catch (_: Exception) {
      // Session may be releasing; extras are best-effort.
    }
  }

  private fun mediaMetadataFrom(state: NowPlaying): MediaMetadata =
    MediaMetadata.Builder()
      .setTitle(state.title)
      .setArtist(state.artist)
      .setAlbumTitle(state.album)
      .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
      .apply { if (state.artworkUrl.isNotBlank()) setArtworkUri(android.net.Uri.parse(state.artworkUrl)) }
      .build()

  private fun nowPlayingFromPlayer(): NowPlaying {
    val current = current
    return NowPlaying(
      title = current?.title ?: "Nuclear",
      artist = current?.artist ?: "",
      album = current?.album ?: "",
      artworkUrl = current?.artworkUrl ?: "",
      isPlaying = mirrorPlaying,
      positionMs = player.positionNow(),
      durationMs = current?.durationMs ?: 0L,
      hasPrevious = widgetHasPrevious,
      hasNext = widgetHasNext,
    )
  }

  private fun defaultNowPlaying() =
    NowPlaying("Nuclear", "", "", "", true, 0, 0, false, false)

  // ---- JS event pump ------------------------------------------------------

  private fun emit(vararg pairs: Any) {
    // emit("ready") | emit("position", "positionMs" to x, "durationMs" to y) | emit("error", "code" to c, "message" to m)
    val json = buildString {
      append('{')
      append("\"type\":")
      val type = pairs[0] as String
      append('"').append(type).append('"')
      var i = 1
      while (i < pairs.size) {
        append(',')
        append('"').append(pairs[i] as String).append("\":")
        append(jsonValue(pairs[i + 1]))
        i += 2
      }
      append('}')
    }
    eventListener?.invoke(json)
  }

  private fun jsonValue(v: Any): String = when (v) {
    is Long, is Int -> v.toString()
    is Double -> v.toString()
    is Boolean -> v.toString()
    else -> "\"" + v.toString()
      .replace("\\", "\\\\")
      .replace("\"", "\\\"")
      .replace("\n", " ")
      .replace("\r", " ") + "\""
  }

  private fun setNativeSource(url: String, startPositionMs: Long) {
    val exo = nativePlayer ?: return
    nativeMode = true
    if (nativeSourceUrl != url) {
      nativeSourceUrl = url
      exo.setMediaItem(MediaItem.fromUri(url))
      exo.prepare()
    }
    exo.seekTo(startPositionMs.coerceAtLeast(0))
  }

  private fun playNow() {
    val exo = nativePlayer
    if (nativeMode && exo != null) {
      exo.play()
      startTicking()
    } else {
      dispatch("play")
    }
  }

  private fun pauseNow() {
    val exo = nativePlayer
    if (nativeMode && exo != null) {
      exo.pause()
      stopTicking()
    } else {
      dispatch("pause")
    }
  }

  private fun seekNow(positionMs: Long) {
    val exo = nativePlayer
    if (nativeMode && exo != null) {
      exo.seekTo(positionMs.coerceAtLeast(0))
    } else {
      dispatch("seek", positionMs)
    }
  }

  private fun stopNative() {
    nativeMode = false
    nativeSourceUrl = null
    nativePlayer?.stop()
    nativePlayer?.clearMediaItems()
    stopTicking()
  }

  private fun syncMirrorFromNative() {
    val exo = nativePlayer ?: return
    player.updateFromNative(
      isPlaying = exo.isPlaying,
      positionMs = exo.currentPosition.coerceAtLeast(0),
      durationMs = exo.duration.takeIf { it > 0 } ?: mirrorDurationMs,
    )
  }

  private val tick = object : Runnable {
    override fun run() {
      val exo = nativePlayer ?: return
      if (!nativeMode || !exo.isPlaying) return
      val position = exo.currentPosition.coerceAtLeast(0)
      val duration = exo.duration.takeIf { it > 0 } ?: mirrorDurationMs
      player.updateFromNative(true, position, duration)
      emit("position", "positionMs" to position, "durationMs" to duration)
      mainHandler.postDelayed(this, 500)
    }
  }

  private fun startTicking() {
    mainHandler.removeCallbacks(tick)
    mainHandler.postDelayed(tick, 500)
  }

  private fun stopTicking() {
    mainHandler.removeCallbacks(tick)
  }

  // ---- Service plumbing ---------------------------------------------------

  private fun goForeground(notification: Notification) {
    try {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
      } else {
        startForeground(NOTIFICATION_ID, notification)
      }
      isForeground = true
    } catch (_: Exception) {
      // Background-start restriction or a bad notification; do not keep a
      // phantom foreground service alive without a client.
      stopSelf()
    }
  }

  private fun dispatch(action: String, positionMs: Long = 0) {
    actionListener?.invoke(action, positionMs)
  }

  private fun shutdown() {
    stopTicking()
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
      stopForeground(STOP_FOREGROUND_REMOVE)
    } else {
      @Suppress("DEPRECATION") stopForeground(true)
    }
    stopPlaybackInternal()
    stopSelf()
  }

  private fun registerNoisy() {
    if (noisyRegistered) return
    val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      registerReceiver(noisyReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
    } else {
      registerReceiver(noisyReceiver, filter)
    }
    noisyRegistered = true
  }

  private fun unregisterNoisy() {
    if (!noisyRegistered) return
    try { unregisterReceiver(noisyReceiver) } catch (_: Exception) {}
    noisyRegistered = false
  }

  private fun loadArtwork(url: String) {
    val requestId = ++artworkRequestId
    if (artworkExecutor.isShutdown) return
    try {
      artworkExecutor.execute {
        var bmp: Bitmap? = null
        try {
          val conn = URL(url).openConnection() as HttpURLConnection
          try {
            conn.connectTimeout = 8000
            conn.readTimeout = 8000
            conn.setRequestProperty("User-Agent", "Mozilla/5.0 Nuclear")
            conn.inputStream.use { bmp = decodeBounded(it) }
          } finally {
            conn.disconnect()
          }
        } catch (_: Throwable) {
          // Throwable, not Exception: OutOfMemoryError is an Error, and one
          // escaping this thread kills the whole process.
          bmp = null
        }
        val decoded = bmp
        if (decoded == null) return@execute
        mainHandler.post {
          if (artworkUrl != url || artworkRequestId != requestId) {
            decoded.recycle()
            return@post
          }
          artwork = decoded
          current?.let {
            try {
              NuclearWidgetProvider.updateAll(this, it.title, it.artist, it.isPlaying, decoded)
            } catch (_: Exception) {}
          }
          notificationManager().notify(
            NOTIFICATION_ID,
            buildNotification(nowPlayingFromPlayer(), session),
          )
        }
      }
    } catch (_: RejectedExecutionException) {
      // The service is shutting down; a late artwork request is not worth a crash.
    }
  }

  /**
   * Artwork URLs are untrusted sizes: a 3000x3000 cover decodes to ~36MB and
   * an 8000x8000 one to ~250MB, enough to OOM the process under memory
   * pressure. Read a capped buffer, decode bounds first, then sample down so
   * the full bitmap never materializes.
   */
  private fun decodeBounded(input: InputStream): Bitmap? {
    var bytes = ByteArray(1 shl 20)
    var read = 0
    while (read < ARTWORK_MAX_BYTES) {
      if (read == bytes.size) {
        bytes = bytes.copyOf(minOf(bytes.size * 2, ARTWORK_MAX_BYTES))
      }
      val n = input.read(bytes, read, bytes.size - read)
      if (n < 0) break
      read += n
    }
    // Hit the cap (or beyond): not a cover, refuse.
    if (read == ARTWORK_MAX_BYTES) return null

    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, read, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null

    val opts = BitmapFactory.Options().apply {
      inSampleSize = sampleSizeFor(bounds.outWidth, bounds.outHeight, ARTWORK_MAX_DIMENSION)
    }
    val decoded = BitmapFactory.decodeByteArray(bytes, 0, read, opts) ?: return null
    val scaled = scale(decoded)
    if (scaled !== decoded) decoded.recycle()
    return scaled
  }

  /** Largest power of two keeping the shorter side at or above [target]. */
  private fun sampleSizeFor(width: Int, height: Int, target: Int): Int {
    var sample = 1
    while (minOf(width, height) / (sample * 2) >= target) {
      sample *= 2
    }
    return sample
  }

  private fun scale(src: Bitmap): Bitmap {
    val max = ARTWORK_MAX_DIMENSION
    if (src.width <= max && src.height <= max) return src
    val ratio = minOf(max.toFloat() / src.width, max.toFloat() / src.height)
    val scaled = Bitmap.createScaledBitmap(src, (src.width * ratio).toInt(), (src.height * ratio).toInt(), true)
    if (scaled !== src) src.recycle()
    return scaled
  }

  private fun notificationManager() =
    getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

  private fun createChannel() {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      val channel = NotificationChannel(CHANNEL_ID, "Now playing", NotificationManager.IMPORTANCE_LOW).apply {
        description = "Media controls for the current track"
        setShowBadge(false)
        lockscreenVisibility = Notification.VISIBILITY_PUBLIC
      }
      notificationManager().createNotificationChannel(channel)
    }
  }

  private fun contentIntent(): PendingIntent {
    val launch = packageManager.getLaunchIntentForPackage(packageName)
      ?: Intent(this, MainActivity::class.java)
    launch.flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_REORDER_TO_FRONT
    return PendingIntent.getActivity(this, 0, launch, pendingFlags())
  }

  private fun pendingFlags() =
    PendingIntent.FLAG_UPDATE_CURRENT or
      (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0)

  private fun buildNotification(
    state: NowPlaying,
    mediaSession: MediaSession? = null,
    actionFactory: MediaNotification.ActionFactory? = null,
  ): Notification {
    val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      NotificationCompat.Builder(this, CHANNEL_ID)
    } else {
      @Suppress("DEPRECATION") NotificationCompat.Builder(this)
    }

    val playPause = if (actionFactory != null && mediaSession != null) {
      NotificationCompat.Action.Builder(
        if (state.isPlaying) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play,
        if (state.isPlaying) "Pause" else "Play",
        actionFactory.createMediaActionPendingIntent(
          mediaSession,
          Player.COMMAND_PLAY_PAUSE.toLong(),
        ),
      ).build()
    } else {
      serviceAction(
        if (state.isPlaying) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play,
        if (state.isPlaying) "Pause" else "Play",
        serviceIntent(if (state.isPlaying) ACTION_PAUSE else ACTION_PLAY, if (state.isPlaying) 2 else 1),
      )
    }

    val style: NotificationCompat.Style? = mediaSession?.let {
      MediaStyleNotificationHelper.MediaStyle(it).setShowActionsInCompactView(0, 1, 2)
    }

    style?.let { builder.setStyle(it) }
    return builder
      .setSmallIcon(R.drawable.ic_stat_nuclear)
      .setContentTitle(state.title)
      .setContentText(state.artist)
      .setSubText(state.album.ifBlank { null })
      .setLargeIcon(artwork)
      .setContentIntent(contentIntent())
      .setDeleteIntent(serviceIntent(ACTION_STOP, 5))
      .setVisibility(Notification.VISIBILITY_PUBLIC)
      .setCategory(Notification.CATEGORY_TRANSPORT)
      .setOnlyAlertOnce(true)
      .setShowWhen(false)
      .setOngoing(state.isPlaying)
      .apply {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
          setColorized(true)
        }
      }
      .addAction(previousAction(actionFactory, mediaSession))
      .addAction(playPause)
      .addAction(nextAction(actionFactory, mediaSession))
      .build()
  }

  private fun previousAction(
    actionFactory: MediaNotification.ActionFactory?,
    mediaSession: MediaSession?,
  ): NotificationCompat.Action = if (actionFactory != null && mediaSession != null) {
    NotificationCompat.Action.Builder(
      android.R.drawable.ic_media_previous,
      "Previous",
      actionFactory.createMediaActionPendingIntent(mediaSession, Player.COMMAND_SEEK_TO_PREVIOUS.toLong()),
    ).build()
  } else {
    serviceAction(
      android.R.drawable.ic_media_previous,
      "Previous",
      serviceIntent(ACTION_PREVIOUS, 3),
    )
  }

  private fun nextAction(
    actionFactory: MediaNotification.ActionFactory?,
    mediaSession: MediaSession?,
  ): NotificationCompat.Action = if (actionFactory != null && mediaSession != null) {
    NotificationCompat.Action.Builder(
      android.R.drawable.ic_media_next,
      "Next",
      actionFactory.createMediaActionPendingIntent(mediaSession, Player.COMMAND_SEEK_TO_NEXT.toLong()),
    ).build()
  } else {
    serviceAction(
      android.R.drawable.ic_media_next,
      "Next",
      serviceIntent(ACTION_NEXT, 4),
    )
  }

  private fun serviceAction(iconRes: Int, title: String, intent: PendingIntent): NotificationCompat.Action =
    NotificationCompat.Action.Builder(iconRes, title, intent).build()

  private fun serviceIntent(action: String, requestCode: Int): PendingIntent {
    val i = Intent(this, NuclearMediaService::class.java).setAction(action)
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      PendingIntent.getForegroundService(this, requestCode, i, pendingFlags())
    } else {
      PendingIntent.getService(this, requestCode, i, pendingFlags())
    }
  }
}
