package com.squirelworks.acorn

import android.annotation.SuppressLint
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.DocumentsContract
import android.Manifest
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import android.webkit.JavascriptInterface
import android.webkit.PermissionRequest
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.ComponentActivity
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import org.json.JSONArray
import org.json.JSONObject
import java.io.FileNotFoundException
import java.util.concurrent.ConcurrentHashMap
import kotlin.concurrent.thread

/**
 * Thin host for the Acorn web app (debug skeleton). The web build and the
 * disc tray ship as assets under `web/` and are served from a private https
 * origin so IndexedDB, fetch and WebAssembly behave as in a browser. The host
 * knows nothing about courses; everything comes from the discs.
 */
class MainActivity : ComponentActivity() {
    private lateinit var web: WebView

    /** Holds the web view, inset from the status bar, display cutout, navigation/gesture bar and keyboard. */
    private lateinit var frame: FrameLayout

    /** Files from a folder the learner picked, by path under `picked/` (served to the web app). */
    private val picked = ConcurrentHashMap<String, Uri>()

    /** The web page's own `<input type=file>` chooser (zipped discs, loose files). */
    private var chooser: ValueCallback<Array<Uri>>? = null
    private val chooserLauncher = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        val cb = chooser
        chooser = null
        cb?.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(r.resultCode, r.data))
    }

    /** A microphone request from the page, held while Android asks the learner. */
    private var micRequest: PermissionRequest? = null
    private val micLauncher = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        val req = micRequest
        micRequest = null
        if (req == null) return@registerForActivityResult
        if (granted) req.grant(arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE)) else req.deny()
    }

    private val folderLauncher = registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
        if (tree == null) return@registerForActivityResult reply(false, error = "No folder was chosen.")
        thread(name = "acorn-folder") {
            try {
                val (name, files) = walk(tree)
                picked.clear()
                files.forEach { (path, uri) -> picked[path] = uri }
                reply(true, name = name, files = files.map { it.first })
            } catch (e: Exception) {
                reply(false, error = "The folder could not be read: ${e.message ?: e.javaClass.simpleName}")
            }
        }
    }

    /** A file the web app wants saved: held until the learner picks where. */
    private var pendingSave: ByteArray? = null
    private val saveLauncher = registerForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val bytes = pendingSave
        pendingSave = null
        if (uri == null || bytes == null) return@registerForActivityResult saved(false, "Nothing was saved.")
        try {
            contentResolver.openOutputStream(uri, "wt")?.use { it.write(bytes) } ?: throw IllegalStateException("could not open the file")
            saved(true)
        } catch (e: Exception) {
            saved(false, e.message ?: e.javaClass.simpleName)
        }
    }

    private fun saved(ok: Boolean, error: String? = null) {
        val j = JSONObject().put("ok", ok)
        if (error != null) j.put("error", error)
        runOnUiThread { web.evaluateJavascript("window.__acornSaved && window.__acornSaved($j)", null) }
    }

    /** What the web app calls (`window.AcornHost`). */
    private inner class Bridge {
        @JavascriptInterface
        fun saveFile(name: String, mime: String, base64: String) {
            try {
                pendingSave = android.util.Base64.decode(base64, android.util.Base64.DEFAULT)
            } catch (e: Exception) {
                return saved(false, "The file could not be prepared.")
            }
            runOnUiThread {
                try {
                    saveLauncher.launch(name)
                } catch (e: Exception) {
                    pendingSave = null
                    saved(false, "No file saver is available on this device.")
                }
            }
        }

        @JavascriptInterface
        fun pickFolder() {
            runOnUiThread {
                try {
                    folderLauncher.launch(null)
                } catch (e: Exception) {
                    reply(false, error = "No folder chooser is available on this device.")
                }
            }
        }
    }

    private fun reply(ok: Boolean, error: String? = null, name: String? = null, files: List<String>? = null) {
        val j = JSONObject().put("ok", ok)
        if (error != null) j.put("error", error)
        if (name != null) j.put("name", name)
        if (files != null) j.put("files", JSONArray(files))
        runOnUiThread {
            web.evaluateJavascript("window.__acornPicked && window.__acornPicked($j)", null)
            if (!ok && error != null) Toast.makeText(this, error, Toast.LENGTH_LONG).show()
        }
    }

    /** Every file under a picked tree as (path starting with the folder's name, uri). */
    private fun walk(tree: Uri): Pair<String, List<Pair<String, Uri>>> {
        val rootId = DocumentsContract.getTreeDocumentId(tree)
        val rootDoc = DocumentsContract.buildDocumentUriUsingTree(tree, rootId)
        var rootName = rootId.substringAfterLast(':').substringAfterLast('/').ifEmpty { "disc" }
        contentResolver.query(rootDoc, arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) rootName = it.getString(0) ?: rootName
        }
        val out = ArrayList<Pair<String, Uri>>()
        fun visit(docId: String, prefix: String) {
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, docId)
            val cols = arrayOf(
                DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE,
            )
            val rows = ArrayList<Triple<String, String, String>>()
            contentResolver.query(children, cols, null, null, null)?.use {
                while (it.moveToNext()) rows.add(Triple(it.getString(0), it.getString(1), it.getString(2)))
            }
            for ((id, name, mime) in rows) {
                if (mime == DocumentsContract.Document.MIME_TYPE_DIR) visit(id, "$prefix$name/")
                else out.add("$prefix$name" to DocumentsContract.buildDocumentUriUsingTree(tree, id))
                if (out.size > MAX_PICKED_FILES) throw IllegalStateException("too many files (more than $MAX_PICKED_FILES)")
            }
        }
        visit(rootId, "$rootName/")
        return rootName to out
    }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        web = WebView(this)
        with(web.settings) {
            javaScriptEnabled = true
            domStorageEnabled = true
            mediaPlaybackRequiresUserGesture = false
            allowFileAccess = false
            allowContentAccess = false
            userAgentString = "$userAgentString AcornHost/0.1"
        }
        web.addJavascriptInterface(Bridge(), "AcornHost")
        web.webChromeClient = object : WebChromeClient() {
            // Speaking exercises: the page may use the microphone, only from the app's own origin and only
            // after the learner has said yes to Android's prompt. Nothing else (camera etc.) is granted.
            override fun onPermissionRequest(request: PermissionRequest) {
                val own = request.origin.host == HOST
                val wantsMic = request.resources.contentEquals(arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE))
                if (!own || !wantsMic) return request.deny()
                if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
                    return request.grant(arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE))
                }
                micRequest?.deny()
                micRequest = request
                runOnUiThread { micLauncher.launch(Manifest.permission.RECORD_AUDIO) }
            }

            override fun onPermissionRequestCanceled(request: PermissionRequest) {
                if (micRequest === request) micRequest = null
            }

            override fun onShowFileChooser(
                view: WebView,
                callback: ValueCallback<Array<Uri>>,
                params: FileChooserParams,
            ): Boolean {
                chooser?.onReceiveValue(null)
                chooser = callback
                val intent = Intent(Intent.ACTION_OPEN_DOCUMENT)
                    .addCategory(Intent.CATEGORY_OPENABLE)
                    .setType("*/*")
                    .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, params.mode == FileChooserParams.MODE_OPEN_MULTIPLE)
                try {
                    chooserLauncher.launch(intent)
                } catch (e: Exception) {
                    chooser = null
                    callback.onReceiveValue(null)
                    val msg = "The file chooser could not be opened on this device."
                    Toast.makeText(this@MainActivity, msg, Toast.LENGTH_LONG).show()
                    view.evaluateJavascript(
                        "(function(){var s=document.querySelector('.status');" +
                            "if(s){s.textContent=${JSONObject.quote(msg)};s.className='status error';}})()",
                        null,
                    )
                }
                return true
            }
        }
        web.webViewClient = object : WebViewClient() {
            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
                val url = request.url
                if (url.host != HOST) return null
                val path = url.path.orEmpty().trimStart('/').ifEmpty { "index.html" }
                if (path.split('/').any { it == ".." }) return notFound()
                if (path.startsWith("picked/")) {
                    val uri = picked[path.removePrefix("picked/")] ?: return notFound()
                    return try {
                        WebResourceResponse(mimeFor(path), null, contentResolver.openInputStream(uri))
                    } catch (e: Exception) {
                        notFound()
                    }
                }
                return try {
                    val stream = assets.open("web/$path")
                    WebResourceResponse(mimeFor(path), null, stream).apply {
                        responseHeaders = mapOf("Cache-Control" to "no-cache")
                    }
                } catch (e: FileNotFoundException) {
                    notFound()
                }
            }

            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean =
                request.url.host != HOST
        }
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (web.canGoBack()) web.goBack() else finish()
            }
        })
        // Draw edge to edge (Android 15 forces it) and keep the page inside the safe area: the top header must not sit under
        // the status bar icons, and the bottom buttons must not sit under the navigation or gesture bar or the keyboard.
        WindowCompat.setDecorFitsSystemWindows(window, false)
        @Suppress("DEPRECATION")
        run {
            window.statusBarColor = Color.TRANSPARENT
            window.navigationBarColor = Color.TRANSPARENT
        }
        frame = FrameLayout(this)
        frame.addView(web, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        ViewCompat.setOnApplyWindowInsetsListener(frame) { _, insets ->
            val safe = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime(),
            )
            val lp = web.layoutParams as FrameLayout.LayoutParams
            lp.setMargins(safe.left, safe.top, safe.right, safe.bottom)
            web.layoutParams = lp
            // consumed here, so the page sees no extra safe-area insets of its own (no double padding)
            WindowInsetsCompat.CONSUMED
        }
        applyChrome()
        setContentView(frame)
        if (savedInstanceState != null) web.restoreState(savedInstanceState) else web.loadUrl("https://$HOST/index.html")
    }

    /** Page-coloured background behind the bars, and bar icons that stay readable in light and dark. */
    private fun applyChrome() {
        val night = (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
        frame.setBackgroundColor(if (night) 0xFF1B1916.toInt() else 0xFFFAF8F3.toInt())
        val c = WindowCompat.getInsetsController(window, frame)
        c.isAppearanceLightStatusBars = !night
        c.isAppearanceLightNavigationBars = !night
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        applyChrome()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        web.saveState(outState)
    }

    private fun notFound() = WebResourceResponse("text/plain", "utf-8", 404, "Not Found", emptyMap(), "".byteInputStream())

    companion object {
        /** Reserved for apps serving their own assets (it never resolves on the network). */
        private const val MAX_PICKED_FILES = 20000

        const val HOST = "appassets.androidplatform.net"

        private val MIME = mapOf(
            "html" to "text/html", "js" to "text/javascript", "css" to "text/css",
            "json" to "application/json", "wasm" to "application/wasm", "svg" to "image/svg+xml",
            "webmanifest" to "application/manifest+json", "opus" to "audio/ogg", "ogg" to "audio/ogg",
            "mp3" to "audio/mpeg", "webp" to "image/webp", "png" to "image/png", "jpg" to "image/jpeg",
            "woff2" to "font/woff2", "ttf" to "font/ttf", "otf" to "font/otf", "txt" to "text/plain",
        )

        fun mimeFor(path: String): String = MIME[path.substringAfterLast('.', "").lowercase()] ?: "application/octet-stream"
    }
}
