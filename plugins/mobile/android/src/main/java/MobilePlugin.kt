package ai.qiaomu.subcast.mobileplugin

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ContentValues
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.view.HapticFeedbackConstants
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.ByteBuffer
import java.nio.charset.Charset
import java.nio.charset.CodingErrorAction

@InvokeArg
class ShareArgs {
    var text: String? = null
    var path: String? = null
    var mime: String? = null
    var title: String? = null
}

@InvokeArg
class SavePhotoArgs {
    var path: String = ""
    var title: String? = null
}

@InvokeArg
class NowPlayingArgs {
    var title: String = ""
    var artist: String? = null
    var artwork: String? = null
    var duration: Double? = null
    var position: Double? = null
    var rate: Double? = null
    var playing: Boolean = false
}

/** Background audio (a media-playback foreground service), the media notification and the share sheet. */
@TauriPlugin
class MobilePlugin(private val activity: Activity) : Plugin(activity) {
    private var askedNotifications = false
    private var pluginWebView: WebView? = null

    override fun load(webView: WebView) {
        pluginWebView = webView
        // Media buttons in the notification / on a headset come back to the page as the `remote` event.
        PlaybackService.onRemote = { action, position ->
            val data = JSObject()
            data.put("action", action)
            if (position != null) data.put("position", position)
            trigger("remote", data)
        }
        // A web view keeps playing in the background only if its timers and media are not paused with the activity.
        webView.settings.mediaPlaybackRequiresUserGesture = false
        // Edge-to-edge: Android's web view reports no env(safe-area-inset-*), so the page gets the status bar and
        // gesture bar heights as CSS variables (in CSS pixels).
        ViewCompat.setOnApplyWindowInsetsListener(webView) { v, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            val d = v.resources.displayMetrics.density
            safeTop = bars.top / d
            safeBottom = bars.bottom / d
            safeLeft = bars.left / d
            safeRight = bars.right / d
            v.post {
                webView.evaluateJavascript(
                    "document.documentElement.style.setProperty('--safe-top','${safeTop}px');" +
                        "document.documentElement.style.setProperty('--safe-bottom','${safeBottom}px');" +
                        "document.documentElement.style.setProperty('--safe-left','${safeLeft}px');" +
                        "document.documentElement.style.setProperty('--safe-right','${safeRight}px');",
                    null,
                )
            }
            insets
        }
        webView.requestApplyInsets()
    }

    private var safeTop = 0f
    private var safeBottom = 0f
    private var safeLeft = 0f
    private var safeRight = 0f

    /** The bar heights, for a page that loaded after the insets arrived. */
    @Command
    fun insets(invoke: Invoke) {
        val r = JSObject()
        r.put("top", safeTop.toDouble())
        r.put("bottom", safeBottom.toDouble())
        r.put("left", safeLeft.toDouble())
        r.put("right", safeRight.toDouble())
        invoke.resolve(r)
    }

    @Command
    fun nowPlaying(invoke: Invoke) {
        val args = invoke.parseArgs(NowPlayingArgs::class.java)
        if (args.playing && !askedNotifications && Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(activity, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            askedNotifications = true
            ActivityCompat.requestPermissions(activity, arrayOf(Manifest.permission.POST_NOTIFICATIONS), 7301)
        }
        PlaybackService.update(activity, PlaybackService.Info(args.title, args.artist, args.artwork, args.duration ?: 0.0, args.position ?: 0.0, args.rate ?: 1.0, args.playing))
        invoke.resolve()
    }

    @Command
    fun clearNowPlaying(invoke: Invoke) {
        PlaybackService.stop(activity)
        invoke.resolve()
    }

    @Command
    fun selectionFeedback(invoke: Invoke) {
        val target = pluginWebView ?: activity.window?.decorView
        target?.post { target.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK) }
        invoke.resolve()
    }

    @Command
    fun share(invoke: Invoke) {
        val args = invoke.parseArgs(ShareArgs::class.java)
        val intent = Intent(Intent.ACTION_SEND)
        var file: File? = args.path?.let { File(it) }
        val text = args.text
        if (file == null && text != null && text.length > 2000 && args.title != null) {
            // Long text (an OPML export) goes as a file.
            file = File(activity.cacheDir, args.title!!).apply { writeText(text) }
        }
        if (file != null) {
            val uri = FileProvider.getUriForFile(activity, activity.packageName + ".subcast.files", file)
            intent.type = args.mime ?: if (file.name.endsWith(".png")) "image/png" else "text/plain"
            intent.putExtra(Intent.EXTRA_STREAM, uri)
            intent.clipData = ClipData.newRawUri(args.title ?: file.name, uri)
            intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        } else if (text != null) {
            intent.type = "text/plain"
            intent.putExtra(Intent.EXTRA_TEXT, text)
        } else {
            invoke.reject("nothing to share"); return
        }
        args.title?.let { intent.putExtra(Intent.EXTRA_SUBJECT, it) }
        val chooser = Intent.createChooser(intent, args.title)
        chooser.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        activity.startActivity(chooser)
        invoke.resolve()
    }

