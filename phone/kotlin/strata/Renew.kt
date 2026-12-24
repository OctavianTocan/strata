package strata

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Typeface
import android.graphics.fonts.Font
import android.graphics.fonts.FontFamily
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.os.SystemClock
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.min
import kotlin.math.sin

fun Context.dp(size: Float): Float = size * resources.displayMetrics.density
fun Context.dp(size: Int): Int = dp(size.toFloat()).toInt()
private fun Context.sp(size: Float) = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, size, resources.displayMetrics)
fun Context.named(name: String, type: String): Int = resources.getIdentifier(name, type, packageName)
private fun Context.letters(weight: Int) = Typeface.CustomFallbackBuilder(
    FontFamily.Builder(Font.Builder(resources, named("flex", "font")).setFontVariationSettings("'wght' $weight").build()).build(),
).build()

/** Words in the app's own letters. */
fun Context.words(says: String, size: Float, line: Float, weight: Int, ink: Int): TextView = TextView(this).apply {
    text = says
    typeface = letters(weight)
    textSize = size
    fontFeatureSettings = "'tnum'"
    includeFontPadding = false
    lineHeight = sp(line).toInt()
    setTextColor(ink)
}

/** The clock and Android's buttons are dark on a [light] ground. */
fun Activity.bars(light: Boolean) {
    val both = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
    window.insetsController?.setSystemBarsAppearance(if (light) both else 0, both)
}

private class Look(dark: Boolean) {
    val ground = if (dark) 0xFF131311.toInt() else 0xFFEEECE7.toInt()
    val glow = if (dark) 0xFF5C250E.toInt() else 0xFFF7E7DC.toInt()
    val ink = if (dark) 0xFFF4EFE6.toInt() else 0xFF1C1B18.toInt()
    val soft = if (dark) 0xFFACA69D.toInt() else 0xFF57534D.toInt()
    val main = if (dark) 0xFFE69870.toInt() else 0xFFA6522C.toInt()
    val deep = if (dark) 0xFFC87044.toInt() else 0xFF7A3519.toInt()
    val on = if (dark) 0xFF3B1809.toInt() else 0xFFFFFFFF.toInt()
    val track = if (dark) 0xFF463228.toInt() else 0xFFE7CCBC.toInt()
}

/**
 * The whole screen while a newer Strata waits, and when this one does not open anymore. It needs nothing but Android itself,
 * so a version whose other parts are broken can still be replaced.
 */
