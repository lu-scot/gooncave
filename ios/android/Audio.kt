package app.gooncave.android

import android.media.AudioFormat
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.os.SystemClock
import java.nio.ByteOrder

object Audio {
    private const val SECOND = 1_000_000L
    private const val WAIT_US = 10_000L

    fun samples(path: String, start: Long, length: Long, rate: Int): ShortArray {
        val input = MediaExtractor()
        try {
            input.setDataSource(path)
            val index = (0 until input.trackCount).first { input.getTrackFormat(it).getString(MediaFormat.KEY_MIME)?.startsWith("audio/") == true }
            val format = input.getTrackFormat(index)
            input.selectTrack(index)
            input.seekTo(start, MediaExtractor.SEEK_TO_PREVIOUS_SYNC)
            val codec = MediaCodec.createDecoderByType(requireNotNull(format.getString(MediaFormat.KEY_MIME)))
            try {
                codec.configure(format, null, null, 0)
                codec.start()
                return decode(input, codec, start, length, rate)
            } finally { codec.release() }
        } finally { input.release() }
    }

    private fun decode(input: MediaExtractor, codec: MediaCodec, start: Long, length: Long, rate: Int): ShortArray {
        val info = MediaCodec.BufferInfo()
        val samples = ShortArray((length * rate / SECOND).toInt())
        var count = 0
        var ended = false
        val deadline = SystemClock.elapsedRealtime() + 30_000L
        while (count < samples.size) {
            check(SystemClock.elapsedRealtime() < deadline)
            if (!ended) {
                val slot = codec.dequeueInputBuffer(WAIT_US)
                if (slot >= 0) {
                    val time = input.sampleTime
                    val size = if (time < 0 || time >= start + length) -1 else input.readSampleData(requireNotNull(codec.getInputBuffer(slot)), 0)
                    ended = size < 0
                    codec.queueInputBuffer(slot, 0, size.coerceAtLeast(0), time.coerceAtLeast(0),
                        if (ended) MediaCodec.BUFFER_FLAG_END_OF_STREAM else 0)
                    if (!ended) input.advance()
                }
            }
            val slot = codec.dequeueOutputBuffer(info, WAIT_US)
            if (slot < 0) continue
            try {
                if (info.size > 0) {
                    val format = codec.getOutputFormat(slot)
                    require(format.getInteger(MediaFormat.KEY_PCM_ENCODING, AudioFormat.ENCODING_PCM_16BIT) == AudioFormat.ENCODING_PCM_16BIT)
                    val hz = format.getInteger(MediaFormat.KEY_SAMPLE_RATE)
                    val channels = format.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
                    require(channels > 0 && hz > 0)
                    val pcm = requireNotNull(codec.getOutputBuffer(slot)).order(ByteOrder.nativeOrder()).asShortBuffer()
                    var frame = 0L
                    while (pcm.remaining() >= channels && count < samples.size) {
                        val time = info.presentationTimeUs + frame++ * SECOND / hz - start
                        var sum = 0
                        repeat(channels) { sum += pcm.get().toInt() }
                        if (time < 0) continue
                        val target = (time * rate / SECOND).toInt()
                        if (target >= samples.size) break
                        samples[target] = (sum / channels).toShort()
                        count = maxOf(count, target + 1)
                    }
                }
            } finally { codec.releaseOutputBuffer(slot, false) }
            if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
        }
        return samples.copyOf(count)
    }
}
