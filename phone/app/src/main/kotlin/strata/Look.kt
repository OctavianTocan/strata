package strata

import android.text.format.DateFormat
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

private val light = lightColorScheme(
    primary = Color(0xFF1F5C4D), onPrimary = Color.White,
    secondaryContainer = Color(0xFFDDE7E3), onSecondaryContainer = Color(0xFF123B31), secondary = Color(0xFF1F5C4D),
    background = Color(0xFFF4F5F4), onBackground = Color(0xFF161A18),
    surface = Color(0xFFF4F5F4), onSurface = Color(0xFF161A18), onSurfaceVariant = Color(0xFF58615D),
    surfaceContainer = Color.White, surfaceContainerLow = Color.White, surfaceContainerHigh = Color(0xFFE8EBE9),
    outlineVariant = Color(0xFFDCE0DE), error = Color(0xFF9C2F22),
)

private val dark = darkColorScheme(
    primary = Color(0xFF8CCFBB), onPrimary = Color(0xFF06231B),
    secondaryContainer = Color(0xFF29423A), onSecondaryContainer = Color(0xFFCDEBE0), secondary = Color(0xFF8CCFBB),
    background = Color(0xFF111312), onBackground = Color(0xFFECEFED),
    surface = Color(0xFF111312), onSurface = Color(0xFFECEFED), onSurfaceVariant = Color(0xFFA5AFAA),
    surfaceContainer = Color(0xFF1B1E1D), surfaceContainerLow = Color(0xFF1B1E1D), surfaceContainerHigh = Color(0xFF272B29),
    outlineVariant = Color(0xFF313634), error = Color(0xFFF0A598),
)

/** Four text sizes for the whole app. */
private val type = Typography(
    headlineMedium = TextStyle(fontSize = 28.sp, lineHeight = 34.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.4).sp, lineBreak = LineBreak.Heading),
    titleMedium = TextStyle(fontSize = 18.sp, lineHeight = 24.sp, fontWeight = FontWeight.SemiBold),
    bodyLarge = TextStyle(fontSize = 16.sp, lineHeight = 24.sp, lineBreak = LineBreak.Paragraph),
    bodyMedium = TextStyle(fontSize = 14.sp, lineHeight = 20.sp, fontFeatureSettings = "tnum"),
)
val Typography.name get() = bodyLarge.copy(fontWeight = FontWeight.Medium, lineHeight = 22.sp)

@Composable
fun Look(content: @Composable () -> Unit) = MaterialExpressiveTheme(
    colorScheme = if (isSystemInDarkTheme()) dark else light,
    motionScheme = MotionScheme.expressive(), typography = type, content = content,
)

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

private val long = DateTimeFormatter.ofPattern("EEEE d MMMM", Locale.ENGLISH)
private val short = DateTimeFormatter.ofPattern("EEE d MMM", Locale.ENGLISH)
fun LocalDate.title(): String = format(long)
fun LocalDate.brief(): String = format(short)

@Composable
fun hour(time: Long): String {
    val pattern = if (DateFormat.is24HourFormat(LocalContext.current)) "HH:mm" else "h:mm a"
    return Instant.ofEpochSecond(time).atZone(ZoneId.systemDefault()).format(DateTimeFormatter.ofPattern(pattern, Locale.ENGLISH))
}

/** "14:20", "Yesterday, 14:20" or "Thu 18 Dec, 14:20". */
@Composable
fun moment(time: Long): String {
    val today = dayOf(clock())
    return when (val day = dayOf(time)) {
        today -> hour(time)
        today.minusDays(1) -> "Yesterday, ${hour(time)}"
        else -> "${day.format(short)}, ${hour(time)}"
    }
}

fun duration(seconds: Long): String {
    val minutes = ((seconds + 30) / 60).coerceAtLeast(1)
    return when {
        minutes < 60 -> "$minutes min"
        minutes % 60 == 0L -> "${minutes / 60} h"
        else -> "${minutes / 60} h ${minutes % 60} min"
    }
}

/** Time that was spent on several entries at once counts only once. */
fun spent(entries: List<Entry>): Long {
    var until = 0L
    return entries.sortedBy { it.start }.sumOf { e -> (e.end - maxOf(e.start, until)).coerceAtLeast(0).also { until = maxOf(until, e.end) } }
}
