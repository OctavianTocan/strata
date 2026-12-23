package strata

import android.animation.ValueAnimator
import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.graphics.Shader
import androidx.compose.animation.*
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.updateTransition
import androidx.compose.foundation.IndicationNodeFactory
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.layout.LazyLayoutCacheWindow
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.PagerState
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
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.node.CompositionLocalConsumerModifierNode
import androidx.compose.ui.node.DelegatableNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.currentValueOf
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlin.math.sqrt
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.launch

/** Starts fast and settles softly. Everything that moves here answers the person, so it is short and they can always act before it ends. */
fun <T> swift(millis: Int = 250) = tween<T>(millis, easing = CubicBezierEasing(0.22f, 1f, 0.36f, 1f))

/**
 * One thing makes room for the next in the same place. The first is nearly gone before the second comes, so two texts never lie over each other.
 * Things with an [order] roll by like in a list that goes back in time: the earlier one comes from below, and the later one from above.
 */
@Composable
fun <T> Swap(now: T, modifier: Modifier = Modifier, align: Alignment = Alignment.TopStart, order: Int = 0, content: @Composable (T) -> Unit) = AnimatedContent(
    now to order, modifier, {
        val way = initialState.second.compareTo(targetState.second)
        val roll = spring(0.8f, 500f, IntOffset.VisibilityThreshold)
        (fadeIn(tween(180, 70)) + slideInVertically(roll) { way * it / 2 }) togetherWith (fadeOut(tween(80)) + slideOutVertically(roll) { -way * it / 2 }) using SizeTransform(clip = false) { _, _ -> swift() }
    }, align, "swap", { it.first },
) { content(it.first) }

/** Where the pages stand, so 0.5 is halfway from the first to the second. */
val PagerState.place get() = currentPage + currentPageOffsetFraction

/** Comes to rest without a bounce, and takes over the speed of the finger. */
private val rest = spring(1f, 380f, 0.5f)

/** Moves to a page as if a finger had pushed it there. */
suspend fun PagerState.glide(page: Int) = animateScrollToPage(page, animationSpec = rest)

/** A short pull is enough to turn the page. */
@Composable
fun PagerState.fling() = PagerDefaults.flingBehavior(this, snapAnimationSpec = rest, snapPositionalThreshold = 0.15f)

/** A small tick each time something else is [here]. */
@Composable
fun Ticks(here: () -> Any) {
    val haptics = LocalHapticFeedback.current
    LaunchedEffect(Unit) { snapshotFlow(here).drop(1).collect { haptics.performHapticFeedback(HapticFeedbackType.SegmentTick) } }
}

/** Tells when a finger or the keyboard comes onto something, and when it is gone again. */
private fun InteractionSource.touches() = flow {
    val on = mutableSetOf<Interaction>()
    interactions.collect {
        when (it) {
            is PressInteraction.Press, is FocusInteraction.Focus -> on += it
            is PressInteraction.Release -> on -= it.press
            is PressInteraction.Cancel -> on -= it.press
            is FocusInteraction.Unfocus -> on -= it.focus
        }
        emit(on.isNotEmpty())
    }
}

/** Whether something is touched. A quick tap lasts long enough to be seen. */
@Composable
fun InteractionSource.touched(): Boolean {
    var on by remember { mutableStateOf(false) }
    LaunchedEffect(this) { touches().collect { if (!it) delay(100); on = it } }
    return on
}

/** What to fade from where nothing is filled: the [tint] itself, clear. Compose's own transparent is clear black, so whatever starts from it flashes dark. */
fun Color.orClear(tint: Color) = if (alpha > 0f) this else tint.copy(alpha = 0f)

/** What a tap looks like wherever nothing else answers it: a quiet tint over the whole shape. It shows in full even when the finger is gone at once. */
object Press : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode = PressNode(interactionSource)
    override fun hashCode() = 0
    override fun equals(other: Any?) = other === this
}

private class PressNode(private val touch: InteractionSource) : Modifier.Node(), DrawModifierNode, CompositionLocalConsumerModifierNode {
    private val ink = Animatable(0f)
    override fun onAttach() {
        coroutineScope.launch {
            var going: Job? = null
            touch.touches().collect {
                val last = going
                going = if (it) { last?.cancel(); launch { ink.animateTo(1f, tween(80)) } }
                else launch { last?.join(); ink.animateTo(0f, swift()) }
            }
        }
    }
    override fun ContentDrawScope.draw() {
        drawContent()
        // The larger the surface, the lighter, so a whole panel never turns grey.
        if (ink.value > 0f) drawRect(currentValueOf(LocalContentColor), alpha = 0.1f * ink.value * sqrt(64.dp.toPx() / size.height).coerceAtMost(1f))
    }
}

