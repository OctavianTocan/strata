package strata

import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.layout.exclude
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.center
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toOffset
import androidx.compose.ui.util.lerp
import kotlin.concurrent.thread
import kotlin.math.PI
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.dropWhile
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A sheet of glass over the open screen. Always slides away, also when a button inside closes it. */
@Composable
fun Drawer(close: () -> Unit, gap: Dp, side: Dp, content: @Composable ColumnScope.(shut: () -> Unit) -> Unit) {
    val sheet = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded))
    val work = rememberCoroutineScope()
    val extra = MaterialTheme.extra
    val haptics = LocalHapticFeedback.current
    val shut: () -> Unit = { work.launch { sheet.hide(); close() } }
    val under = LocalUnder.current
    val full = LocalWindowInfo.current.containerSize.height.toFloat()
    var high by remember { mutableIntStateOf(0) }
    val up = remember(full) { { ((full - runCatching { sheet.requireOffset() }.getOrDefault(full)) / high.coerceAtLeast(1)).coerceIn(0f, 1f) } }
    LaunchedEffect(sheet) { sheet.show() }
    LaunchedEffect(sheet) {
        // One click when it lands. Then one tick each time a finger passes the point from which it closes or stays,
        // and nothing when it is already gone: then a button or the back key closed it.
        var landed = false
        snapshotFlow { if (sheet.isAnimationRunning) null else sheet.targetValue }.filterNotNull().distinctUntilChanged().dropWhile { it == SheetValue.Hidden }.collect {
            if (up() > 0f) haptics.performHapticFeedback(if (landed) HapticFeedbackType.GestureThresholdActivate else HapticFeedbackType.ContextClick)
            landed = true
        }
    }
    DisposableEffect(under, up) {
        under.drawers += up
        onDispose { under.drawers -= up }
    }
    Box(Modifier.fillMaxSize()) {
        Scrim("Close", onClick = shut, alpha = up, color = extra.scrim)
        BottomSheet(
            Modifier.align(Alignment.TopCenter), sheet, close, dragHandle = null, contentWindowInsets = { WindowInsets() },
            containerColor = Color.Transparent, contentColor = MaterialTheme.colorScheme.onSurface, tonalElevation = 0.dp, shadowElevation = 0.dp,
        ) {
            val glow = Shadow(26.dp, extra.lift, offset = DpOffset(0.dp, 10.dp))
            Column(Modifier.onSizeChanged { high = it.height }.statusBarsPadding().imePadding().padding(8.dp).fillMaxWidth().glass(RoundedCornerShape(31.dp), extra.sheet, 40.dp, glow, extra.scrim)) {
                Box(Modifier.padding(top = 12.dp, bottom = gap).align(Alignment.CenterHorizontally).size(32.dp, 4.dp).background(MaterialTheme.colorScheme.outline, CircleShape))
                val below = WindowInsets.navigationBars.exclude(WindowInsets.ime).asPaddingValues().calculateBottomPadding()
                Column(Modifier.verticalScroll(rememberScrollState()).padding(start = side, end = side, bottom = maxOf(28.dp, below + 8.dp)), Arrangement.spacedBy(gap)) {
                    content(shut)
                }
            }
        }
    }
}

/** A sheet of glass from the right, beside which the page stays in sight. A swipe to the right, a tap beside it and the back key send it away. */
@Composable
fun Side(close: () -> Unit, content: @Composable ColumnScope.(shut: () -> Unit) -> Unit) {
    val up = remember { Animatable(0f) }
    val work = rememberCoroutineScope()
    val extra = MaterialTheme.extra
    val haptics = LocalHapticFeedback.current
    val motion = MaterialTheme.motionScheme.defaultSpatialSpec<Float>()
    val shut: () -> Unit = { work.launch { up.animateTo(0f, swift()); close() } }
    val under = LocalUnder.current
    val seen = remember { { up.value.coerceIn(0f, 1f) } }
    DisposableEffect(under) {
        under.drawers += seen
        onDispose { under.drawers -= seen }
    }
    LaunchedEffect(Unit) {
        haptics.performHapticFeedback(HapticFeedbackType.ContextClick)
        up.animateTo(1f, motion)
    }
    PredictiveBackHandler { moves ->
        try {
            moves.collect { up.snapTo(1f - it.progress * 0.2f) }
            shut()
        } catch (stopped: CancellationException) {
            work.launch { up.animateTo(1f, motion) }
            throw stopped
        }
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        Scrim("Close", onClick = shut, alpha = seen, color = extra.scrim)
        val wide = minOf(maxWidth - 32.dp, 420.dp)
        val far = with(LocalDensity.current) { wide.toPx() }
        Column(
            Modifier.align(Alignment.CenterEnd).width(wide).fillMaxHeight().offset { IntOffset(((1f - up.value) * far).roundToInt(), 0) }.statusBarsPadding().imePadding().padding(8.dp)
                .draggable(rememberDraggableState { move -> work.launch { up.snapTo((up.value - move / far).coerceIn(0f, 1f)) } }, Orientation.Horizontal, onDragStopped = { speed ->
                    if (speed > 1000f || speed > -300f && up.value < 0.75f) shut() else up.animateTo(1f, motion)
                })
                .glass(RoundedCornerShape(31.dp), extra.sheet, 40.dp, Shadow(26.dp, extra.lift, offset = DpOffset(0.dp, 10.dp)), extra.scrim),
        ) {
            val below = WindowInsets.navigationBars.exclude(WindowInsets.ime).asPaddingValues().calculateBottomPadding()
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(start = 12.dp, top = 20.dp, end = 12.dp, bottom = maxOf(20.dp, below + 8.dp)), Arrangement.spacedBy(12.dp)) { content(shut) }
        }
    }
}