class Renew : Activity() {
    private lateinit var look: Look
    private lateinit var heading: TextView
    private lateinit var news: LinearLayout
    private lateinit var says: TextView
    private lateinit var button: Wide
    private var shown: List<News>? = null
    private var slow = false
    private val late = Runnable { slow = true; show() }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // The manifest turns this off for the screen that this one stands in for.
        window.setFlags(WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED, WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED)
        val dark = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        look = Look(dark)
        heading = words("", 45f, 52f, 600, look.ink).apply { isAccessibilityHeading = true }
        news = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        says = words("", 16f, 24f, 400, look.soft).apply { gravity = Gravity.CENTER; accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE }
        button = Wide(this, look, letters(700))
        val page = Stack(this).apply {
            setPadding(dp(24), dp(56), dp(24), dp(40))
            addView(Mark(this@Renew, look), dp(104), dp(104))
            addView(heading, below(28))
            addView(news, below(28))
        }
        val foot = Stack(this).apply {
            setPadding(dp(24), 0, dp(24), dp(24))
            addView(says, MATCH_PARENT, WRAP_CONTENT)
            addView(button, below(14))
        }
        fun middle() = FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.CENTER_HORIZONTAL)
        val roll = object : ScrollView(this) { override fun getTopFadingEdgeStrength() = 0f }.apply {
            isVerticalFadingEdgeEnabled = true
            setFadingEdgeLength(dp(32))
            isVerticalScrollBarEnabled = false
            addView(page, middle())
        }
        val all = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(look.ground, look.glow))
            addView(roll, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
            addView(FrameLayout(this@Renew).apply { addView(foot, middle()) }, MATCH_PARENT, WRAP_CONTENT)
            setOnApplyWindowInsetsListener { view, insets ->
                val safe = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                view.setPadding(safe.left, safe.top, safe.right, safe.bottom)
                WindowInsets.CONSUMED
            }
        }
        window.setDecorFitsSystemWindows(false)
        @Suppress("DEPRECATION") run { window.statusBarColor = 0; window.navigationBarColor = 0 }
        window.isNavigationBarContrastEnforced = false
        setContentView(all)
        bars(!dark)
        button.setOnClickListener {
            slow = false
            if (app.updates.offer == null) { app.starts.again(); app.again() } else app.updates.install(this)
        }
    }

    private fun below(gap: Int) = LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(gap) }

    private fun show() {
        val offer = app.updates.offer
        if (offer == null && !app.starts.broken) return app.again()
        heading.text = if (offer == null) "Strata did not open" else "A new version is ready"
        if (offer != null && offer.news !== shown) { shown = offer.news; tell(offer.news) }
        val phase = app.updates.phase
        if (phase != Phase.Installing) { slow = false; button.removeCallbacks(late) } else if (!slow && !button.waits) button.postDelayed(late, 30_000)
        button.waits = phase == Phase.Installing
        val text = when {
            offer == null -> "It closed twice before its first picture. If a new version helps, it will show up here."
            phase == Phase.Asking -> "Android first wants to know that Strata may install its own updates."
            phase == Phase.Loading -> "Downloading"
            phase == Phase.Installing && slow -> "Android is still checking the new version. If nothing happens, try again."
            phase == Phase.Installing -> "Installing. Strata closes when it is done. Open it again then."
            phase == Phase.Failed && app.updates.got < 1 -> "The download stopped. Is the phone online?"
            phase == Phase.Failed -> "Android did not install it."
            else -> ""
        }
        if (says.text.toString() != text) says.text = text
        says.visibility = if (text.isEmpty()) View.GONE else View.VISIBLE
        button.show(
            when {
                offer == null || phase == Phase.Failed || slow -> "Try again"
                phase == Phase.Ready -> "Update"
                phase == Phase.Asking -> "Allow updates"
                else -> null
            },
            if (phase == Phase.Loading) app.updates.got else 1f,
        )
    }

    /** What the new versions bring, under the days they came on. The newest is first. */
    private fun tell(all: List<News>) {
        news.removeAllViews()
        fun day(seconds: Long) = Instant.ofEpochSecond(seconds).atZone(ZoneId.systemDefault()).minusHours(4).toLocalDate()
        val today = day(System.currentTimeMillis() / 1000)
        all.sortedByDescending { it.code }.groupBy { day(it.code * 60L) }.forEach { (day, brought) ->
            news.addView(words(day.near(today), 16f, 24f, 700, look.ink).apply { isAccessibilityHeading = true }, below(if (news.childCount == 0) 0 else 24))
            brought.flatMap { it.notes }.forEach { note ->
                news.addView(LinearLayout(this).apply {
                    addView(View(this@Renew).apply { background = GradientDrawable().apply { shape = GradientDrawable.OVAL; setColor(look.main) } }, LinearLayout.LayoutParams(dp(6), dp(6)).apply { topMargin = (sp(12f) - dp(3f)).toInt(); marginEnd = dp(12) })
                    addView(words(note, 16f, 24f, 400, look.ink), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
                }, below(10))
            }
        }
    }

    private fun LocalDate.near(today: LocalDate): String = when (this) {
        today -> "Today"
        today.minusDays(1) -> "Yesterday"
        else -> format(DateTimeFormatter.ofPattern("EEEE d MMMM", Locale.ENGLISH))
    }

    override fun onStart() {
        super.onStart()
        app.open = this
        show()
        app.updates.watch(::show)
    }

    override fun onResume() {
        super.onResume()
        app.updates.resume()
    }

    override fun onStop() {
        super.onStop()
        app.updates.rest()
        if (app.open == this) app.open = null
    }
}

/** Puts its parts under each other, and is never wider than words are good to read. */
private class Stack(context: Context) : LinearLayout(context) {
    init { orientation = VERTICAL }
    override fun onMeasure(width: Int, height: Int) = super.onMeasure(MeasureSpec.makeMeasureSpec(min(MeasureSpec.getSize(width), context.dp(528)), MeasureSpec.getMode(width)), height)
}

/** The app's sign on a cookie that turns once in forty seconds. */
private class Mark(context: Context, look: Look) : View(context) {
    private val dough = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = look.main }
    private val sign = context.getDrawable(context.named("logo", "drawable"))?.mutate()?.apply { setTint(look.on) }
    private var cookie = Path()

    override fun onSizeChanged(width: Int, height: Int, oldWidth: Int, oldHeight: Int) {
        cookie = cookie(width.toFloat())
        val over = context.dp(14)
        sign?.setBounds(-over, -over, width + over, height + over)
    }

    override fun onDraw(canvas: Canvas) {
        canvas.save()
        canvas.rotate(SystemClock.uptimeMillis() % 40_000 * 0.009f, width / 2f, height / 2f)
        canvas.drawPath(cookie, dough)
        canvas.restore()
        sign?.draw(canvas)
        if (android.animation.ValueAnimator.areAnimatorsEnabled()) postInvalidateOnAnimation()
    }
}