/**
 * Springs from the size of one state of a thing to the size of the next, while the two fade over.
 * AnimatedContent tells a list the last size at once when things can travel between pages, and then the rows below jump ahead. Here each state has a share of the size.
 */
@Composable
fun <T> Grow(now: T, modifier: Modifier = Modifier, id: (T) -> Any? = { it }, content: @Composable (T) -> Unit) {
    val motion = MaterialTheme.motionScheme
    val shift = updateTransition(id(now), "grow")
    val all = remember { LinkedHashMap<Any?, T>() }
    all[id(now)] = now
    if (shift.currentState == shift.targetState) all.keys.retainAll { it == shift.targetState }
    Layout({
        for ((one, state) in all) key(one) {
            // Exact to less than a pixel, also for something as tall as the screen.
            val share = shift.animateFloat({ (motion.defaultSpatialSpec<Float>() as SpringSpec).run { spring(dampingRatio, stiffness, 0.0005f) } }, "share") { if (it == one) 1f else 0f }
            val clear = shift.animateFloat({ if (targetState == one) motion.defaultEffectsSpec() else motion.fastEffectsSpec() }, "clear") { if (it == one) 1f else 0f }
            Box(Modifier.layoutId(share).graphicsLayer { alpha = clear.value }, propagateMinConstraints = true) { content(state) }
        }
    }, modifier.drawWithContent {
        // While it moves its lower edge uncovers it, so it never lies over the rows below.
        if (shift.currentState == shift.targetState) drawContent() else clipRect(-size.width, -size.height, 2 * size.width) { this@drawWithContent.drawContent() }
    }) { parts, space ->
        val each = parts.map { it.measure(space.copy(minHeight = 0)) }
        val tall = each.indices.sumOf { each[it].height * ((parts[it].layoutId as State<*>).value as Float).toDouble() }
        layout(each.maxOf { it.width }, tall.roundToInt().coerceAtLeast(0)) { for (one in each) one.place(0, 0) }
    }
}

/** A tap on a filled shape. While the finger is down its corners tighten and it turns [deep]. The same shows where the keyboard is, and while it is [held]. */
@Composable
fun Modifier.pressable(round: Dp, tight: Dp, fill: Color, deep: Color, rim: Boolean = false, on: Boolean = true, held: Boolean = false, label: String? = null, act: () -> Unit): Modifier {
    val touch = remember { MutableInteractionSource() }
    val down = touch.touched() || held
    val motion = MaterialTheme.motionScheme
    val corner by animateDpAsState(if (down && ValueAnimator.areAnimatorsEnabled()) tight else round, motion.fastSpatialSpec(), "corner")
    val back by animateColorAsState(if (down) deep else fill.orClear(deep), motion.fastEffectsSpec(), "fill")
    val shape = RoundedCornerShape(corner.coerceAtLeast(0.dp))
    return clip(shape).background(back).then(if (rim) Modifier.border(1.dp, MaterialTheme.extra.rim, shape) else Modifier).clickable(touch, null, on, label, Role.Button, onClick = act)
}

/** Lists put their rows together a whole screen ahead, also before they move, so that a quick swipe never has to wait for one. */
val Ahead = LazyLayoutCacheWindow(aheadFraction = 1f, behindFraction = 0.5f, isNonScrollCachingEnabled = true)

/** Fades a row in and out. Its place follows the rows above at once, or it would lie over a text that unfolds there. */
fun LazyItemScope.arriving() = Modifier.animateItem(swift(), null, swift())

/** The same for a list whose rows all keep their size, like one with groups that fold: here the rows below glide to their new places. The [ground] keeps them from showing a text they pass. */
fun LazyItemScope.gliding(ground: Color) = Modifier.animateItem(tween(200, 70), spring(1f, 380f, IntOffset.VisibilityThreshold), tween(90)).background(ground)

/** White paper that lies on the panel. */
@Composable
fun Modifier.card(shape: Shape = RoundedCornerShape(20.dp)): Modifier {
    val extra = MaterialTheme.extra
    return dropShadow(shape, Shadow(26.dp, extra.lift, (-4).dp, DpOffset(0.dp, 12.dp))).dropShadow(shape, Shadow(5.dp, extra.near, offset = DpOffset(0.dp, 2.dp)))
        .clip(shape).background(extra.card).border(1.dp, extra.hairline, shape)
}

