package strata

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

@Composable
private fun Drawer(title: String, close: () -> Unit, content: @Composable ColumnScope.() -> Unit) = ModalBottomSheet(close) {
    Column(Modifier.verticalScroll(rememberScrollState()).padding(start = 24.dp, end = 24.dp, bottom = 24.dp)) {
        Text(title, Modifier.padding(bottom = 12.dp).semantics { heading() }, style = MaterialTheme.typography.headlineMedium)
        content()
    }
}

@Composable
private fun Wide(text: String, act: () -> Unit) =
    Button(act, Modifier.padding(top = 16.dp).heightIn(min = 56.dp).fillMaxWidth()) { Text(text, style = MaterialTheme.typography.name) }

@Composable
fun Computers(app: App, hosts: List<Host>, add: () -> Unit, close: () -> Unit) = Drawer("Computers", close) {
    val connected by app.link.connected.collectAsState()
    val refused by app.link.refused.collectAsState()
    val update by app.updates.state.collectAsState()
    val work = rememberCoroutineScope()
    var leaving by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) { app.updates.check() }
    for (host in hosts) Row(Modifier.padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(host.name, style = MaterialTheme.typography.name)
            Quiet(when {
                leaving == host.id -> "Its entries leave this phone and stay on the computer."
                host.id in refused -> "It no longer knows this phone. Add it again."
                host.id in connected -> "Connected"
                host.seen == 0L -> "Not connected yet"
                else -> "Last connected ${moment(host.seen)}"
            }, Modifier.padding(top = 2.dp))
            host.trouble.forEach { Text(it, Modifier.padding(top = 2.dp), MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
        }
        TextButton({
            if (leaving == host.id) work.launch(Dispatchers.IO) { app.store.forget(host.id) } else leaving = host.id
        }, Modifier.heightIn(min = 48.dp)) { Text(if (leaving == host.id) "Remove it" else "Remove", color = if (leaving == host.id) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant) }
    }
    Wide(if (hosts.isEmpty()) "Scan the code" else "Add a computer", add)
    Row(Modifier.padding(top = 16.dp).heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
        val state = update
        Quiet("Strata ${BuildConfig.VERSION_NAME}. " + when (state) {
            is Update.Current -> if (state.checked == null) "" else "This is the newest version."
            is Update.Ready -> "Version ${state.name} is ready."
            is Update.Installing -> "Installing the new version."
            is Update.Failed -> state.why
        }, Modifier.weight(1f))
        if (state is Update.Ready) TextButton({ work.launch { app.updates.install() } }, Modifier.heightIn(min = 48.dp)) { Text("Install") }
    }
}

/** Connects to a computer for the first time. A code from a link needs a yes first, because any website can open one. */
@Composable
fun Pair(app: App, code: Code, agreed: Boolean, close: () -> Unit) {
    var go by remember { mutableStateOf(agreed) }
    var wrong by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(go) {
        if (go) try {
            app.link.pair(code)
            close()
        } catch (e: CancellationException) {
            throw e
        } catch (_: NotPaired) {
            wrong = "This code was used already or is older than ten minutes. Run strata pair on the computer for a new one."
        } catch (_: Exception) {
            wrong = "${code.host.name} did not answer. Check that this phone and the computer are online, then try again."
        }
    }
    Drawer(code.host.name, close) {
        Text(wrong ?: if (go) "Connecting…" else "Show this computer's timeline on this phone? Only agree if you just made the code yourself.", style = MaterialTheme.typography.bodyLarge)
        if (!go) Wide("Connect") { go = true }
        else if (wrong != null) Wide("Close", close)
        else LinearWavyProgressIndicator(Modifier.padding(top = 20.dp, bottom = 12.dp).fillMaxWidth())
    }
}
