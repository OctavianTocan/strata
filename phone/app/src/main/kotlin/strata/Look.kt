package strata

import android.text.format.DateFormat
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.ripple.RippleAlpha
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.font.FontWeight.Companion.Bold
import androidx.compose.ui.text.font.FontWeight.Companion.Medium
import androidx.compose.ui.text.font.FontWeight.Companion.Normal
import androidx.compose.ui.text.font.FontWeight.Companion.SemiBold
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.sp
import java.time.Instant
import java.time.LocalDate
import java.time.YearMonth
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

// The colours, sizes and type below are the variables and styles of the "Strata Design System" file in Figma.

private val light = lightColorScheme(
    primary = Color(0xFFA6522C), onPrimary = Color.White, primaryContainer = Color(0xFFF7E7DC), onPrimaryContainer = Color(0xFF7A3519), inversePrimary = Color(0xFFE69870),
    secondary = Color(0xFF795E52), onSecondary = Color.White, secondaryContainer = Color(0xFFE7CCBC), onSecondaryContainer = Color(0xFF2E1E16),
    tertiary = Color(0xFF2E6135), onTertiary = Color.White, tertiaryContainer = Color(0xFFD4ECCE), onTertiaryContainer = Color(0xFF0E280D),
    background = Color(0xFFEEECE7), onBackground = Color(0xFF1C1B18), surface = Color(0xFFFCFAF6), onSurface = Color(0xFF1C1B18), onSurfaceVariant = Color(0xFF57534D),
    surfaceDim = Color(0xFFF4EFE6), surfaceBright = Color(0xFFFCFAF6), surfaceContainerLowest = Color.White, surfaceContainerLow = Color(0xFFFCFAF6),
    surfaceContainer = Color(0xFFF6F3ED), surfaceContainerHigh = Color(0xFFEEECE7), surfaceContainerHighest = Color(0xFFE7E4DD), surfaceTint = Color(0xFFA6522C),
    inverseSurface = Color(0xFF1C1B18), inverseOnSurface = Color(0xFFFCFAF6), outline = Color(0xFF8E887F), outlineVariant = Color(0xFFE3DFD7),
    error = Color(0xFFBA1A1A), onError = Color.White, errorContainer = Color(0xFFFFEDEA), onErrorContainer = Color(0xFFBA1A1A),
)

private val dark = darkColorScheme(
    primary = Color(0xFFE69870), onPrimary = Color(0xFF3B1809), primaryContainer = Color(0xFF5C250E), onPrimaryContainer = Color(0xFFFFDCC9), inversePrimary = Color(0xFFA6522C),
    secondary = Color(0xFFCBADA0), onSecondary = Color(0xFF2E1E16), secondaryContainer = Color(0xFF463228), onSecondaryContainer = Color(0xFFF3E3D8),
    tertiary = Color(0xFFB5DCB4), onTertiary = Color(0xFF0E280D), tertiaryContainer = Color(0xFF294426), onTertiaryContainer = Color(0xFFD4ECCE),
    background = Color(0xFF131311), onBackground = Color(0xFFF4EFE6), surface = Color(0xFF141412), onSurface = Color(0xFFF4EFE6), onSurfaceVariant = Color(0xFFACA69D),
    surfaceDim = Color(0xFF11100E), surfaceBright = Color(0xFF38342F), surfaceContainerLowest = Color(0xFF131311), surfaceContainerLow = Color(0xFF21201D),
    surfaceContainer = Color(0xFF25221F), surfaceContainerHigh = Color(0xFF2B2824), surfaceContainerHighest = Color(0xFF38342F), surfaceTint = Color(0xFFE69870),
    inverseSurface = Color(0xFFF4EFE6), inverseOnSurface = Color(0xFF1C1B18), outline = Color(0xFF5E5951), outlineVariant = Color(0xFF38342F),
    error = Color(0xFFFFB4AB), onError = Color(0xFF690005), errorContainer = Color(0xFF690005), onErrorContainer = Color(0xFFFFDAD6),
)

/** A soft fill, the colour of what stands on it, and the strong colour of an icon without a fill. */
class Tint(val back: Color, val on: Color, val line: Color = on)
private fun tint(back: Long, on: Long, line: Long) = Tint(Color(back), Color(on), Color(line))

/** What Material has no name for. [deep] is the main colour while it is pressed. The backdrop behind everything is Material's background. */
class Extra(
    val panel: Color, val card: Color, val muted: Color, val hairline: Color, val rim: Color, val dock: Color, val sheet: Color, val scrim: Color, val lift: Color, val near: Color, val deep: Color,
    val peach: Tint, val sage: Tint, val plum: Tint, val amber: Tint, val teal: Tint, val sky: Tint, val rose: Tint, val olive: Tint, val berry: Tint, val stone: Tint,
) {
    /** The colours that a project can have. */
    val hues = listOf(peach, sage, plum, amber, teal, sky, rose, olive, berry, stone)
}

