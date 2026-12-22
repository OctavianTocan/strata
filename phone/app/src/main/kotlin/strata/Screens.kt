package strata

import androidx.compose.animation.Crossfade
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

@Composable
fun Strata(app: App, offered: Code?, answered: () -> Unit) = Look {
    var timeline by rememberSaveable { mutableStateOf(false) }
    var computers by rememberSaveable { mutableStateOf(false) }
    var scan by rememberSaveable { mutableStateOf(false) }
    var scanned by remember { mutableStateOf<Code?>(null) }
    var day by remember { mutableStateOf(dayOf(now())) }
    val hosts = app.store.read { hosts() }

    Scaffold(bottomBar = {
        ShortNavigationBar {
            ShortNavigationBarItem(!timeline, { timeline = false }, { Symbol(if (timeline) R.drawable.ic_home else R.drawable.ic_home_filled) }, { Text("Home") })
            ShortNavigationBarItem(timeline, {
                if (timeline) day = dayOf(now())
                timeline = true
            }, { Symbol(if (timeline) R.drawable.ic_view_timeline_filled else R.drawable.ic_view_timeline) }, { Text("Timeline") })
        }
    }) { edges ->
        Box(Modifier.fillMaxSize().padding(bottom = edges.calculateBottomPadding())) {
            when {
                hosts == null -> Unit
                hosts.isEmpty() -> Invite { scan = true }
                else -> Crossfade(timeline, label = "screen") {
                    if (it) Timeline(app, hosts, day, { computers = true }) { d -> day = d }
                    else Home(app, hosts, { computers = true }) { entry -> day = dayOf(entry.start); timeline = true }
                }
            }
        }
    }
    if (computers) Computers(app, hosts.orEmpty(), { computers = false; scan = true }) { computers = false }
    if (scan) Scan({ scan = false; scanned = it }) { scan = false }
    (scanned ?: offered)?.let { code -> key(code) { Pair(app, code, agreed = scanned != null) { scanned = null; answered() } } }
}

@Composable
fun Symbol(id: Int, says: String? = null) = Icon(painterResource(id), says)

@Composable
fun Quiet(text: String, modifier: Modifier = Modifier, lines: Int = Int.MAX_VALUE) = Text(
    text, modifier, MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium, maxLines = lines, overflow = TextOverflow.Ellipsis,
)

/** What a row is about, in the order in which people look for it. */
fun about(vararg parts: String?) = parts.filterNot { it.isNullOrEmpty() }.joinToString(" · ")