/** The picture of the open screen. What floats above it shows it again, out of focus, whenever [moves] changes. */
class Under(val layer: GraphicsLayer, val moves: () -> Any) {
    var page: LayoutCoordinates? = null

    /** How often the picture was taken. */
    var taken = 0

    /** How far each open drawer is up, from 0 to 1. */
    val drawers = mutableStateListOf<() -> Float>()
    val up get() = drawers.maxOfOrNull { it() } ?: 0f
}
val LocalUnder = staticCompositionLocalOf<Under> { error("nothing is recorded") }

fun Modifier.recorded(under: Under) = onPlaced { under.page = it }.drawWithContent {
    under.layer.record { this@drawWithContent.drawContent() }
    under.taken++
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

/** How many times smaller a picture is that is far out of focus. Nothing in it has details any more, so nobody can tell. */
private const val ROUGH = 8

/** A [shadow] for something that grows and shrinks. The graphics chip makes it soft in a small picture, where the usual way works it out again for every size. */
@Composable
private fun Modifier.shade(shape: RoundedCornerShape, shadow: Shadow): Modifier {
    val soft = rememberGraphicsLayer()
    return drawWithCache {
        val far = shadow.radius.toPx() * 2
        val whole = size
        val corner = CornerRadius(shape.topStart.toPx(size, this))
        soft.renderEffect = BlurEffect(shadow.radius.toPx() / ROUGH, shadow.radius.toPx() / ROUGH, TileMode.Decal)
        soft.record(size = IntSize(((size.width + far * 2) / ROUGH).toInt() + 1, ((size.height + far * 2) / ROUGH).toInt() + 1)) {
            scale(1f / ROUGH, Offset.Zero) { drawRoundRect(shadow.color, Offset(far, far), whole, corner) }
        }
        onDrawBehind { translate(shadow.offset.x.toPx() - far, shadow.offset.y.toPx() - far) { scale(ROUGH.toFloat(), Offset.Zero) { drawLayer(soft) } } }
    }
}

/** Real glass: the screen below shines through softly, under a [tint]. [dim] darkens it first, like the shade behind a drawer. Glass with a [depth] bends what is below at its edge. */
@Composable
fun Modifier.glass(shape: RoundedCornerShape, tint: Color, blur: Dp, shadow: Shadow? = null, dim: Color = Color.Transparent, depth: Dp = 0.dp): Modifier {
    val under = LocalUnder.current
    val lens = remember { RuntimeShader(LENS) }
    val soft = rememberGraphicsLayer()
    val seen = remember { arrayOf<Any?>(null) }
    var place by remember { mutableStateOf(Offset.Zero) }
    val below = if (depth > 0.dp) Modifier.drawWithCache {
        lens.setFloatUniform("area", size.width, size.height)
        lens.setFloatUniform("corner", shape.topStart.toPx(size, this))
        lens.setFloatUniform("depth", depth.toPx())
        val blurred = RenderEffect.createBlurEffect(blur.toPx(), blur.toPx(), Shader.TileMode.CLAMP)
        soft.renderEffect = RenderEffect.createChainEffect(RenderEffect.createRuntimeShaderEffect(lens, "under"), blurred).asComposeRenderEffect()
        onDrawBehind {
            under.moves()
            soft.record { translate(-place.x, -place.y) { drawLayer(under.layer) } }
            drawLayer(soft)
        }
    } else Modifier.drawBehind {
        // The whole screen is put out of focus once, however the glass moves or grows over it.
        val now = under.moves() to under.taken
        if (now != seen[0]) {
            seen[0] = now
            soft.renderEffect = BlurEffect(blur.toPx() / ROUGH, blur.toPx() / ROUGH, TileMode.Clamp)
            soft.record(IntSize(under.layer.size.width / ROUGH + 1, under.layer.size.height / ROUGH + 1)) { scale(1f / ROUGH, Offset.Zero) { drawLayer(under.layer) } }
        }
        translate(-place.x, -place.y) { scale(ROUGH.toFloat(), Offset.Zero) { drawLayer(soft) } }
    }
    return (if (shadow == null) this else shade(shape, shadow)).clip(shape)
        .onGloballyPositioned { here -> under.page?.takeIf { it.isAttached }?.let { place = it.localPositionOf(here) } }
        .then(below).background(dim).background(tint).border(1.dp, MaterialTheme.extra.rim, shape)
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