private val lightExtra = Extra(
    panel = Color(0xFFFDFCF9), card = Color.White, muted = Color(0xFF726D65), hairline = Color.White.copy(alpha = 0.86f), rim = Color.White.copy(alpha = 0.90f),
    dock = Color(0xFFE3DBCF).copy(alpha = 0.34f), sheet = Color.White.copy(alpha = 0.74f), scrim = Color.Black.copy(alpha = 0.32f), lift = Color(0xFF38281C).copy(alpha = 0.12f), near = Color(0xFF1C1B18).copy(alpha = 0.07f), deep = Color(0xFF7A3519),
    peach = tint(0xFFF7E7DC, 0xFF6E2E14, 0xFFA6522C), sage = tint(0xFFD4ECCE, 0xFF204523, 0xFF3A7A3F), plum = tint(0xFFEFEAFB, 0xFF3C2A6B, 0xFF6A52B3),
    amber = tint(0xFFFCECD5, 0xFF8A5314, 0xFF8F6200), teal = tint(0xFFD5EFEA, 0xFF1F635B, 0xFF17766A), sky = tint(0xFFDCEAF9, 0xFF1F4E7E, 0xFF2C6DAE),
    rose = tint(0xFFFBE4E7, 0xFF932B45, 0xFFB5375A), olive = tint(0xFFECEFCB, 0xFF545C12, 0xFF6A7313), berry = tint(0xFFF7E3F2, 0xFF7B2C69, 0xFF96397F),
    stone = tint(0xFFEEECE7, 0xFF5E5951, 0xFF6B665E),
)

private val darkExtra = Extra(
    panel = Color(0xFF1B1B18), card = Color(0xFF2B2824), muted = Color(0xFF9B958C), hairline = Color.White.copy(alpha = 0.14f), rim = Color.White.copy(alpha = 0.26f),
    dock = Color(0xFF45413C).copy(alpha = 0.40f), sheet = Color(0xFF2F2B27).copy(alpha = 0.66f), scrim = Color.Black.copy(alpha = 0.56f), lift = Color.Black.copy(alpha = 0.50f), near = Color.Black.copy(alpha = 0.34f), deep = Color(0xFFC87044),
    peach = tint(0xFF5C250E, 0xFFF7CEB5, 0xFFE69870), sage = tint(0xFF294426, 0xFFC7ECC3, 0xFF8CCB8B), plum = tint(0xFF3C2A6B, 0xFFDFD4FA, 0xFFB9A4F0),
    amber = tint(0xFF4B3510, 0xFFF4D9A2, 0xFFE3B75B), teal = tint(0xFF17403B, 0xFFBCE9E1, 0xFF6FCBBD), sky = tint(0xFF1D3C5A, 0xFFC1DDF8, 0xFF86BDF0),
    rose = tint(0xFF5B2130, 0xFFFAC9D2, 0xFFF09AAC), olive = tint(0xFF3B4112, 0xFFDEE5A6, 0xFFC3CD6B), berry = tint(0xFF4E2245, 0xFFF3C8E6, 0xFFE19AD0),
    stone = tint(0xFF38342F, 0xFFCFC8BE, 0xFFB5AFA5),
)

private val LocalExtra = staticCompositionLocalOf { lightExtra }
val MaterialTheme.extra: Extra @Composable @ReadOnlyComposable get() = LocalExtra.current

/** Whether the phone counts to 24 hours. Asked once, because every row needs it and the phone looks it up anew each time. */
private val LocalFull = staticCompositionLocalOf { true }

private val flex = FontFamily(listOf(Normal, Medium, SemiBold, Bold).map { Font(R.font.flex, it, variationSettings = FontVariation.Settings(FontVariation.weight(it.weight))) })

private fun style(size: Int, line: Int, weight: FontWeight, breaks: LineBreak = LineBreak.Simple) = TextStyle(
    fontFamily = flex, fontSize = size.sp, lineHeight = line.sp, fontWeight = weight, fontFeatureSettings = "tnum", lineBreak = breaks,
    lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
)

