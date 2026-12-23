package strata

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.util.lerp
import kotlin.math.abs
import kotlin.math.pow
import kotlin.math.roundToInt

/** Somewhere the dock leads to. Once its [list] has been scrolled, it leads [back] to where that starts. */
class Spot(val name: String, val back: String, val icon: Int, val filled: Int, val list: LazyListState)

/** Whether the person reads on: from when they scroll further into a list until they scroll back. */
class Reading(private val far: Float) : NestedScrollConnection {
    var on by mutableStateOf(false)
    private var run = 0f

    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
        run = if (consumed.y * run < 0) consumed.y else run + consumed.y
        if (abs(run) > far) on = run < 0
        return Offset.Zero
    }
}

private val EDGE = 16.dp
private val ICON = 22.dp

/**
 * Leads through the app. One pill lies below the names and goes with the pages, also while a finger moves them.
 * It is small and [calm] while the person reads on, and shows only icons then. Every size in it follows the same few movements, so nothing jumps.
 * While a page lies [over] the places, the open one shows its own name and not the way back to its beginning.
 */
@Composable
fun Dock(places: List<Spot>, open: Int, along: () -> Float, calm: () -> Boolean, over: Boolean, modifier: Modifier, go: (Int) -> Unit) = Snug {
    val colors = MaterialTheme.colorScheme
    val extra = MaterialTheme.extra
    val density = LocalDensity.current
    val small = calm()
    val f = animateFloatAsState(if (small) 1f else 0f, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "small")
    // Every place shows its name if there is room for all of them, and otherwise only the open one.
    val style = MaterialTheme.typography.labelLargeEmphasized
    val measure = rememberTextMeasurer()
    val names = remember(places, style, density) { places.sumOf { measure.measure(it.name, style).size.width } }
    val room = with(density) { (LocalWindowInfo.current.containerSize.width.toDp() - EDGE * 2 - 12.dp - names.toDp()) / places.size - ICON }
    val all = room >= 30.dp
    val pad = if (all) ((room - 10.dp) / 2).coerceAtMost(18.dp) else 16.dp
    Layout({
        Box(Modifier.background(colors.primaryContainer, CircleShape))
        places.forEachIndexed { i, place ->
            val near = { 1f - abs(along() - i).coerceAtMost(1f) }
            Tab(place, open == i, small, over, near, { (1f - f.value).coerceAtLeast(0f) * if (all) 1f else near() }, pad) { go(i) }
        }
    }, modifier.padding(horizontal = EDGE).glass(RoundedCornerShape(30.dp), extra.dock, 12.dp, Shadow(18.dp, extra.lift, offset = DpOffset(0.dp, 6.dp)), depth = 12.dp).selectableGroup()) { parts, _ ->
        val rim = lerp(6.dp, 4.dp, f.value).roundToPx()
        val high = lerp(48.dp, 44.dp, f.value).roundToPx()
        val tabs = parts.drop(1).map { it.measure(Constraints(minHeight = high, maxHeight = high)) }
        val ends = tabs.runningFold(rim) { x, tab -> x + tab.width }
        // Between two places the pill stretches: its front leaves first and its back follows.
        val at = along().coerceIn(0f, places.lastIndex.toFloat())
        val i = at.toInt().coerceAtMost(places.lastIndex - 1)
        val left = lerp(ends[i], ends[i + 1], (at - i).pow(1.6f))
        val right = lerp(ends[i + 1], ends[i + 2], 1f - (1f + i - at).pow(1.6f))
        val pill = parts[0].measure(Constraints.fixed(right - left, high))
        layout(ends.last() + rim, high + 2 * rim) {
            pill.place(left, rim)
            tabs.forEachIndexed { n, tab -> tab.place(ends[n], rim) }
        }
    }
}