/** What the person wants the computers to keep in mind when they write. It is saved by itself. */
@Composable
private fun Words(app: App, hosts: List<Host>, wish: Wish?) {
    val text = rememberTextFieldState(wish?.text.orEmpty())
    val save = remember { { text.text.trim().toString().let { if (it != app.store.wish()?.text.orEmpty()) app.store.wish(it) } } }
    LaunchedEffect(Unit) { snapshotFlow { text.text.toString() }.drop(1).collectLatest { delay(1500); withContext(Dispatchers.IO) { save() } } }
    DisposableEffect(Unit) { onDispose { thread { save() } } }
    Column(Modifier.padding(horizontal = 8.dp)) {
        Text("Your own words", Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLargeEmphasized)
        Quiet("Strata keeps them in mind when it writes titles, descriptions and names.")
    }
    Field(text, "Write in the first person. No jargon. Say what I should do next.", lines = TextFieldLineLimits.MultiLine(4))
    val (new, old) = hosts.filter { it.wish?.text.orEmpty() != wish?.text.orEmpty() }.partition { it.listens }
    fun names(some: List<Host>) = some.joinToString(" and ") { it.name }
    if (new.isNotEmpty()) Quiet("${names(new)} will get them on the next connection.", Modifier.padding(horizontal = 8.dp))
    if (old.isNotEmpty()) Quiet("${names(old)} ${if (old.size == 1) "needs" else "need"} a newer Strata first.", Modifier.padding(horizontal = 8.dp))
}

/** What the person sets once: their own words for the AI, and the computers. */
@Composable
fun Sidebar(app: App, hosts: List<Host>, wish: Wish?, add: () -> Unit, close: () -> Unit) = Side(close) { shut ->
    val connected by app.link.connected.collectAsState()
    val refused by app.link.refused.collectAsState()
    val colors = MaterialTheme.colorScheme
    val extra = MaterialTheme.extra
    val time = clock()
    Words(app, hosts, wish)
    Text("Computers", Modifier.padding(start = 8.dp, top = 16.dp).semantics { heading() }, style = MaterialTheme.typography.titleLargeEmphasized)
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        var open by remember { mutableStateOf<String?>(null) }
        hosts.forEachIndexed { i, host ->
            key(host.id) {
                var gone by remember { mutableStateOf(false) }
                // Leaves time for second thoughts. Closing the drawer ends it.
                LaunchedEffect(gone) { if (gone) try { delay(5000) } finally { if (gone) thread { app.store.forget(host.id) } } }
                val here = host.id in connected
                val turn by animateFloatAsState(if (open == host.id) 180f else 0f, swift(260), label = "chevron")
                Column(Modifier.background(extra.card, part(i, hosts.size + 1, 20.dp))) {
                    Bar(i, hosts.size + 1, 20.dp, Color.Transparent, if (gone) null else ({ open = host.id.takeIf { it != open } }), "Show more", lead = {
                        (if (here) extra.peach else extra.stone).let { Badge(it) { Symbol(R.drawable.ic_laptop_mac, size = 20.dp, tint = it.on) } }
                    }, trail = {
                        Swap(gone, align = Alignment.CenterEnd) {
                            if (it) TextButton({ gone = false }) { Text("Undo", style = MaterialTheme.typography.labelLargeEmphasized) }
                            else Symbol(R.drawable.ic_keyboard_arrow_down, modifier = Modifier.rotate(turn), tint = colors.onSurfaceVariant)
                        }
                    }, more = {
                        Column {
                            Swap(when {
                                gone -> "Removed"
                                host.id in refused -> "No longer knows this phone"
                                here -> "Connected"
                                host.seen == 0L -> "Not connected yet"
                                else -> "Seen ${ago(host.seen, time)}"
                            }) { Text(it, color = if (it == "Connected") colors.primary else colors.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium) }
                            if (!gone) host.trouble.forEach { Text(it, color = colors.error, style = MaterialTheme.typography.bodyMedium) }
                        }
                    }) {
                        // A long name breaks after a hyphen, not inside a word.
                        Text(host.name.replace("-", "-\u200B"), style = MaterialTheme.typography.titleMediumEmphasized)
                    }
                    Grow(open == host.id && !gone, Modifier.fillMaxWidth()) {
                        if (it) Box(Modifier.padding(start = 14.dp, end = 14.dp, bottom = 14.dp)) { Hold("Hold to remove", "Keep holding to remove", R.drawable.ic_delete) { gone = true } }
                    }
                }
            }
        }
        Bar(hosts.size, hosts.size + 1, 20.dp, extra.card, { add(); shut() }, lead = {
            Badge(Tint(colors.primaryContainer, colors.onPrimaryContainer)) { Symbol(R.drawable.ic_add, tint = colors.onPrimaryContainer) }
        }) { Text("Add a computer", style = MaterialTheme.typography.titleMediumEmphasized) }
    }
    Text("Strata ${BuildConfig.VERSION_NAME}", Modifier.fillMaxWidth(), colors.onSurfaceVariant, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodySmall)
}

