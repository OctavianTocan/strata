package strata

import android.animation.ValueAnimator
import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.graphics.Shader
import androidx.compose.animation.*
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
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
import androidx.compose.ui.draw.drawWithCache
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
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onPlaced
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

/** Springs from the size of one state of a thing to the size of the next, while the two fade over. */
@Composable
fun <T> Grow(now: T, modifier: Modifier = Modifier, key: (T) -> Any? = { it }, content: @Composable (T) -> Unit) {
    val motion = MaterialTheme.motionScheme
    AnimatedContent(
        now, modifier, { fadeIn(motion.defaultEffectsSpec()) togetherWith fadeOut(motion.fastEffectsSpec()) using SizeTransform(clip = false) { _, _ -> motion.defaultSpatialSpec() } },
        Alignment.TopStart, "grow", key,
    ) { content(it) }
}

/** A tap on a filled shape. While the finger is down its corners tighten and it turns [deep]. The same shows where the keyboard is, and while it is [held]. */
@Composable
fun Modifier.pressable(round: Dp, tight: Dp, fill: Color, deep: Color, rim: Boolean = false, on: Boolean = true, held: Boolean = false, label: String? = null, act: () -> Unit): Modifier {
    val touch = remember { MutableInteractionSource() }
    val pressed by touch.collectIsPressedAsState()
    val focused by touch.collectIsFocusedAsState()
    val down = pressed || focused || held
    val motion = MaterialTheme.motionScheme
    val corner by animateDpAsState(if (down && ValueAnimator.areAnimatorsEnabled()) tight else round, motion.fastSpatialSpec(), "corner")
    val back by animateColorAsState(if (down) deep else fill, motion.fastEffectsSpec(), "fill")
    val shape = RoundedCornerShape(corner.coerceAtLeast(0.dp))
    return clip(shape).background(back).then(if (rim) Modifier.border(1.dp, MaterialTheme.extra.rim, shape) else Modifier).clickable(touch, null, on, label, Role.Button, onClick = act)
}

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
class Under(val layer: GraphicsLayer, val moves: () -> Int) {
    var page: LayoutCoordinates? = null

    /** How far each open drawer is up, from 0 to 1. */
    val drawers = mutableStateListOf<() -> Float>()
    val up get() = drawers.maxOfOrNull { it() } ?: 0f
}
val LocalUnder = staticCompositionLocalOf<Under> { error("nothing is recorded") }

fun Modifier.recorded(under: Under) = onPlaced { under.page = it }.drawWithContent {
    under.layer.record { this@drawWithContent.drawContent() }
    drawLayer(under.layer)
}

/** Bends what is below near the edge, a little more for red than for blue, and catches some light there. */
private const val LENS = """
uniform shader under;
uniform float2 area;
uniform float corner;
uniform float depth;

float outside(float2 p) {
    float2 q = abs(p - area / 2) - area / 2 + corner;
    return length(max(q, 0)) + min(max(q.x, q.y), 0) - corner;
}

half4 main(float2 p) {
    float near = clamp(1 + outside(p) / depth, 0, 1);
    if (near == 0) return under.eval(p);
    float2 way = float2(outside(p + float2(1, 0)) - outside(p - float2(1, 0)), outside(p + float2(0, 1)) - outside(p - float2(0, 1)));
    way /= max(length(way), 0.001);
    float2 bend = way * near * near * depth * 1.6;
    half4 seen = under.eval(p - bend);
    seen.r = under.eval(p - bend * 1.12).r;
    seen.b = under.eval(p - bend * 0.88).b;
    seen.rgb = min(seen.rgb + half(near * near * abs(dot(way, float2(0.7, 0.7))) * 0.10), half3(1));
    return seen;
}
"""

/** Real glass: the screen below shines through softly, under a [tint]. [dim] darkens it first, like the shade behind a drawer. Glass with a [depth] bends what is below at its edge. */
@Composable
fun Modifier.glass(shape: RoundedCornerShape, tint: Color, blur: Dp, shadow: Shadow, dim: Color = Color.Transparent, depth: Dp = 0.dp): Modifier {
    val under = LocalUnder.current
    val lens = remember { RuntimeShader(LENS) }
    var place by remember { mutableStateOf(Offset.Zero) }
    return dropShadow(shape, shadow).clip(shape).onGloballyPositioned { here -> under.page?.takeIf { it.isAttached }?.let { place = it.localPositionOf(here) } }.drawWithCache {
        val soft = obtainGraphicsLayer()
        val blurred = RenderEffect.createBlurEffect(blur.toPx(), blur.toPx(), Shader.TileMode.CLAMP)
        soft.renderEffect = (if (depth == 0.dp) blurred else {
            lens.setFloatUniform("area", size.width, size.height)
            lens.setFloatUniform("corner", shape.topStart.toPx(size, this))
            lens.setFloatUniform("depth", depth.toPx())
            RenderEffect.createChainEffect(RenderEffect.createRuntimeShaderEffect(lens, "under"), blurred)
        }).asComposeRenderEffect()
        onDrawBehind {
            under.moves()
            soft.record { translate(-place.x, -place.y) { drawLayer(under.layer) } }
            drawLayer(soft)
            drawRect(dim)
            drawRect(tint)
        }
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
