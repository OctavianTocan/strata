package strata

import androidx.compose.animation.*
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.dropShadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp

/** Starts fast and settles softly. Everything that moves here answers the person, so it is short and they can always act before it ends. */
fun <T> swift(millis: Int = 180) = tween<T>(millis, easing = CubicBezierEasing(0.22f, 1f, 0.36f, 1f))

/** Fades from one thing to the next in the same place. */
@Composable
fun <T> Swap(now: T, modifier: Modifier = Modifier, align: Alignment = Alignment.TopStart, content: @Composable (T) -> Unit) = AnimatedContent(
    now, modifier, { fadeIn(swift()) togetherWith fadeOut(swift()) using SizeTransform(clip = false) { _, _ -> swift() } }, align, "swap",
) { content(it) }

/** Unfolds what a tap asks for, and folds it away again. */
@Composable
fun Unfold(open: Boolean, content: @Composable () -> Unit) =
    AnimatedVisibility(open, enter = expandVertically(swift(260)) + fadeIn(swift(260)), exit = shrinkVertically(swift(220)) + fadeOut(swift(120))) { content() }

/** Fades a row in and out. Its place follows the rows above at once, or it would lie over a text that unfolds there. */
fun LazyItemScope.arriving() = Modifier.animateItem(swift(), null, swift())

/** White paper that lies on the panel. */
@Composable
fun Modifier.card(shape: Shape = RoundedCornerShape(20.dp)): Modifier {
    val extra = MaterialTheme.extra
    return dropShadow(shape, Shadow(26.dp, extra.lift, (-4).dp, DpOffset(0.dp, 12.dp))).dropShadow(shape, Shadow(5.dp, extra.near, offset = DpOffset(0.dp, 2.dp)))
        .clip(shape).background(extra.card).border(1.dp, extra.hairline, shape)
}

/** The picture of the open screen. What floats above it shows it again, out of focus, whenever [moves] changes. */
class Under(val layer: GraphicsLayer, val moves: () -> Int)
val LocalUnder = staticCompositionLocalOf<Under> { error("nothing is recorded") }

fun Modifier.recorded(under: GraphicsLayer) = drawWithContent {
    under.record { this@drawWithContent.drawContent() }
    drawLayer(under)
}

/** Real glass: the screen below shines through softly, under a [tint]. [dim] darkens it first, like the shade behind a drawer. */
@Composable
fun Modifier.glass(shape: Shape, tint: Color, blur: Dp, shadow: Shadow, dim: Color = Color.Transparent): Modifier {
    val under = LocalUnder.current
    val soft = rememberGraphicsLayer()
    var place by remember { mutableStateOf(Offset.Zero) }
    return dropShadow(shape, shadow).clip(shape).onGloballyPositioned { place = it.positionInRoot() }.drawBehind {
        under.moves()
        val radius = blur.toPx()
        soft.renderEffect = BlurEffect(radius, radius, TileMode.Clamp)
        soft.record { translate(-place.x, -place.y) { drawLayer(under.layer) } }
        drawLayer(soft)
        drawRect(dim)
        drawRect(tint)
    }.border(1.dp, MaterialTheme.extra.rim, shape)
}

/** Acts only after the finger rested on it for a moment, which fills it. Lifting the finger earlier empties it again. */
@Composable
fun Hold(text: String, holding: String, icon: Int, act: () -> Unit) {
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
    val colors = MaterialTheme.colorScheme
    val back by animateColorAsState(if (held) colors.error else colors.errorContainer, swift(), label = "hold")
    val on by animateColorAsState(if (held) colors.onError else colors.error, swift(), label = "hold")
    Box(Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(CircleShape).background(back)
        .drawBehind { drawRect(on.copy(alpha = 0.22f), size = Size(size.width * full, size.height)) }
        .pointerInput(Unit) { detectTapGestures(onPress = { held = true; tryAwaitRelease(); held = false }) }
        .semantics(mergeDescendants = true) { role = Role.Button; onClick { done(); true } }, Alignment.Center) {
        Swap(if (held) holding else text, align = Alignment.Center) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Symbol(icon, size = 18.dp, tint = on)
                Text(it, color = on, style = MaterialTheme.typography.labelLargeEmphasized)
            }
        }
    }
}
