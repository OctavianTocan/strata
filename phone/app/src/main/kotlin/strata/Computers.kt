package strata

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.dropWhile
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.launch
import kotlin.concurrent.thread

/** Always slides away, also when a button inside closes it. */
@Composable
private fun Drawer(title: String, close: () -> Unit, content: @Composable ColumnScope.(shut: () -> Unit) -> Unit) {
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val work = rememberCoroutineScope()
    ModalBottomSheet(close, sheetState = sheet) {
        val haptics = LocalHapticFeedback.current
        LaunchedEffect(sheet) {
            // One click when it lands. Then one tick each time a finger passes the point from which it closes or stays.
            var landed = false
            snapshotFlow { if (sheet.isAnimationRunning) null else sheet.targetValue }.filterNotNull().distinctUntilChanged().dropWhile { it == SheetValue.Hidden }.collect {
                haptics.performHapticFeedback(if (landed) HapticFeedbackType.GestureThresholdActivate else HapticFeedbackType.ContextClick)
                landed = true
            }
        }
        Column(Modifier.verticalScroll(rememberScrollState()).padding(start = 24.dp, end = 24.dp, bottom = 24.dp)) {
            Text(title, Modifier.padding(bottom = 12.dp).semantics { heading() }, style = MaterialTheme.typography.headlineMedium)
            content { work.launch { sheet.hide(); close() } }
        }
    }
}

@Composable
private fun Wide(text: String, act: () -> Unit) =
    Button(act, Modifier.padding(top = 16.dp).heightIn(min = 56.dp).fillMaxWidth()) { Text(text, style = MaterialTheme.typography.name) }

@Composable
fun Computers(app: App, hosts: List<Host>, add: () -> Unit, close: () -> Unit) = Drawer("Computers", close) { shut ->
    val connected by app.link.connected.collectAsState()
    val refused by app.link.refused.collectAsState()
    val update by app.updates.state.collectAsState()
    val work = rememberCoroutineScope()
    LaunchedEffect(Unit) { app.updates.check() }
    for (host in hosts) key(host.id) {
        var gone by remember { mutableStateOf(false) }
        // Leaves time for second thoughts. Closing the drawer ends it.
        LaunchedEffect(gone) { if (gone) try { delay(5000) } finally { if (gone) thread { app.store.forget(host.id) } } }
        Row(Modifier.padding(vertical = 8.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                // A long name breaks after a hyphen, not inside a word.
                Text(host.name.replace("-", "-\u200B"), style = MaterialTheme.typography.name)
                Swap(when {
                    gone -> "Removed. Its entries stay on the computer."
                    host.id in refused -> "It no longer knows this phone. Add it again."
                    host.id in connected -> "Connected"
                    host.seen == 0L -> "Not connected yet"
                    else -> "Last connected ${moment(host.seen)}"
                }, Modifier.padding(top = 2.dp)) { Quiet(it) }
                if (!gone) host.trouble.forEach { Text(it, Modifier.padding(top = 2.dp), MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
            }
            val remove = "Hold to remove"
            Swap(gone) {
                if (it) Box(Modifier.heightIn(min = 48.dp)) {
                    // Keeps the width of the other button, so that nothing beside it moves.
                    Text(remove, Modifier.alpha(0f).clearAndSetSemantics {}.padding(horizontal = 18.dp), style = MaterialTheme.typography.labelLarge)
                    TextButton({ gone = false }, Modifier.matchParentSize()) { Text("Undo") }
                } else Hold(remove) { gone = true }
            }
        }
    }
    Wide(if (hosts.isEmpty()) "Scan the code" else "Add a computer") { add(); shut() }
    Row(Modifier.padding(top = 16.dp).heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
        val state = update
        Swap("Strata ${BuildConfig.VERSION_NAME}. " + when (state) {
            is Update.Current -> if (state.checked == null) "" else "This is the newest version."
            is Update.Ready -> "Version ${state.name} is ready."
            is Update.Installing -> "Installing the new version."
            is Update.Failed -> state.why
        }, Modifier.weight(1f)) { Quiet(it) }
        if (state is Update.Ready) TextButton({ work.launch { app.updates.install() } }, Modifier.heightIn(min = 48.dp)) { Text("Install") }
    }
}

/** What the drawer says while a computer is added, and what the person can do. Without a button the phone is connecting. */
private data class Talk(val text: String, val button: String?)

/** Connects to a computer for the first time. A code from a link needs a yes first, because any website can open one. */
@Composable
fun Pair(app: App, code: Code, agreed: Boolean, scan: () -> Unit, close: () -> Unit) = Drawer(code.host.name, close) { shut ->
    val connecting = Talk("Connecting…", null)
    val old = "Scan a new code"
    var talk by remember { mutableStateOf(if (agreed) connecting else Talk("Show this computer's timeline on this phone? Only agree if you just made the code yourself.", "Connect")) }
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
            talk = Talk("This code was used already or is older than ten minutes. Run strata pair on the computer for a new one.", old)
        } catch (_: Exception) {
            talk = Talk("${code.host.name} did not answer. Check that this phone and the computer are online.", "Try again")
        }
        haptics.performHapticFeedback(HapticFeedbackType.Reject)
    }
    Swap(talk) {
        Column {
            Text(it.text, style = MaterialTheme.typography.bodyLarge)
            if (it.button == null) LinearWavyProgressIndicator(Modifier.padding(top = 20.dp, bottom = 12.dp).fillMaxWidth())
            else Wide(it.button) { if (it.button == old) { scan(); shut() } else talk = connecting }
        }
    }
}