@Composable
private fun Invite(scan: () -> Unit) = Column(Modifier.fillMaxSize().statusBarsPadding().padding(24.dp), Arrangement.Center) {
    Text("Your days, from every computer", Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineMedium)
    Text("Install Strata on your Mac or Linux computer and run strata setup. It ends by showing a code. Scan it to see that computer's timeline here.", Modifier.padding(top = 12.dp, bottom = 24.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
    Button(scan, Modifier.heightIn(min = 56.dp).fillMaxWidth()) { Text("Scan the code", style = MaterialTheme.typography.name) }
}

/** The list scrolls away under the clock and the battery without a hard edge. */
@Composable
fun BoxScope.TopFade() {
    val color = MaterialTheme.colorScheme.background
    Box(Modifier.align(Alignment.TopCenter).fillMaxWidth().windowInsetsTopHeight(WindowInsets.statusBars.add(WindowInsets(top = 12.dp)))
        .background(Brush.verticalGradient(0.6f to color, 1f to color.copy(alpha = 0f))))
}

@Composable
fun ComputersButton(open: () -> Unit) = IconButton(open, Modifier.size(48.dp)) { Symbol(R.drawable.ic_devices, "Computers") }

@Composable
private fun Section(title: String) =
    Text(title, Modifier.padding(start = 20.dp, end = 20.dp, top = 28.dp, bottom = 4.dp).semantics { heading() }, style = MaterialTheme.typography.titleMedium)

@Composable
private fun Home(app: App, hosts: List<Host>, computers: () -> Unit, open: (Entry) -> Unit) {
    val today = dayOf(clock())
    val recent = app.store.read { newest(5) } ?: return
    val week = app.store.read(today) { between(today.minusDays(6).begin(), today.plusDays(1).begin()) }.orEmpty()
    val names = hosts.associate { it.id to it.name }
    val steps = hosts.flatMap { it.next }
    Box {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 28.dp)) {
            item {
                Row(Modifier.statusBarsPadding().padding(start = 20.dp, end = 8.dp, top = 12.dp), verticalAlignment = Alignment.Top) {
                    Text(today.title(), Modifier.weight(1f).padding(top = 7.dp).semantics { heading() }, style = MaterialTheme.typography.headlineMedium)
                    ComputersButton(computers)
                }
            }
            item { Notices(app, hosts, computers) }
            if (steps.isNotEmpty()) {
                item { Section("Pick up next") }
                items(steps.size) { i ->
                    val step = steps[i]
                    Column(Modifier.padding(horizontal = 20.dp, vertical = 10.dp)) {
                        Text(step.title, style = MaterialTheme.typography.name)
                        Text(step.why, Modifier.padding(top = 2.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
                        if (step.project.isNotEmpty()) Quiet(step.project, Modifier.padding(top = 2.dp))
                    }
                }
            }
            item { Section("Recent") }
            if (recent.isEmpty()) item {
                Text("Nothing yet. The first entries appear a few minutes after a computer starts.", Modifier.padding(horizontal = 20.dp, vertical = 10.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
            }
            items(recent.size) { i ->
                val e = recent[i]
                Column(Modifier.fillMaxWidth().clickable { open(e) }.padding(horizontal = 20.dp, vertical = 10.dp)) {
                    Text(e.title, style = MaterialTheme.typography.name)
                    Quiet(about(moment(e.end), e.project, names[e.host].takeIf { hosts.size > 1 }), Modifier.padding(top = 2.dp))
                }
            }
            val projects = week.filter { it.project.isNotEmpty() }.groupBy { it.project.lowercase() }.values.sortedByDescending { p -> p.maxOf { it.end } }.take(6)
            if (projects.isNotEmpty()) {
                item { Section("Projects this week") }
                items(projects.size) { i ->
                    val last = projects[i].maxBy { it.end }
                    Row(Modifier.padding(horizontal = 20.dp, vertical = 10.dp), Arrangement.spacedBy(16.dp)) {
                        Column(Modifier.weight(1f)) {
                            Text(last.project, style = MaterialTheme.typography.name)
                            Quiet(last.title, Modifier.padding(top = 2.dp), 2)
                        }
                        Quiet(duration(spent(projects[i])), Modifier.padding(top = 1.dp))
                    }
                }
            }
            val kinds = week.groupBy { it.category }.map { it.key to spent(it.value) }.sortedByDescending { it.second }
            if (kinds.isNotEmpty()) {
                item { Section("Where the week went") }
                items(kinds.size) { i ->
                    val (kind, time) = kinds[i]
                    Column(Modifier.padding(horizontal = 20.dp, vertical = 8.dp)) {
                        Row {
                            Text(kind, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
                            Quiet(duration(time), Modifier.align(Alignment.CenterVertically))
                        }
                        val share = time.toFloat() / kinds[0].second.coerceAtLeast(1)
                        Box(Modifier.padding(top = 6.dp).fillMaxWidth(share.coerceAtLeast(0.02f)).height(6.dp)
                            .background(MaterialTheme.colorScheme.primary, MaterialTheme.shapes.extraSmall))
                    }
                }
            }
        }
        TopFade()
    }
}

/** Says what is wrong, so that an old timeline never looks like a quiet day. */
@Composable
private fun Notices(app: App, hosts: List<Host>, computers: () -> Unit) {
    val refused by app.link.refused.collectAsState()
    val connected by app.link.connected.collectAsState()
    val update by app.updates.state.collectAsState()
    val work = rememberCoroutineScope()
    val time = clock()
    for (host in hosts) {
        val wrong = when {
            host.id in refused -> listOf("${host.name} no longer knows this phone.")
            host.id !in connected && host.seen in 1..<time - 3600 -> listOf("${host.name} was last connected ${moment(host.seen)}.")
            else -> host.trouble.map { "${host.name}: $it" }
        }
        wrong.forEach { Notice(it, computers) }
    }
    (update as? Update.Ready)?.let { Notice("Version ${it.name} is ready. Tap to install.") { work.launch { app.updates.install() } } }
}

@Composable
private fun Notice(text: String, act: () -> Unit) =
    Text(text, Modifier.fillMaxWidth().clickable(onClick = act).padding(horizontal = 20.dp, vertical = 12.dp), MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodyLarge)
