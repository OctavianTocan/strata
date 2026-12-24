package strata

import android.Manifest.permission.CAMERA
import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RenderEffect
import android.graphics.RenderNode
import android.graphics.Shader
import android.graphics.SurfaceTexture
import android.graphics.drawable.GradientDrawable
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.util.Log
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.Surface
import android.view.TextureView
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import java.util.concurrent.Executors

private const val WHITE = 0xFFFFFFFF.toInt()
private const val WIDTH = 1280
private const val HEIGHT = 720

/** Reads the code on a computer with the camera, and closes as soon as it has one of Strata's. */
class Scan : Activity() {
    private lateinit var over: Over
    private lateinit var frame: View
    private lateinit var hint: TextView
    private lateinit var trouble: LinearLayout
    private val work = Executors.newSingleThreadExecutor()
    private val picture by lazy { Bitmap.createBitmap(HEIGHT, WIDTH, Bitmap.Config.ARGB_8888) }
    private val dots by lazy { IntArray(WIDTH * HEIGHT) }
    private var camera: Preview? = null
    private var broken = false
    private val look = Runnable { look() }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        over = Over(this)
        frame = View(this).apply { background = GradientDrawable().apply { cornerRadius = dp(31f); setStroke(dp(3), WHITE) } }
        hint = words("Point at the code on your computer", 16f, 24f, 700, WHITE).apply { setPadding(dp(20), dp(12), dp(20), dp(12)) }
        val close = ImageView(this).apply {
            setImageResource(named("ic_close", "drawable"))
            setColorFilter(WHITE)
            scaleType = ImageView.ScaleType.CENTER
            contentDescription = "Close"
            setOnClickListener { finish() }
        }
        trouble = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER; setPadding(dp(32), dp(32), dp(32), dp(32)) }
        over.setBackgroundColor(0xFF1C1B18.toInt())
        over.addView(frame, FrameLayout.LayoutParams(dp(264), dp(264), Gravity.CENTER).apply { bottomMargin = dp(88) })
        over.addView(hint, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL))
        over.addView(trouble, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.CENTER))
        over.addView(close, FrameLayout.LayoutParams(dp(44), dp(44)))
        over.glass = mapOf(hint to dp(22f), close to dp(22f))
        over.setOnApplyWindowInsetsListener { _, insets ->
            val safe = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            (close.layoutParams as FrameLayout.LayoutParams).setMargins(safe.left + dp(16), safe.top + dp(10), 0, 0)
            (hint.layoutParams as FrameLayout.LayoutParams).setMargins(dp(16), 0, dp(16), safe.bottom + dp(28))
            over.requestLayout()
            WindowInsets.CONSUMED
        }
        window.setDecorFitsSystemWindows(false)
        @Suppress("DEPRECATION") run { window.statusBarColor = 0; window.navigationBarColor = 0 }
        window.isNavigationBarContrastEnforced = false
        setContentView(over)
        bars(false)
        show()
        if (!allowed() && savedInstanceState == null) requestPermissions(arrayOf(CAMERA), 1)
    }

    private fun allowed() = checkSelfPermission(CAMERA) == PERMISSION_GRANTED

    /** Without the permission, or without a camera, words stand where the picture would be. */
    private fun show(refused: Boolean = false) {
        val works = allowed() && !broken
        for (view in listOf(frame, hint)) view.visibility = if (works) View.VISIBLE else View.GONE
        trouble.removeAllViews()
        if (works) return
        if (!broken && !refused) return
        trouble.addView(words(if (broken) "The camera could not be opened." else "Strata needs the camera to read the code on your computer.", 16f, 24f, 400, WHITE).apply { gravity = Gravity.CENTER })
        if (!broken) trouble.addView(words("Open settings", 14f, 20f, 600, WHITE).apply {
            gravity = Gravity.CENTER
            setPadding(dp(24), 0, dp(24), 0)
            background = GradientDrawable().apply { cornerRadius = dp(22f); setColor(0xFFA6522C.toInt()) }
            setOnClickListener { startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))) }
        }, LinearLayout.LayoutParams(WRAP_CONTENT, dp(44)).apply { topMargin = dp(20) })
    }

    override fun onRequestPermissionsResult(request: Int, permissions: Array<out String>, results: IntArray) = begin()

    override fun onResume() {
        super.onResume()
        app.open = this
        if (allowed()) begin()
    }

    private fun begin() {
        show(refused = !allowed())
        if (!allowed() || camera != null || broken) return
        val view = TextureView(this)
        camera = Preview(this, view) { broken = true; show() }.also { view.surfaceTextureListener = it }
        over.addView(view, 0, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        over.picture = view
        over.postDelayed(look, 120)
    }

    private fun look() {
        val view = over.picture ?: return
        if (!view.isAvailable) { over.postDelayed(look, 120); return }
        view.getBitmap(picture)
        work.execute {
            picture.getPixels(dots, 0, HEIGHT, 0, 0, HEIGHT, WIDTH)
            val grey = ByteArray(dots.size) { val dot = dots[it]; (((dot shr 16 and 255) + (dot shr 7 and 510) + (dot and 255)) / 4).toByte() }
            val text = Native.decode(grey, HEIGHT, WIDTH)
            over.post { if (text != null && Native.scanned(text)) found() else if (over.picture != null) over.postDelayed(look, 120) }
        }
    }

    private fun found() {
        over.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
        finish()
    }

    override fun onStop() {
        super.onStop()
        over.removeCallbacks(look)
        camera?.stop()
        camera = null
        over.picture?.let(over::removeView)
        over.picture = null
        if (app.open == this) app.open = null
    }

    override fun onDestroy() {
        super.onDestroy()
        work.shutdown()
    }
}

