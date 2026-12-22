package strata

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.dropWhile
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.launch
import kotlin.concurrent.thread

/** A sheet of glass over the open screen. Always slides away, also when a button inside closes it. */
@Composable
fun Drawer(title: String, close: () -> Unit, gap: Dp = 12.dp, side: Dp = 18.dp, content: @Composable ColumnScope.(shut: () -> Unit) -> Unit) {
    val sheet = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded))
    val work = rememberCoroutineScope()
    val extra = MaterialTheme.extra
    val haptics = LocalHapticFeedback.current
    val shut: () -> Unit = { work.launch { sheet.hide(); close() } }
    LaunchedEffect(sheet) { sheet.show() }
    LaunchedEffect(sheet) {
        // One click when it lands. Then one tick each time a finger passes the point from which it closes or stays.
        var landed = false
        snapshotFlow { if (sheet.isAnimationRunning) null else sheet.targetValue }.filterNotNull().distinctUntilChanged().dropWhile { it == SheetValue.Hidden }.collect {
            haptics.performHapticFeedback(if (landed) HapticFeedbackType.GestureThresholdActivate else HapticFeedbackType.ContextClick)
            landed = true
        }
    }
    val shade by animateFloatAsState(if (sheet.targetValue == SheetValue.Hidden) 0f else 1f, swift(260), label = "shade")
    Box(Modifier.fillMaxSize()) {
        Scrim("Close", onClick = shut, alpha = { shade }, color = extra.scrim)
        BottomSheet(
            Modifier.align(Alignment.TopCenter), sheet, close, dragHandle = null, contentWindowInsets = { WindowInsets() },
            containerColor = Color.Transparent, contentColor = MaterialTheme.colorScheme.onSurface, tonalElevation = 0.dp, shadowElevation = 0.dp,
        ) {
            val glow = Shadow(26.dp, extra.lift, offset = DpOffset(0.dp, 10.dp))
            Column(Modifier.statusBarsPadding().padding(8.dp).fillMaxWidth().glass(RoundedCornerShape(31.dp), extra.sheet, 40.dp, glow, extra.scrim)) {
                Box(Modifier.padding(top = 12.dp, bottom = 16.dp).align(Alignment.CenterHorizontally).size(32.dp, 4.dp).background(MaterialTheme.colorScheme.outline, CircleShape))
                val below = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
                Column(Modifier.verticalScroll(rememberScrollState()).padding(start = side, end = side, bottom = maxOf(28.dp, below + 8.dp)), Arrangement.spacedBy(gap)) {
                    Text(title, Modifier.fillMaxWidth().padding(bottom = 8.dp).semantics { heading() }, textAlign = TextAlign.Center, style = MaterialTheme.typography.titleLargeEmphasized)
                    content(shut)
                }
            }
        }
    }
}

@Composable
fun Wide(text: String, soft: Boolean = false, act: () -> Unit) = Button(
    act, Modifier.fillMaxWidth().heightIn(min = 44.dp), shape = CircleShape,
    colors = MaterialTheme.colorScheme.run { if (soft) ButtonDefaults.buttonColors(primaryContainer, onPrimaryContainer) else ButtonDefaults.buttonColors() },
) { Text(text, style = MaterialTheme.typography.labelLargeEmphasized) }

@Composable
fun Computers(app: App, hosts: List<Host>, add: () -> Unit, close: () -> Unit) = Drawer("Computers", close) { shut ->
    val connected by app.link.connected.collectAsState()
    val refused by app.link.refused.collectAsState()
    val update by app.updates.state.collectAsState()
    val colors = MaterialTheme.colorScheme
    val extra = MaterialTheme.extra
    val time = clock()
    LaunchedEffect(Unit) { app.updates.check() }
    if (hosts.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        var open by remember { mutableStateOf<String?>(null) }
        hosts.forEachIndexed { i, host ->
            key(host.id) {
                var gone by remember { mutableStateOf(false) }
                // Leaves time for second thoughts. Closing the drawer ends it.
                LaunchedEffect(gone) { if (gone) try { delay(5000) } finally { if (gone) thread { app.store.forget(host.id) } } }
                val here = host.id in connected
                val turn by animateFloatAsState(if (open == host.id) 180f else 0f, swift(260), label = "chevron")
                Column(Modifier.background(extra.card, part(i, hosts.size))) {
                    Bar(i, hosts.size, Color.Transparent, if (gone) null else ({ open = host.id.takeIf { it != open } }), "Show more", lead = {
                        Badge(R.drawable.ic_laptop_mac, if (here) extra.peach else extra.stone)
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
                            }) { Quiet(it) }
                            if (!gone) host.trouble.forEach { Text(it, color = colors.error, style = MaterialTheme.typography.bodyMedium) }
                        }
                    }) {
                        // A long name breaks after a hyphen, not inside a word.
                        Text(host.name.replace("-", "-\u200B"), style = MaterialTheme.typography.titleMediumEmphasized)
                    }
                    Unfold(open == host.id && !gone) {
                        Box(Modifier.padding(start = 14.dp, end = 14.dp, bottom = 14.dp)) { Hold("Hold to remove", "Keep holding to remove", R.drawable.ic_delete) { gone = true } }
                    }
                }
            }
        }
    }
    Wide(if (hosts.isEmpty()) "Scan the code" else "Add a computer", soft = true) { add(); shut() }
    Swap(update, Modifier.fillMaxWidth().padding(top = 4.dp), Alignment.Center) { new ->
        if (new == null) Text("Strata ${BuildConfig.VERSION_NAME}", Modifier.fillMaxWidth(), extra.muted, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodySmall)
        else Row(Modifier.fillMaxWidth().padding(start = 4.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(new.title(), style = MaterialTheme.typography.titleSmallEmphasized)
                Text(new.name, color = extra.muted, style = MaterialTheme.typography.bodySmall)
            }
            Go(app, new)
        }
    }
}

/** What the drawer says while a computer is added, and what the person can do. Without a button the phone is connecting. */
private data class Talk(val title: String, val text: String, val button: String?)

/** Connects to a computer for the first time. A code from a link needs a yes first, because any website can open one. */
@Composable
fun Pair(app: App, code: Code, agreed: Boolean, scan: () -> Unit, close: () -> Unit) {
    val name = code.host.name
    val connecting = Talk("Connecting to $name", "Keep Strata open for a moment.", null)
    val old = "Scan again"
    var talk by remember { mutableStateOf(if (agreed) connecting else Talk("Connect to $name?", "What this computer records will show up on this phone.", "Connect")) }
    Drawer(talk.title, close, 16.dp) { shut ->
        val haptics = LocalHapticFeedback.current
        LaunchedEffect(talk.button) {
            if (talk.button != null) return@LaunchedEffect
            try {
                app.link.pair(code)
                haptics.performHapticFeedback(HapticFeedbackType.Confirm)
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
        Badge(R.drawable.ic_laptop_mac, MaterialTheme.extra.peach, Modifier.align(Alignment.CenterHorizontally))
        Swap(talk, Modifier.fillMaxWidth(), Alignment.TopCenter) {
            Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(20.dp)) {
                Text(it.text, Modifier.fillMaxWidth(), MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
                if (it.button == null) LinearWavyProgressIndicator(Modifier.fillMaxWidth().padding(vertical = 17.dp))
                else Wide(it.button) { if (it.button == old) { scan(); shut() } else talk = connecting }
            }
        }
    }
}
