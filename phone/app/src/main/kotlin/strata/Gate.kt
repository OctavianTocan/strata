package strata

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.LifecycleResumeEffect
import kotlinx.coroutines.delay

/** A newer version comes before everything else. The only way on is to install it, and Back leaves the app. */
@Composable
fun Gate(app: App, new: Update, ready: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val here = LocalContext.current
    // Android checks a new version first, and that check can hang. Then there is a way to start over.
    var tries by remember { mutableIntStateOf(0) }
    val slow by produceState(false, new.phase, tries) {
        value = false
        if (new.phase == Phase.Installing) { delay(30_000); value = true }
    }
    LaunchedEffect(Unit) { ready() }
    LifecycleResumeEffect(Unit) {
        app.updates.resume()
        onPauseOrDispose { }
    }
    Column(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(colors.background, colors.primaryContainer))).safeDrawingPadding(), horizontalAlignment = Alignment.CenterHorizontally) {
        Column(
            // What scrolls out below fades there.
            Modifier.weight(1f).graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
                drawContent()
                drawRect(Brush.verticalGradient(listOf(Color.Black, Color.Transparent), size.height - 32.dp.toPx(), size.height), blendMode = BlendMode.DstIn)
            }.verticalScroll(rememberScrollState()).widthIn(max = 528.dp).fillMaxWidth().padding(start = 24.dp, top = 56.dp, end = 24.dp, bottom = 40.dp),
            Arrangement.spacedBy(28.dp),
        ) {
            val turn by rememberInfiniteTransition("mark").animateFloat(0f, 360f, infiniteRepeatable(tween(40_000, easing = LinearEasing)), "turn")
            Box(Modifier.size(104.dp).graphicsLayer { rotationZ = turn }.background(colors.primary, MaterialShapes.Cookie9Sided.toShape()), Alignment.Center) {
                Icon(painterResource(R.drawable.logo), null, Modifier.requiredSize(132.dp).graphicsLayer { rotationZ = -turn }, colors.onPrimary)
            }
            Text("A new version is ready", Modifier.semantics { heading() }, style = MaterialTheme.typography.displayMediumEmphasized)
            Brought(new.news)
        }
        Column(Modifier.widthIn(max = 528.dp).fillMaxWidth().padding(start = 24.dp, end = 24.dp, bottom = 24.dp), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
            val text = when (new.phase) {
                Phase.Ready -> null
                Phase.Asking -> "Android first wants to know that Strata may install its own updates."
                Phase.Loading -> "Downloading"
                Phase.Installing -> if (slow) "Android is still checking the new version. If nothing happens, try again." else "Installing. Strata closes when it is done. Open it again then."
                Phase.Failed -> if (new.got < 1f) "The download stopped. Is the phone online?" else "Android did not install it."
            }
            Swap(text, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, Alignment.Center) {
                if (it != null) Text(it, Modifier.fillMaxWidth(), colors.onSurfaceVariant, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
            }
            Wide(
                when (new.phase) { Phase.Ready -> "Update"; Phase.Asking -> "Allow updates"; Phase.Failed -> "Try again"; else -> if (slow) "Try again" else null },
                got = new.got.takeIf { new.phase == Phase.Loading },
            ) { tries++; app.updates.install(here) }
        }
    }
}

/** What versions brought, under the days they came on. The newest is first. */
@Composable
fun Brought(news: List<News>) = Column(verticalArrangement = Arrangement.spacedBy(24.dp)) {
    val today = dayOf(clock())
    news.sortedByDescending { it.code }.groupBy { dayOf(it.code * 60L) }.forEach { (day, all) ->
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(day.near(today), Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMediumEmphasized)
            all.flatMap { it.notes }.forEach {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Box(Modifier.padding(top = with(LocalDensity.current) { 12.sp.toDp() } - 3.dp).size(6.dp).background(MaterialTheme.colorScheme.primary, CircleShape))
                    Text(it, style = MaterialTheme.typography.bodyLarge)
                }
            }
        }
    }
}
