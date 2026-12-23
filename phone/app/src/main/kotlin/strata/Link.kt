package strata

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.Uri
import android.os.Build
import android.util.Log
import computer.iroh.*
import java.io.ByteArrayOutputStream
import java.io.IOException
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject

private val PROTOCOL = "strata/1".toByteArray()

/** What a pairing code says. */
data class Code(val host: Host, val secret: String) {
    companion object {
        fun from(text: String?): Code? {
            val uri = text?.let(Uri::parse)?.takeIf { it.scheme == "strata" && it.host == "pair" } ?: return null
            fun part(name: String) = uri.getQueryParameter(name)?.takeIf { it.isNotEmpty() }
            val relay = part("relay")?.takeIf { it.startsWith("https://") } ?: return null
            return Code(Host(part("id") ?: return null, relay, part("token") ?: "", part("name") ?: "Computer", 0, 0, ""), part("code") ?: return null)
        }
    }
}

class NotPaired : Exception()

/** The link's own exceptions leave the usual message empty. */
private val Exception.why get() = ((this as? IrohException)?.message() ?: message).orEmpty().take(200)

/** The private connection to the paired computers. It is encrypted from end to end; the relay only passes it on. */
class Link(private val context: Context, private val store: Store) {
    /** Computers with an open connection right now. */
    val connected = MutableStateFlow(emptySet<String>())
    /** Computers that turned this phone away. */
    val refused = MutableStateFlow(emptySet<String>())

    /** Two endpoints with this phone's key would push each other off the relay, so there is only ever one. */
    private val one = Mutex()
    private val pairing = MutableStateFlow(false)
    private var live = false
    private var syncing: Job? = null

    private suspend fun endpoint(hosts: List<Host>, use: suspend CoroutineScope.(Endpoint) -> Unit) = one.withLock {
        IrohAndroid.installAndroidContext(context)
        val relays = RelayMap.empty()
        hosts.distinctBy { it.relay }.forEach { relays.insert(RelayConfig(it.relay, 7842.toUShort(), it.token)) }
        val endpoint = Endpoint.bind(EndpointOptions(preset = presetMinimal(), secretKey = store.key(), relayMode = RelayMode.custom(relays)))
        try {
            coroutineScope { use(endpoint) }
        } finally {
            withContext(NonCancellable) { withTimeoutOrNull(2000) { endpoint.shutdown() } }
        }
    }

    /** Hands over what a computer sends until [each] returns false, or until it is quiet for [quiet] milliseconds. */
    private suspend fun read(endpoint: Endpoint, host: Host, secret: String?, quiet: Long?, each: (List<JSONObject>) -> Boolean) {
        val connection = withTimeoutOrNull(20_000) {
            endpoint.connect(EndpointAddr(EndpointId.fromString(host.id), host.relay, emptyList()), PROTOCOL)
        } ?: throw IOException("no answer")
        try {
            val stream = connection.openBi()
            val hello = (if (host.listens) store.news(host.id) else JSONObject()).put("have", host.have).put("name", Build.MODEL)
            secret?.let { hello.put("code", it) }
            stream.send().writeAll(hello.toString().toByteArray())
            stream.send().finish()
            val rest = ByteArrayOutputStream()
            while (true) {
                val bytes = if (quiet == null) stream.recv().read(65536u) else withTimeoutOrNull(quiet) { stream.recv().read(65536u) } ?: return
                if (bytes.isEmpty()) return
                rest.write(bytes)
                val end = bytes.lastIndexOf('\n'.code.toByte())
                if (end < 0) continue
                val all = rest.toByteArray()
                val whole = all.size - bytes.size + end
                rest.reset()
                rest.write(all, whole + 1, all.size - whole - 1)
                if (!each(String(all, 0, whole).split('\n').map(::JSONObject))) return
            }
        } catch (e: Exception) {
            if (e !is CancellationException && "not paired" in connection.closeReason().orEmpty()) throw NotPaired()
            throw e
        } finally {
            withContext(NonCancellable) { runCatching { connection.close(0L, ByteArray(0)) } }
        }
    }

    /** Uses the code from a computer's screen. From then on the computer knows this phone. */
    suspend fun pair(code: Code) = withContext(Dispatchers.IO) {
        pairing.value = true
        try {
            var known = false
            endpoint(listOf(code.host)) { read(it, code.host, code.secret, 10_000) { known = true; false } }
            if (!known) throw IOException("no answer")
            refused.update { it - code.host.id }
            store.add(code.host)
        } finally {
            pairing.value = false
        }
    }

    /** Keeps every computer connected for as long as the app is on the screen. */
    suspend fun live() = withContext(Dispatchers.IO) {
        live = true
        try {
            syncing?.cancelAndJoin()
            // What the phone says is said once, at the start. So a new wish or project starts again, and so does a computer that only now listens.
            val hosts = store.version.map { store.hosts().map { Triple(it.id, it.relay, if (it.listens) store.wish() to store.wanted() else null) } }
            // An open connection notices a new network only after half a minute, so every change starts again at once.
            combine(networks(), hosts, pairing, ::Triple).distinctUntilChanged().collectLatest { (network, hosts, pairing) ->
                while (network != null && hosts.isNotEmpty() && !pairing) {
                    try {
                        endpoint(store.hosts()) { endpoint -> hosts.forEach { (id) -> launch { stay(endpoint, id) } } }
                        return@collectLatest
                    } catch (e: IrohException) {
                        Log.i("strata", "no link: ${e.why}")
                        delay(2000)
                    }
                }
            }
        } finally { live = false }
    }

    private fun networks() = callbackFlow {
        val manager = context.getSystemService(ConnectivityManager::class.java)
        val watcher = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) { trySend(network) }
            override fun onLost(network: Network) { trySend(null) }
        }
        manager.registerDefaultNetworkCallback(watcher)
        awaitClose { manager.unregisterNetworkCallback(watcher) }
    }

    private suspend fun stay(endpoint: Endpoint, id: String) {
        var wait = 1000L
        while (true) {
            val host = store.hosts().find { it.id == id } ?: return
            try {
                read(endpoint, host, null, null) { lines ->
                    connected.update { it + id }
                    refused.update { it - id }
                    store.take(id, lines)
                    wait = 1000
                    true
                }
            } catch (_: NotPaired) {
                refused.update { it + id }
                wait = 60_000
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.i("strata", "${host.name}: ${e.why}")
            } finally {
                if (id in connected.value) store.seen(id)
                connected.update { it - id }
            }
            delay(wait)
            wait = (wait * 2).coerceAtMost(60_000)
        }
    }

    /** Fetches news once. Used in the background. */
    suspend fun sync() = coroutineScope {
        val hosts = store.hosts()
        if (live || hosts.isEmpty()) return@coroutineScope
        syncing = coroutineContext[Job]
        endpoint(hosts) { endpoint ->
            for (host in hosts) launch(Dispatchers.IO) {
                try {
                    read(endpoint, host, null, 2000) { store.take(host.id, it); true }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    Log.i("strata", "background, ${host.name}: ${e.why}")
                }
            }
        }
    }
}
