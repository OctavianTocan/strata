package strata

import android.Manifest.permission.CAMERA
import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.graphics.Bitmap
import android.graphics.Matrix
import android.graphics.SurfaceTexture
import android.hardware.camera2.*
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.net.Uri
import android.provider.Settings
import android.util.Log
import android.view.Surface
import android.view.TextureView
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.google.zxing.*
import com.google.zxing.common.HybridBinarizer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

@Composable
fun Scan(found: (Code) -> Unit, close: () -> Unit) {
    val context = LocalContext.current
    val activity = LocalActivity.current
    val haptics = LocalHapticFeedback.current
    var allowed by remember { mutableStateOf(context.checkSelfPermission(CAMERA) == PERMISSION_GRANTED) }
    var broken by remember { mutableStateOf(false) }
    var refused by remember { mutableStateOf(false) }
    val ask = rememberLauncherForActivityResult(RequestPermission()) { allowed = it; refused = !it }
    LaunchedEffect(Unit) { if (!allowed) ask.launch(CAMERA) }
    // The person may come back from the settings.
    LifecycleResumeEffect(Unit) {
        allowed = context.checkSelfPermission(CAMERA) == PERMISSION_GRANTED
        onPauseOrDispose { }
    }
    DisposableEffect(Unit) {
        // The clock and Android's buttons stand on the dark picture here.
        val bars = activity?.window?.let { WindowCompat.getInsetsController(it, it.decorView) }
        val before = bars?.isAppearanceLightStatusBars ?: false
        fun light(on: Boolean) { bars?.isAppearanceLightStatusBars = on; bars?.isAppearanceLightNavigationBars = on }
        light(false)
        activity?.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        onDispose {
            light(before)
            activity?.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        }
    }
    BackHandler(onBack = close)
    // Without the empty pointerInput, taps would reach the screen behind.
    Box(Modifier.fillMaxSize().background(Color(0xFF1C1B18)).pointerInput(Unit) {}) {
        // The hint is glass over the picture of the camera.
        val picture = rememberGraphicsLayer().let { layer -> remember { Under(layer) { 0 } } }
        if (allowed && !broken) Box(Modifier.fillMaxSize().recorded(picture)) { Camera({ broken = true }) { haptics.performHapticFeedback(HapticFeedbackType.Confirm); found(it) } }
        else if (broken || refused) Column(Modifier.align(Alignment.Center).padding(32.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Text(if (broken) "The camera could not be opened." else "Strata needs the camera to read the code on your computer.", color = Color.White, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
            if (!broken) Button({
                context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
            }, Modifier.padding(top = 20.dp).heightIn(min = 44.dp)) { Text("Open settings", style = MaterialTheme.typography.labelLargeEmphasized) }
        }
        if (allowed && !broken) CompositionLocalProvider(LocalUnder provides picture) {
            Box(Modifier.align(Alignment.Center).padding(bottom = 88.dp).size(264.dp).border(3.dp, Color.White, RoundedCornerShape(31.dp)))
            Box(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(16.dp, 28.dp).glass(RoundedCornerShape(22.dp), Color.White.copy(alpha = 0.10f), 36.dp, Shadow(0.dp, Color.Transparent)).padding(horizontal = 20.dp, vertical = 12.dp)) {
                Text("Point at the code on your computer", color = Color.White, style = MaterialTheme.typography.titleMediumEmphasized)
            }
        }
        Round(R.drawable.ic_close, "Close", Modifier.statusBarsPadding().padding(start = 16.dp, top = 10.dp), act = close)
    }
}

@Composable
private fun Camera(fail: () -> Unit, found: (Code) -> Unit) {
    val context = LocalContext.current
    val view = remember { TextureView(context) }
    AndroidView({ view }, Modifier.fillMaxSize())
    DisposableEffect(view) {
        val camera = Preview(context, view, fail)
        view.surfaceTextureListener = camera
        onDispose { camera.stop() }
    }
    LaunchedEffect(view) {
        val reader = MultiFormatReader().apply { setHints(mapOf(DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE), DecodeHintType.ALSO_INVERTED to true)) }
        val picture = Bitmap.createBitmap(HEIGHT, WIDTH, Bitmap.Config.ARGB_8888)
        val dots = IntArray(WIDTH * HEIGHT)
        while (true) {
            delay(120)
            if (!view.isAvailable) continue
            view.getBitmap(picture)
            val text = withContext(Dispatchers.Default) {
                picture.getPixels(dots, 0, HEIGHT, 0, 0, HEIGHT, WIDTH)
                try { reader.decodeWithState(BinaryBitmap(HybridBinarizer(RGBLuminanceSource(HEIGHT, WIDTH, dots)))).text } catch (_: ReaderException) { null }
            }
            Code.from(text)?.let { found(it); return@LaunchedEffect }
        }
    }
}

private const val WIDTH = 1280
private const val HEIGHT = 720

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