/** The picture of the camera with everything on top of it. What is made of [glass] shows the picture behind it blurred. */
private class Over(context: Context) : FrameLayout(context) {
    var glass = mapOf<View, Float>()
    var picture: TextureView? = null
    private val whole = RenderNode("picture")
    private val panes = mutableMapOf<View, RenderNode>()
    private val tint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x1AFFFFFF }
    private val rim = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x3DFFFFFF; style = Paint.Style.STROKE; strokeWidth = context.dp(1f) }

    override fun drawChild(canvas: Canvas, child: View, time: Long): Boolean {
        if (child == picture && canvas.isHardwareAccelerated) {
            whole.setPosition(0, 0, width, height)
            val more = super.drawChild(whole.beginRecording(), child, time)
            whole.endRecording()
            canvas.drawRenderNode(whole)
            return more
        }
        glass[child]?.let { if (child.visibility == View.VISIBLE) pane(canvas, child, it) }
        return super.drawChild(canvas, child, time)
    }

    private fun pane(canvas: Canvas, child: View, round: Float) {
        val (left, top, right, bottom) = listOf(child.left, child.top, child.right, child.bottom).map(Int::toFloat)
        if (picture != null && canvas.isHardwareAccelerated) {
            val blurred = panes.getOrPut(child) { RenderNode("glass").apply { setRenderEffect(RenderEffect.createBlurEffect(context.dp(18f), context.dp(18f), Shader.TileMode.CLAMP)) } }
            blurred.setPosition(child.left, child.top, child.right, child.bottom)
            blurred.beginRecording().run { translate(-left, -top); drawRenderNode(whole) }
            blurred.endRecording()
            canvas.save()
            canvas.clipPath(Path().apply { addRoundRect(left, top, right, bottom, round, round, Path.Direction.CW) })
            canvas.drawRenderNode(blurred)
            canvas.restore()
        }
        canvas.drawRoundRect(left, top, right, bottom, round, round, tint)
        val half = rim.strokeWidth / 2
        canvas.drawRoundRect(left + half, top + half, right - half, bottom - half, round - half, round - half, rim)
    }
}

/** Shows the back camera, upright and filling the view. */
private class Preview(private val context: Context, private val view: TextureView, private val fail: () -> Unit) : CameraDevice.StateCallback(), TextureView.SurfaceTextureListener {
    private var device: CameraDevice? = null
    private var stopped = false

    @SuppressLint("MissingPermission")
    override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) {
        texture.setDefaultBufferSize(WIDTH, HEIGHT)
        onSurfaceTextureSizeChanged(texture, width, height)
        try {
            val manager = context.getSystemService(CameraManager::class.java)
            val back = manager.cameraIdList.firstOrNull { manager.getCameraCharacteristics(it)[CameraCharacteristics.LENS_FACING] == CameraMetadata.LENS_FACING_BACK } ?: return fail()
            manager.openCamera(back, context.mainExecutor, this)
        } catch (e: CameraAccessException) { broke(e.message) }
    }

    override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, width: Int, height: Int) {
        val scale = maxOf(width / HEIGHT.toFloat(), height / WIDTH.toFloat())
        view.setTransform(Matrix().apply { setScale(HEIGHT * scale / width, WIDTH * scale / height, width / 2f, height / 2f) })
    }

    override fun onSurfaceTextureUpdated(texture: SurfaceTexture) = Unit
    override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean { stop(); return true }

    override fun onOpened(camera: CameraDevice) {
        val texture = view.surfaceTexture
        if (stopped || texture == null) return camera.close()
        device = camera
        val surface = Surface(texture)
        camera.createCaptureSession(SessionConfiguration(SessionConfiguration.SESSION_REGULAR, listOf(OutputConfiguration(surface)), context.mainExecutor, object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(session: CameraCaptureSession) {
                if (stopped) return
                try {
                    session.setRepeatingRequest(camera.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
                        addTarget(surface)
                        set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
                    }.build(), null, null)
                } catch (e: CameraAccessException) { broke(e.message) }
            }
            override fun onConfigureFailed(session: CameraCaptureSession) = broke("no session")
        }))
    }

    override fun onDisconnected(camera: CameraDevice) { camera.close(); broke("taken by another app") }
    override fun onError(camera: CameraDevice, error: Int) { camera.close(); broke("error $error") }

    private fun broke(why: String?) {
        Log.w("strata", "camera: $why")
        if (!stopped) fail()
    }

    fun stop() { stopped = true; device?.close(); device = null }
}