/** What the drawer says while a computer is added, and what the person can do. Without a button the phone is connecting. */
private data class Talk(val title: String, val text: String, val button: String?)

/** Connects to a computer for the first time. A code from a link needs a yes first, because any website can open one. */
@Composable
fun Pair(app: App, code: Code, agreed: Boolean, scan: () -> Unit, added: (Offset) -> Unit, close: () -> Unit) {
    val name = code.host.name
    val connecting = Talk("Connecting to $name", "Keep Strata open for a moment.", null)
    val old = "Scan again"
    var talk by remember { mutableStateOf(if (agreed) connecting else Talk("Connect to $name?", "What this computer records will show up on this phone.", "Connect")) }
    Drawer(close, 14.dp, 16.dp) { shut ->
        val haptics = LocalHapticFeedback.current
        var place by remember { mutableStateOf<LayoutCoordinates?>(null) }
        var gone by remember { mutableStateOf(false) }
        LaunchedEffect(talk.button) {
            if (talk.button != null) return@LaunchedEffect
            try {
                app.link.pair(code)
                haptics.performHapticFeedback(HapticFeedbackType.Confirm)
                place?.takeIf { it.isAttached }?.let { added(it.middle()) }
                gone = true
                shut()
                return@LaunchedEffect
            } catch (e: CancellationException) {
                throw e
            } catch (_: NotPaired) {
                talk = Talk("This code has been used", "Run strata pair again on the computer and scan the new code.", old)
            } catch (_: Exception) {
                talk = Talk("$name did not answer", "Check that it is awake and online, then try again.", "Try again")
            }
            haptics.performHapticFeedback(HapticFeedbackType.Reject)
        }
        Laptop(Modifier.align(Alignment.CenterHorizontally).onGloballyPositioned { place = it }.graphicsLayer { alpha = if (gone) 0f else 1f })
        Swap(talk.title to talk.text, Modifier.fillMaxWidth(), Alignment.TopCenter) { (title, text) ->
            Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                Text(title, Modifier.fillMaxWidth().semantics { heading() }, textAlign = TextAlign.Center, style = MaterialTheme.typography.headlineSmallEmphasized)
                Text(text, Modifier.fillMaxWidth(), MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center, minLines = 2, style = MaterialTheme.typography.bodyLarge)
            }
        }
        Wide(talk.button, Modifier.padding(bottom = 4.dp)) { if (talk.button == old) { scan(); shut() } else talk = connecting }
    }
}

@Composable
private fun Laptop(modifier: Modifier) = Box(modifier.size(64.dp).background(MaterialTheme.colorScheme.primaryContainer, RoundedCornerShape(22.dp)), Alignment.Center) {
    Symbol(R.drawable.ic_laptop_mac, size = 28.dp, tint = MaterialTheme.colorScheme.onPrimaryContainer)
}

private fun LayoutCoordinates.middle() = localToRoot(size.center.toOffset())

/** A computer that was just added flies in an arc from the drawer, [from] where it stood, to the [button] that shows all computers. */
@Composable
fun Arrival(from: Offset, button: () -> LayoutCoordinates?, landed: () -> Unit) {
    val way = remember { Animatable(0f) }
    val haptics = LocalHapticFeedback.current
    LaunchedEffect(Unit) {
        // The button is not there yet when this is the first computer.
        snapshotFlow { button()?.isAttached }.first { it == true }
        way.animateTo(1f, tween(640, easing = CubicBezierEasing(0.5f, 0f, 0.2f, 1f)))
        haptics.performHapticFeedback(HapticFeedbackType.ContextClick)
        landed()
    }
    Laptop(Modifier.graphicsLayer {
        val t = way.value
        val to = button()?.takeIf { it.isAttached }?.middle() ?: from
        val first = lerp(from, Offset(from.x, to.y), t)
        val at = lerp(first, lerp(Offset(from.x, to.y), to, t), t)
        translationX = at.x - size.width / 2
        translationY = at.y - size.height / 2
        rotationZ = 18f * sin(PI.toFloat() * t)
        scaleX = lerp(1f, 44f / 64f, t)
        scaleY = scaleX
        alpha = ((1f - t) / 0.12f).coerceAtMost(1f)
    })
}