    @Command
    fun pickTextFile(invoke: Invoke) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
        }
        startActivityForResult(invoke, intent, "onPickTextFileResult")
    }

    @ActivityCallback
    fun onPickTextFileResult(invoke: Invoke, result: ActivityResult) {
        if (result.resultCode != Activity.RESULT_OK) {
            invoke.resolve(null)
            return
        }
        val uri = result.data?.data
        if (uri == null) {
            invoke.resolve(null)
            return
        }
        try {
            val name = queryDisplayName(uri) ?: uri.lastPathSegment ?: "subscriptions.opml"
            val bytes = activity.contentResolver.openInputStream(uri)?.use { input ->
                val maxBytes = 20 * 1024 * 1024
                val buf = ByteArray(8192)
                val out = ByteArrayOutputStream()
                while (true) {
                    val n = input.read(buf)
                    if (n <= 0) break
                    if (out.size() + n > maxBytes) {
                        invoke.reject("文件过大，请选择 20 MB 以内的订阅文件")
                        return
                    }
                    out.write(buf, 0, n)
                }
                out.toByteArray()
            } ?: run {
                invoke.reject("无法读取所选文件")
                return
            }
            val content = decodeTextBytes(bytes)
            invoke.resolve(JSObject().apply {
                put("name", name)
                put("content", content)
            })
        } catch (e: Exception) {
            invoke.reject(e.message ?: "无法读取所选文件")
        }
    }

    @Command
    fun savePhoto(invoke: Invoke) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            invoke.resolve(JSObject().apply { put("saved", false) })
            return
        }
        val args = invoke.parseArgs(SavePhotoArgs::class.java)
        val file = File(args.path)
        if (!file.exists()) {
            invoke.reject("无法读取海报图片文件")
            return
        }
        val base = (args.title?.trim()?.takeIf { it.isNotEmpty() } ?: file.nameWithoutExtension)
            .replace(Regex("[/\\\\:*?\"<>|]"), "_")
            .take(60)
            .ifEmpty { "SubCast" }
        val displayName = if (base.endsWith(".png", ignoreCase = true)) base else "$base.png"
        val resolver = activity.contentResolver
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, displayName)
            put(MediaStore.Images.Media.MIME_TYPE, "image/png")
            put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/SubCast")
            put(MediaStore.Images.Media.IS_PENDING, 1)
        }
        val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
        if (uri == null) {
            invoke.resolve(JSObject().apply { put("saved", false) })
            return
        }
        try {
            resolver.openOutputStream(uri)?.use { out ->
                file.inputStream().use { input -> input.copyTo(out) }
            } ?: run {
                resolver.delete(uri, null, null)
                invoke.resolve(JSObject().apply { put("saved", false) })
                return
            }
            values.clear()
            values.put(MediaStore.Images.Media.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
            invoke.resolve(JSObject().apply { put("saved", true) })
        } catch (e: Exception) {
            resolver.delete(uri, null, null)
            invoke.reject(e.message ?: "无法保存到相册")
        }
    }

    private fun queryDisplayName(uri: Uri): String? {
        return activity.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
                val index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (index >= 0) cursor.getString(index) else null
            } else null
        }
    }

    private fun decodeTextBytes(bytes: ByteArray): String {
        if (bytes.size >= 2) {
            val b0 = bytes[0].toInt() and 0xFF
            val b1 = bytes[1].toInt() and 0xFF
            if ((b0 == 0xFE && b1 == 0xFF) || (b0 == 0xFF && b1 == 0xFE)) {
                return String(bytes, Charsets.UTF_16)
            }
        }
        return try {
            Charsets.UTF_8.newDecoder()
                .onMalformedInput(CodingErrorAction.REPORT)
                .onUnmappableCharacter(CodingErrorAction.REPORT)
                .decode(ByteBuffer.wrap(bytes))
                .toString()
        } catch (_: Exception) {
            try {
                String(bytes, Charset.forName("GB18030"))
            } catch (_: Exception) {
                String(bytes, Charsets.UTF_8)
            }
        }
    }
}
