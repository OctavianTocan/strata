package strata

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.launch
import java.time.LocalDate

private enum class Screen { Empty, Invite, Home, Timeline }

/** What both screens need before they can show anything. */
private class Known(val hosts: List<Host>, val recent: List<Entry>, val week: List<Entry>, val first: LocalDate)

@Composable
fun Strata(app: App, offered: Code?, answered: () -> Unit) = Look {
    var timeline by rememberSaveable { mutableStateOf(false) }
    var computers by rememberSaveable { mutableStateOf(false) }
    var scan by rememberSaveable { mutableStateOf(false) }
    var scanned by remember { mutableStateOf<Code?>(null) }
    var day by remember { mutableStateOf(dayOf(now())) }
    var aim by remember { mutableStateOf<Entry?>(null) }
    // Tapping the button of the screen that is already open leads back to its start.
    val again = remember { MutableSharedFlow<Unit>(extraBufferCapacity = 1) }
    val today = dayOf(clock())
    val known = app.store.read(today) { Known(hosts(), newest(5), between(today.minusDays(6).begin(), today.plusDays(1).begin()), dayOf(firstStart() ?: now())) }
    val screen = when {
        known == null -> Screen.Empty
        known.hosts.isEmpty() -> Screen.Invite
        timeline -> Screen.Timeline
        else -> Screen.Home
    }
    BackHandler(screen == Screen.Timeline) { timeline = false }

    Scaffold(bottomBar = {
        if (screen != Screen.Invite) ShortNavigationBar {
            ShortNavigationBarItem(!timeline, { if (timeline) timeline = false else again.tryEmit(Unit) }, { Symbol(if (timeline) R.drawable.ic_home else R.drawable.ic_home_filled) }, { Text("Home") })
            ShortNavigationBarItem(timeline, {
                if (!timeline) timeline = true
                else if (day == today) again.tryEmit(Unit)
                else day = today
            }, { Symbol(if (timeline) R.drawable.ic_view_timeline_filled else R.drawable.ic_view_timeline) }, { Text("Timeline") })
        }
    }) { edges ->
        // Keeps the place in each screen while the other one is open.
        val places = rememberSaveableStateHolder()
        Crossfade(screen, Modifier.fillMaxSize().padding(bottom = edges.calculateBottomPadding()), swift(), "screen") {
            if (known != null) places.SaveableStateProvider(it) {
                when (it) {
                    Screen.Empty -> Unit
                    Screen.Invite -> Invite { scan = true }
                    Screen.Home -> Home(app, known, today, again, { computers = true }) { entry -> day = dayOf(entry.start); aim = entry; timeline = true }
                    Screen.Timeline -> Timeline(app, known.hosts, known.first, day, aim, again, { computers = true }, { aim = null }) { d -> day = d }
                }
            }
        }
    }
    if (computers) Computers(app, known?.hosts.orEmpty(), { scan = true }) { computers = false }
    AnimatedVisibility(scan, enter = fadeIn(swift()), exit = fadeOut(swift())) { Scan({ scan = false; scanned = it }) { scan = false } }
    (scanned ?: offered)?.let { code -> key(code) { Pair(app, code, agreed = scanned != null, { scan = true }) { scanned = null; answered() } } }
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
private fun Section(title: String, modifier: Modifier) =
    Text(title, modifier.padding(start = 20.dp, end = 20.dp, top = 28.dp, bottom = 4.dp).semantics { heading() }, style = MaterialTheme.typography.titleMedium)

@Composable
private fun Home(app: App, known: Known, today: LocalDate, again: Flow<Unit>, computers: () -> Unit, open: (Entry) -> Unit) {
    val (hosts, recent, week) = Triple(known.hosts, known.recent, known.week)
    val list = rememberLazyListState()
    LaunchedEffect(again) { again.collect { list.animateScrollToItem(0) } }
    val names = hosts.associate { it.id to it.name }
    val steps = hosts.flatMap { it.next }
    Box {
        LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(bottom = 28.dp)) {
            item {
                Row(Modifier.statusBarsPadding().padding(start = 20.dp, end = 8.dp, top = 12.dp), verticalAlignment = Alignment.Top) {
                    Text(today.title(), Modifier.weight(1f).padding(top = 7.dp).semantics { heading() }, style = MaterialTheme.typography.headlineMedium)
                    ComputersButton(computers)
                }
            }
            item("notices") { Notices(app, hosts, computers) }
            if (steps.isNotEmpty()) {
                item("next") { Section("Pick up next", Modifier.animateItem()) }
                items(steps.size, { "next $it" }) { i ->
                    val step = steps[i]
                    Column(Modifier.animateItem().padding(horizontal = 20.dp, vertical = 10.dp)) {
                        Text(step.title, style = MaterialTheme.typography.name)
                        Text(step.why, Modifier.padding(top = 2.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
                        if (step.project.isNotEmpty()) Quiet(step.project, Modifier.padding(top = 2.dp))
                    }
                }
            }
            item("recent") { Section("Recent", Modifier.animateItem()) }
            if (recent.isEmpty()) item("none") {
                Text("Nothing yet. The first entries appear a few minutes after a computer starts.", Modifier.padding(horizontal = 20.dp, vertical = 10.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
            }
            items(recent.size, { "recent ${recent[it].host} ${recent[it].id}" }) { i ->
                val e = recent[i]
                Column(Modifier.animateItem().fillMaxWidth().clickable(onClickLabel = "Show on the timeline") { open(e) }.padding(horizontal = 20.dp, vertical = 10.dp)) {
                    Text(e.title, style = MaterialTheme.typography.name)
                    Quiet(about(moment(e.end), e.project, names[e.host].takeIf { hosts.size > 1 }), Modifier.padding(top = 2.dp))
                }
            }
            val projects = week.filter { it.project.isNotEmpty() }.groupBy { it.project.lowercase() }.values.sortedByDescending { p -> p.maxOf { it.end } }.take(6)
            if (projects.isNotEmpty()) {
                item("projects") { Section("Projects this week", Modifier.animateItem()) }
                items(projects.size, { "project ${projects[it][0].project.lowercase()}" }) { i ->
                    val last = projects[i].maxBy { it.end }
                    Row(Modifier.animateItem().padding(horizontal = 20.dp, vertical = 10.dp), Arrangement.spacedBy(16.dp)) {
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
                item("kinds") { Section("Where the week went", Modifier.animateItem()) }
                items(kinds.size, { "kind ${kinds[it].first}" }) { i ->
                    val (kind, time) = kinds[i]
                    Column(Modifier.animateItem().padding(horizontal = 20.dp, vertical = 8.dp)) {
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
    // Every connection starts anew when the app opens. That takes a moment and is nothing to warn about.
    val life = LocalLifecycleOwner.current
    val waited by produceState(false, life) {
        life.repeatOnLifecycle(Lifecycle.State.STARTED) { try { delay(6000); value = true; awaitCancellation() } finally { value = false } }
    }
    val wrong = hosts.flatMap { host ->
        when {
            host.id in refused -> listOf("${host.name} no longer knows this phone.")
            waited && host.id !in connected && host.seen in 1..<time - 3600 -> listOf("${host.name} was last connected ${moment(host.seen)}.")
            else -> host.trouble.map { "${host.name}: $it" }
        }
    }
    Swap(wrong to (update as? Update.Ready)?.name, Modifier.fillMaxWidth()) { (wrong, version) ->
        Column {
            wrong.forEach { Notice(it, computers) }
            if (version != null) Notice("Version $version is ready. Tap to install.") { work.launch { app.updates.install() } }
        }
    }
}

@Composable
private fun Notice(text: String, act: () -> Unit) =
    Text(text, Modifier.fillMaxWidth().clickable(onClick = act).padding(horizontal = 20.dp, vertical = 12.dp), MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodyLarge)