/** Leads to a [place]: [near] tells how much of the pill lies below it, and [share] how much of its name shows. */
@Composable
private fun Tab(place: Spot, on: Boolean, small: Boolean, over: Boolean, near: () -> Float, share: () -> Float, pad: Dp, go: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val motion = MaterialTheme.motionScheme
    val far by remember(place) { derivedStateOf { place.list.firstVisibleItemIndex > 1 } }
    val away = far && !over
    // Its name and its icon make room for the way back, which comes from below.
    val word = animateFloatAsState(if (on && away) 1f else 0f, motion.defaultSpatialSpec(), label = "word")
    val sign = animateFloatAsState(if (on && away && !small) 1f else 0f, motion.defaultSpatialSpec(), label = "sign")
    val touch = remember { MutableInteractionSource() }
    val press = animateFloatAsState(if (touch.touched()) 0.9f else 1f, motion.fastSpatialSpec(), label = "press")
    val style = MaterialTheme.typography.labelLargeEmphasized
    // Glass takes some of the contrast away.
    val quiet = lerp(colors.onSurfaceVariant, colors.onSurface, 0.5f)
    Layout({
        Box(Modifier.graphicsLayer { scaleX = press.value * (1f + 0.6f * near() * (1f - near())); scaleY = scaleX }) {
            Symbol(place.icon, size = ICON, tint = quiet, modifier = Modifier.graphicsLayer { alpha = (2f - 2f * near()).coerceAtMost(1f) })
            Symbol(place.filled, size = ICON, tint = colors.onPrimaryContainer, modifier = Modifier.leaves { sign.value }.graphicsLayer { alpha = near() })
            Symbol(R.drawable.ic_arrow_upward, size = ICON, tint = colors.onPrimaryContainer, modifier = Modifier.comes { sign.value }.graphicsLayer { alpha = near() })
        }
        Layout({
            val ink = { lerp(quiet, colors.onPrimaryContainer, near()) }
            BasicText(place.name, Modifier.leaves { word.value }, style, maxLines = 1, softWrap = false, color = ink)
            BasicText(place.back, Modifier.comes { word.value }, style, maxLines = 1, softWrap = false, color = ink)
        }, Modifier.graphicsLayer { scaleX = press.value; scaleY = scaleX; alpha = ((share() - 0.4f) / 0.6f).coerceIn(0f, 1f) }.clearAndSetSemantics {}) { texts, _ ->
            val (name, back) = texts.map { it.measure(Constraints()) }
            layout(lerp(name.width, back.width, word.value), name.height) { name.place(0, 0); back.place(0, 0) }
        }
    }, Modifier.clip(CircleShape).selectable(on, touch, LocalIndication.current, role = Role.Tab, onClick = go).semantics { contentDescription = place.name; if (on) onClick(place.back, null) }) { (icon, label), space ->
        val high = space.maxHeight
        val shown = share()
        val mark = icon.measure(Constraints())
        val text = label.measure(Constraints())
        val side = lerp((high - mark.width) / 2f, pad.toPx(), shown)
        val gap = (mark.width + 7.dp.toPx() * shown).roundToInt()
        // The name ends in round letters and the icon does not, so the side of the name gets a little more.
        layout((2 * side + gap + (text.width + 3.dp.toPx()) * shown).roundToInt(), high) {
            mark.place(side.roundToInt(), (high - mark.height) / 2)
            text.place(side.roundToInt() + gap, (high - text.height) / 2)
        }
    }
}

/** Goes up and out as far as [up], from 0 to 1. */
private fun Modifier.leaves(up: () -> Float) = graphicsLayer { translationY = -up() * size.height * 0.7f; alpha = (1f - 2f * up()).coerceIn(0f, 1f) }

/** Comes in from below as far as [up], from 0 to 1. */
private fun Modifier.comes(up: () -> Float) = graphicsLayer { translationY = (1f - up()) * size.height * 0.7f; alpha = (2f * up() - 1f).coerceIn(0f, 1f) }