private val type = Typography(
    displayMediumEmphasized = style(45, 52, SemiBold, LineBreak.Heading), headlineSmallEmphasized = style(24, 32, SemiBold, LineBreak.Heading),
    headlineLarge = style(32, 40, Normal, LineBreak.Heading), headlineLargeEmphasized = style(32, 40, SemiBold, LineBreak.Heading),
    titleLarge = style(22, 28, Normal, LineBreak.Heading), titleLargeEmphasized = style(22, 28, SemiBold, LineBreak.Heading),
    titleMedium = style(16, 24, Medium, LineBreak.Heading), titleMediumEmphasized = style(16, 24, Bold, LineBreak.Heading),
    titleSmall = style(14, 20, Medium), titleSmallEmphasized = style(14, 20, Bold),
    bodyLarge = style(16, 24, Normal, LineBreak.Paragraph), bodyLargeEmphasized = style(16, 24, Medium, LineBreak.Paragraph),
    bodyMedium = style(14, 20, Normal, LineBreak.Paragraph), bodyMediumEmphasized = style(14, 20, Medium, LineBreak.Paragraph),
    bodySmall = style(12, 16, Normal), bodySmallEmphasized = style(12, 16, Medium),
    labelLarge = style(14, 20, Medium), labelLargeEmphasized = style(14, 20, SemiBold),
    labelMedium = style(12, 16, Medium), labelMediumEmphasized = style(12, 16, SemiBold),
    labelSmall = style(11, 16, Medium), labelSmallEmphasized = style(11, 16, SemiBold),
)

@Composable
fun Look(content: @Composable () -> Unit) {
    val night = isSystemInDarkTheme()
    MaterialExpressiveTheme(if (night) dark else light, MotionScheme.expressive(), typography = type) {
        CompositionLocalProvider(
            LocalExtra provides if (night) darkExtra else lightExtra,
            LocalContentColor provides MaterialTheme.colorScheme.onSurface,
            LocalFull provides DateFormat.is24HourFormat(LocalContext.current),
            LocalIndication provides Press,
            LocalRippleConfiguration provides RippleConfiguration(rippleAlpha = RippleAlpha(0.16f, 0.10f, 0.08f, 0.12f)),
            content = content,
        )
    }
}

/** How a category looks: its icon, its soft colour, and the strong colour of a line or an icon without a fill. */
class Kind(val icon: Int, val tint: Tint, val ink: Color = tint.on)

@Composable
@ReadOnlyComposable
fun kind(category: String): Kind = MaterialTheme.extra.run {
    when (category) {
        "Coding" -> Kind(R.drawable.ic_code, peach, MaterialTheme.colorScheme.primary)
        "Work" -> Kind(R.drawable.ic_work, peach)
        "Design" -> Kind(R.drawable.ic_palette, plum)
        "Writing" -> Kind(R.drawable.ic_edit_note, plum)
        "Research" -> Kind(R.drawable.ic_travel_explore, sage)
        "Learning" -> Kind(R.drawable.ic_school, sage)
        "Communication" -> Kind(R.drawable.ic_forum, teal)
        "Planning" -> Kind(R.drawable.ic_checklist, teal)
        "Leisure" -> Kind(R.drawable.ic_sports_esports, amber)
        "Journal" -> Kind(R.drawable.ic_menu_book, amber)
        "Idle" -> Kind(R.drawable.ic_bedtime, stone)
        else -> Kind(R.drawable.ic_inventory_2, stone)
    }
}

/** A project looks the same everywhere. */
@Composable
@ReadOnlyComposable
fun look(project: Project): Kind = MaterialTheme.extra.run {
    val tint = hues[project.color % COLORS]
    Kind(ICONS[project.icon] ?: kind(project.category).icon, tint, tint.line)
}

/** A piece of work looks like its project, and grey without one. */
@Composable
@ReadOnlyComposable
fun look(piece: Piece): Kind = piece.project?.let { look(it) } ?: Kind(kind(piece.category).icon, MaterialTheme.extra.stone)

/** The shapes that a project can have. */
val shapes by lazy { MaterialShapes.run { listOf(Cookie9Sided, Clover8Leaf, Cookie6Sided, Sunny, Cookie12Sided, Clover4Leaf, Cookie7Sided, SoftBurst, Flower) } }

@Composable
fun shape(project: Project?): Shape = if (project == null) CircleShape else shapes[project.number % shapes.size].toShape()

/** An AI that a conversation was with. */
class Ai(val name: String, val logo: Int, val color: Color)

/** The AIs of a conversation, and none for anything else. An app that runs several AIs says which ones ran; the others are called like their AI. */
@Composable
@ReadOnlyComposable
fun ais(entry: Entry): List<Ai> {
    val plain = MaterialTheme.colorScheme.onSurface
    return entry.ai.ifEmpty { entry.source.takeIf { it in listOf("Codex", "Claude", "T3 Code") } ?: return emptyList() }.split(",").map {
        when (it) {
            "codex", "Codex" -> Ai("Codex", R.drawable.ic_openai, plain)
            "claudeAgent", "Claude" -> Ai("Claude", R.drawable.ic_claude, Color(0xFFD97757))
            "antigravity" -> Ai("Antigravity", R.drawable.ic_gemini, Color(0xFF4285F4))
            "opencode" -> Ai("OpenCode", R.drawable.ic_terminal, plain)
            else -> Ai(it.replaceFirstChar(Char::uppercase), R.drawable.ic_terminal, plain)
        }
    }
}

