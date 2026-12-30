package org.ielts.evo.android.data

import android.content.*
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.speech.tts.Voice
import java.util.concurrent.Executor
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.ielts.evo.android.domain.*

/** All mutable playback state is confined to the main dispatcher, including binder callbacks. */
class AndroidOfflinePronunciation(context: Context, private val initializationTimeoutMs: Long = 10_000,
    private val playbackTimeoutMs: Long = 60_000) : OfflinePronunciation {
    private val context = context.applicationContext
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val changes = Channel<PronunciationEvent>(Channel.UNLIMITED)
    override val events = changes.receiveAsFlow()
    private val access = Mutex()
    private val audio = this.context.getSystemService(AudioManager::class.java)
    private val attributes = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()
    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
        .setAudioAttributes(attributes).setWillPauseWhenDucked(true)
        .setOnAudioFocusChangeListener({ if (it != AudioManager.AUDIOFOCUS_GAIN) interrupt("播放被其他音频中断，请重新播放。") }, Handler(Looper.getMainLooper())).build()
    private var foreground = false
    private var closed = false
    private var receiverRegistered = false
    private var engine: TextToSpeech? = null
    private var selected: DictationVoice? = null
    private var current: Playback? = null
    private var timeout: Job? = null
    private data class Playback(val request: String, val voice: DictationVoice, var started: Boolean = false,
        var bytes: Long = 0, var nonzero: Long = 0)
    private val noisy = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent?.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) interrupt("音频设备已断开，请重新播放。")
        }
    }

    // TextToSpeech otherwise silently tries the default engine after an explicit engine fails.
    // Restrict every service bind to the selected package using public Context APIs.
    private class EngineContext(base: Context, private val expected: String) : ContextWrapper(base) {
        override fun getApplicationContext(): Context = this
        private fun allowed(intent: Intent) = (intent.`package` ?: intent.component?.packageName) == expected
        override fun bindService(service: Intent, connection: ServiceConnection, flags: Int): Boolean =
            allowed(service) && super.bindService(service, connection, flags)
        override fun bindService(service: Intent, flags: Int, executor: Executor, connection: ServiceConnection): Boolean =
            allowed(service) && super.bindService(service, flags, executor, connection)
    }

    private suspend fun initialize(name: String): TextToSpeech {
        check(!closed)
        val initialized = CompletableDeferred<Int>()
        val value = TextToSpeech(EngineContext(context, name), { initialized.complete(it) }, name)
        try {
            check(withTimeout(initializationTimeoutMs) { initialized.await() } == TextToSpeech.SUCCESS) { "语音引擎初始化失败。" }
            check(!closed)
            return value
        } catch (error: Throwable) { value.shutdown(); throw error }
    }
    private fun eligible(voice: Voice) = OfflineVoicePolicy.eligible(voice.locale.language, voice.isNetworkConnectionRequired, voice.features.orEmpty())
    @Suppress("DEPRECATION") private fun source(engine: String, voice: Voice): DictationVoice {
        val info = context.packageManager.getPackageInfo(engine, 0)
        val label = context.packageManager.getApplicationLabel(context.packageManager.getApplicationInfo(engine, 0)).toString()
        return DictationVoice(engine, label, info.versionName ?: info.versionCode.toString(), voice.name, voice.locale.toLanguageTag())
    }
    @Suppress("DEPRECATION") override suspend fun discover(): PronunciationCatalog = withContext(Dispatchers.Main.immediate) {
        access.withLock {
            stop()
            val default = Settings.Secure.getString(context.contentResolver, Settings.Secure.TTS_DEFAULT_SYNTH)
            val names = context.packageManager.queryIntentServices(Intent(TextToSpeech.Engine.INTENT_ACTION_TTS_SERVICE), 0)
                .map { it.serviceInfo.packageName }.distinct().sorted()
            val voices = mutableListOf<DictationVoice>(); var preferredName: String? = null; var unavailable = 0
            for (name in names) {
                var tts: TextToSpeech? = null
                try {
                    tts = initialize(name)
                    voices += tts.voices.orEmpty().filter(::eligible).map { source(name, it) }
                    if (name == default && tts.voice?.let(::eligible) == true) preferredName = tts.voice.name
                } catch (error: Exception) {
                    if (error is CancellationException && error !is TimeoutCancellationException) throw error
                    unavailable++
                } finally { tts?.shutdown() }
            }
            val sorted = voices.distinct().sortedWith(compareBy<DictationVoice> { it.engineLabel }.thenBy { it.locale }.thenBy { it.name })
            PronunciationCatalog(sorted, OfflineVoicePolicy.preferred(sorted, default, preferredName), unavailable)
        }
    }
    override suspend fun select(voice: DictationVoice): DictationVoice = withContext(Dispatchers.Main.immediate) {
        access.withLock {
            stop(); selected = null; engine?.shutdown(); engine = null; voice.validate()
            val tts = initialize(voice.engine)
            try {
                val candidate = tts.voices.orEmpty().firstOrNull { it.name == voice.name && it.locale.toLanguageTag() == voice.locale && eligible(it) }
                    ?: error("所选英语离线语音不可用，请重新检测并选择。")
                check(tts.setVoice(candidate) == TextToSpeech.SUCCESS)
                val actual = requireNotNull(tts.voice)
                check(actual.name == candidate.name && actual.locale == candidate.locale && eligible(actual))
                check(tts.setSpeechRate(1f) == TextToSpeech.SUCCESS && tts.setPitch(1f) == TextToSpeech.SUCCESS)
                check(tts.setAudioAttributes(attributes) == TextToSpeech.SUCCESS)
                check(tts.setOnUtteranceProgressListener(listener) == TextToSpeech.SUCCESS)
                source(voice.engine, actual).also { engine = tts; selected = it }
            } catch (error: Throwable) { tts.shutdown(); throw error }
        }
    }

    private val listener = object : UtteranceProgressListener() {
        override fun onStart(id: String?) { scope.launch { current?.takeIf { it.request == id }?.let {
            it.started = true; changes.trySend(PronunciationEvent.Started(it.request))
        } } }
        override fun onAudioAvailable(id: String?, data: ByteArray?) {
            val size = data?.size ?: 0; val nonzero = data?.count { it != 0.toByte() } ?: 0
            scope.launch { current?.takeIf { it.request == id }?.let { it.bytes += size; it.nonzero += nonzero } }
        }
        override fun onDone(id: String?) { scope.launch {
            val done = current?.takeIf { it.request == id } ?: return@launch
            if (done.started && foreground) {
                finish(); changes.trySend(PronunciationEvent.Completed(done.request, done.voice, done.bytes, done.nonzero))
            } else interrupt("播放未完整完成，请重新播放。")
        } }
        @Deprecated("Required by the platform") override fun onError(id: String?) = onError(id, TextToSpeech.ERROR)
        override fun onError(id: String?, errorCode: Int) { scope.launch {
            if (current?.request == id) interrupt("播放失败（$errorCode），请重播或重新检测语音。")
        } }
        override fun onStop(id: String?, interrupted: Boolean) { scope.launch {
            if (current?.request == id) interrupt("播放已中断，请重新播放。")
        } }
    }

    override suspend fun play(request: String, text: String) = withContext(Dispatchers.Main.immediate) {
        access.withLock {
            stop(); check(foreground && !closed) { "请返回前台后手动播放。" }
            val tts = requireNotNull(engine) { "请先选择可用语音。" }
            val voice = requireNotNull(selected)
            val actual = requireNotNull(tts.voice)
            check(eligible(actual) && actual.name == voice.name && actual.locale.toLanguageTag() == voice.locale)
            require(request.isNotBlank() && text.isNotBlank() && text.length <= TextToSpeech.getMaxSpeechInputLength())
            check(audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) { "暂时无法获得音频焦点，请重试。" }
            current = Playback(request, voice)
            try {
                val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
                if (Build.VERSION.SDK_INT >= 33) context.registerReceiver(noisy, filter, Context.RECEIVER_NOT_EXPORTED)
                else context.registerReceiver(noisy, filter)
                receiverRegistered = true
                check(tts.speak(text, TextToSpeech.QUEUE_FLUSH, Bundle(), request) == TextToSpeech.SUCCESS)
                timeout = scope.launch { delay(playbackTimeoutMs); if (current?.request == request) interrupt("播放超时，请重试。") }
            } catch (error: Throwable) { stop(); throw error }
        }
    }
    private fun finish() {
        current = null; timeout?.cancel(); timeout = null
        audio.abandonAudioFocusRequest(focus)
        if (receiverRegistered) { context.unregisterReceiver(noisy); receiverRegistered = false }
    }
    private fun interrupt(reason: String) {
        val request = current?.request
        stop()
        if (request != null) changes.trySend(PronunciationEvent.Failed(request, reason))
    }
    override fun foreground(value: Boolean) { foreground = value; if (!value) interrupt("播放已暂停，请返回后重新播放。") }
    override fun stop() { finish(); engine?.stop() }
    override fun close() { closed = true; stop(); engine?.shutdown(); engine = null; selected = null; scope.cancel(); changes.close() }
}