/** Material's cookie with nine sides: eighteen arcs that run into each other. */
private fun cookie(size: Float) = Path().apply {
    val unit = size / 1.7846f
    fun arc(way: Float, far: Float, from: Float, sweep: Float) {
        val (x, y) = listOf(cos(Math.toRadians(way.toDouble())), sin(Math.toRadians(way.toDouble()))).map { size / 2 + it.toFloat() * far * unit }
        val r = 0.281f * unit
        arcTo(x - r, y - r, x + r, y + r, from, sweep, false)
    }
    for (i in 0 until 9) {
        val way = i * 40f - 90f
        arc(way, 0.6207f, way - 42.2f, 84.4f)
        arc(way + 20f, 1.1035f, way + 222.2f, -44.4f)
    }
    close()
}

/** The main button. While the phone works, it flattens into a line, and the line becomes a wave. */
@SuppressLint("ViewConstructor")
private class Wide(context: Context, private val look: Look, letters: Typeface?) : View(context) {
    private val high = context.dp(56f)
    private val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = letters; textSize = context.sp(16f); textAlign = Paint.Align.CENTER }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = context.dp(4f); strokeCap = Paint.Cap.ROUND; strokeJoin = Paint.Join.ROUND }
    private var words = ""
    private var goal = 1f
    private var down = 0f
    private var flat = 0f
    private var far = 0f
    private var wave = 0f
    private var last = 0L
    /** Whether the time after which Android takes too long already runs. */
    var waits = false

    init { isFocusable = true; isClickable = true; accessibilityDelegate = object : AccessibilityDelegate() {
        override fun onInitializeAccessibilityNodeInfo(host: View, info: android.view.accessibility.AccessibilityNodeInfo) {
            super.onInitializeAccessibilityNodeInfo(host, info)
            info.className = "android.widget.Button"
        }
    } }

    fun show(text: String?, got: Float) {
        if (isEnabled && text == null) far = 0f
        isEnabled = text != null
        if (text != null) { words = text; contentDescription = text }
        goal = got
        postInvalidateOnAnimation()
    }

    override fun onMeasure(width: Int, height: Int) = setMeasuredDimension(MeasureSpec.getSize(width), high.toInt())
    override fun drawableStateChanged() { super.drawableStateChanged(); postInvalidateOnAnimation() }

    override fun onDraw(canvas: Canvas) {
        val now = SystemClock.uptimeMillis()
        val passed = ((now - last) / 1000f).coerceAtMost(0.05f)
        last = now
        var moves = false
        fun follow(from: Float, to: Float, speed: Float): Float {
            if (abs(to - from) < 0.002f) return to
            moves = true
            return from + (to - from) * (1 - exp(-speed * passed))
        }
        val press = isPressed && isEnabled
        down = follow(down, if (press) 1f else 0f, if (press) 30f else 14f)
        flat = follow(flat, if (isEnabled) 0f else 1f, 14f)
        val works = flat == 1f
        wave = follow(wave, if (works) 1f else 0f, 8f)
        far = follow(far, if (works) goal else 0f, 6f)
        if (works) wave(canvas, now) else {
            val cut = (high - context.dp(4f)) / 2 * flat
            val round = high / 2 + (context.dp(16f) - high / 2) * down
            fill.color = blend(look.main, look.deep, down)
            canvas.drawRoundRect(0f, cut, width.toFloat(), height - cut, round, round, fill)
            ink.color = look.on
            ink.alpha = ((1 - flat * 2.5f).coerceIn(0f, 1f) * 255).toInt()
            canvas.drawText(words, width / 2f, height / 2f - (ink.ascent() + ink.descent()) / 2, ink)
        }
        if (moves || works) postInvalidateOnAnimation()
    }

    private fun wave(canvas: Canvas, now: Long) {
        val (thin, middle) = context.dp(4f) to height / 2f
        val edge = thin / 2
        val end = edge + (width - thin) * far
        line.color = look.track
        if (end + 2 * thin < width - edge) canvas.drawLine(end + 2 * thin, middle, width - edge, middle, line)
        fill.color = look.main
        canvas.drawCircle(width - edge, middle, edge, fill)
        line.color = look.main
        val (long, tall) = context.dp(40f) to context.dp(3f) * wave
        val path = Path()
        var x = edge
        while (true) {
            val y = middle + tall * sin((x / long - now % 1000 / 1000f) * 2 * Math.PI.toFloat())
            if (path.isEmpty) path.moveTo(x, y) else path.lineTo(x, y)
            if (x >= end) break
            x = min(x + thin / 2, end)
        }
        canvas.drawPath(path, line)
    }

    private fun blend(a: Int, b: Int, part: Float): Int {
        fun mixed(shift: Int) = ((a shr shift and 255) + ((b shr shift and 255) - (a shr shift and 255)) * part).toInt()
        return android.graphics.Color.rgb(mixed(16), mixed(8), mixed(0))
    }
}