/** Reads from the store away from the screen's thread, and again whenever something changed. Null until the first answer, and the last answer until the next one. */
@Composable
fun <T> Store.read(vararg keys: Any?, read: Store.() -> T): T? {
    val version by version.collectAsState()
    val value = remember { mutableStateOf<T?>(null) }
    LaunchedEffect(version, *keys) { value.value = withContext(Dispatchers.IO) { read() } }
    return value.value
}

/** The time in seconds, once a minute. */
@Composable
fun clock(): Long = produceState(now()) { while (true) { delay(60_000 - System.currentTimeMillis() % 60_000); value = now() } }.value

/** Work after midnight belongs to the evening before, so a day starts at four in the morning. */
fun dayOf(time: Long): LocalDate = Instant.ofEpochSecond(time).atZone(ZoneId.systemDefault()).minusHours(4).toLocalDate()
fun LocalDate.begin(): Long = atTime(4, 0).atZone(ZoneId.systemDefault()).toEpochSecond()

private fun words(pattern: String) = DateTimeFormatter.ofPattern(pattern, Locale.ENGLISH)
private val long = words("EEEE d MMMM")
private val weekday = words("EEEE")
private val named = words("MMMM")

// The parts of a short date stay on one line.
private val short = words("EEE\u00A0d\u00A0MMM")
private val dated = words("d\u00A0MMMM")
private val brief = words("d\u00A0MMM")
private val slim = words("EEE\u00A0d")

fun LocalDate.title(): String = format(long)
fun LocalDate.weekday(): String = format(weekday)
fun LocalDate.dated(): String = format(dated)
fun LocalDate.brief(): String = format(brief)

/** "Wed 16" */
fun LocalDate.slim(): String = format(slim)
fun YearMonth.name(): String = format(named)

private val hours24 = words("HH:mm")
private val hours12 = words("h:mm")
private val half = words("a")

/** "2:40 PM", "2:40 – 3:05 PM", "11:30 AM – 12:10 PM" or "14:40 – 15:05". */
@Composable
fun span(start: Long, end: Long = start): String {
    val (from, to) = listOf(start, end).map { Instant.ofEpochSecond(it).atZone(ZoneId.systemDefault()) }
    val full = LocalFull.current
    val (a, b) = from.format(half) to to.format(half)
    if (from.format(hours24) == to.format(hours24)) return if (full) from.format(hours24) else "${from.format(hours12)} $a"
    if (full) return "${from.format(hours24)} – ${to.format(hours24)}"
    return "${from.format(hours12)}${if (a == b) "" else " $a"} – ${to.format(hours12)} $b"
}

/** "Yesterday, " or "Thu 18 Dec, " in front of a time that is not from today. */
fun LocalDate.before(today: LocalDate): String = when (this) {
    today -> ""
    today.minusDays(1) -> "Yesterday, "
    else -> "${format(short)}, "
}

/** "Today", "Yesterday" or "Thursday 18 December". */
fun LocalDate.near(today: LocalDate): String = when (this) {
    today -> "Today"
    today.minusDays(1) -> "Yesterday"
    else -> title()
}

/** "12 min ago", "3 hours ago", "on Sunday" or "on Thu 3 Dec". */
fun ago(time: Long, now: Long): String {
    val minutes = (now - time) / 60
    return when {
        minutes < 1 -> "just now"
        minutes < 60 -> "$minutes min ago"
        minutes < 120 -> "1 hour ago"
        minutes < 24 * 60 -> "${minutes / 60} hours ago"
        minutes < 6 * 24 * 60 -> "on ${dayOf(time).weekday()}"
        else -> "on ${dayOf(time).format(short)}"
    }
}

/** "12 min", "2 h" or "2 h 05". */
fun duration(seconds: Long): String {
    val minutes = ((seconds + 30) / 60).coerceAtLeast(1)
    return if (minutes < 60) "$minutes\u00A0min" else if (minutes % 60 == 0L) "${minutes / 60}\u00A0h" else "${minutes / 60}\u00A0h\u00A0${"${minutes % 60}".padStart(2, '0')}"
}

/** Time that was spent on several entries at once counts only once. */
fun spent(entries: List<Entry>): Long {
    var until = 0L
    return entries.sortedBy { it.start }.sumOf { e -> (e.end - maxOf(e.start, until)).coerceAtLeast(0).also { until = maxOf(until, e.end) } }
}

/** How far down something of this [size] is in the middle of the first line of a text. */
@Composable
fun beside(style: TextStyle, size: Dp): Dp = with(LocalDensity.current) { (style.lineHeight.toDp() - size) / 2 }

/** Text in a place that can't grow gets 1.3 times as large at most. */
@Composable
fun Snug(content: @Composable () -> Unit) {
    val now = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(now.density, now.fontScale.coerceAtMost(1.3f)), content)
}
