package strata

import androidx.compose.animation.*
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.*
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import kotlin.math.roundToInt

/** Starts fast and settles softly. Everything that moves here answers the person, so it is short and they can always act before it ends. */
fun <T> swift(millis: Int = 180) = tween<T>(millis, easing = CubicBezierEasing(0.22f, 1f, 0.36f, 1f))

/** Fades from one thing to the next in the same place. */
@Composable
fun <T> Swap(now: T, modifier: Modifier = Modifier, content: @Composable (T) -> Unit) = AnimatedContent(
    now, modifier, { fadeIn(swift()) togetherWith fadeOut(swift()) using SizeTransform(clip = false) { _, _ -> swift() } }, label = "swap",
) { content(it) }

/** Fades a row in and out. Its place follows the rows above at once, or it would lie over a text that unfolds there. */
fun LazyItemScope.arriving() = Modifier.animateItem(swift(), null, swift())

/** Lets a list slip under what is above it. The edge is sharp again at the top of the list. */
@Composable
fun EdgeFade(list: LazyListState) {
    val color = MaterialTheme.colorScheme.background
    Box(Modifier.fillMaxWidth().height(20.dp).graphicsLayer {
        alpha = if (list.firstVisibleItemIndex > 0) 1f else (list.firstVisibleItemScrollOffset / size.height).coerceIn(0f, 1f)
    }.background(Brush.verticalGradient(listOf(color, color.copy(alpha = 0f)))))
}

/** Shows two lines and unfolds the rest. The end of the last line fades while there is more. */
@Composable
fun Prose(text: String, open: Boolean, modifier: Modifier = Modifier, more: (Boolean) -> Unit) {
    val shown by animateFloatAsState(if (open) 1f else 0f, swift(260), label = "prose")
    var lines by remember { mutableStateOf<TextLayoutResult?>(null) }
    Text(text, modifier.clipToBounds()
        .graphicsLayer { compositingStrategy = if ((lines?.lineCount ?: 0) > 2 && shown < 1f) CompositingStrategy.Offscreen else CompositingStrategy.Auto }
        .drawWithContent {
            drawContent()
            val laid = lines ?: return@drawWithContent
            if (laid.lineCount <= 2 || shown == 1f) return@drawWithContent
            val line = laid.getLineBottom(1) - laid.getLineTop(1)
            drawRect(
                Brush.horizontalGradient(0.6f to Color.Black, 1f to Color.Black.copy(alpha = shown)),
                Offset(0f, size.height - line), Size(size.width, line), blendMode = BlendMode.DstIn,
            )
        }
        .layout { text, limits ->
            val placed = text.measure(limits.copy(minHeight = 0))
            val short = lines?.let { if (it.lineCount > 2) it.getLineBottom(1) else null } ?: placed.height.toFloat()
            layout(placed.width, lerp(short, placed.height.toFloat(), shown).roundToInt()) { placed.place(0, 0) }
        },
        MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge,
        onTextLayout = { lines = it; more(it.lineCount > 2) },
    )
}

/** Acts only after the finger rested on it for a moment, which fills it. Lifting the finger earlier empties it again. */
@Composable
fun Hold(text: String, act: () -> Unit) {
    var held by remember { mutableStateOf(false) }
    var full by remember { mutableFloatStateOf(0f) }
    val done by rememberUpdatedState(act)
    val haptics = LocalHapticFeedback.current
    LaunchedEffect(held) {
        // This counts real time, because a phone that skips animations must still wait.
        var last = withFrameNanos { it }
        while (if (held) full < 1f else full > 0f) {
            val now = withFrameNanos { it }
            full = (full + (now - last) / if (held) 1.3e9f else -0.25e9f).coerceIn(0f, 1f)
            last = now
        }
        if (held) {
            haptics.performHapticFeedback(HapticFeedbackType.Confirm)
            done()
        }
    }
    val color = MaterialTheme.colorScheme.error
    Box(Modifier.heightIn(min = 48.dp).clip(CircleShape).background(MaterialTheme.colorScheme.surfaceContainerHigh)
        .drawBehind { drawRect(color.copy(alpha = 0.24f), size = Size(size.width * full, size.height)) }
        .pointerInput(Unit) { detectTapGestures(onPress = { held = true; tryAwaitRelease(); held = false }) }
        .semantics(mergeDescendants = true) { role = Role.Button; onClick { done(); true } }
        .padding(horizontal = 18.dp), Alignment.Center) { Text(text, color = color, style = MaterialTheme.typography.labelLarge) }
}
