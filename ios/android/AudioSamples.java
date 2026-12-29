package app.gooncave.android;

import android.media.AudioFormat;
import android.media.MediaCodec;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.os.SystemClock;
import java.io.IOException;
import java.nio.ByteOrder;
import java.nio.ShortBuffer;
import java.util.Arrays;
import java.util.Objects;

public final class AudioSamples {
    private static final long SECOND = 1_000_000L;
    private static final long WAIT_US = 10_000L;

    private AudioSamples() {}

    public static short[] samples(String path, long start, long length, int rate) throws IOException {
        MediaExtractor input = new MediaExtractor();
        try {
            input.setDataSource(path);
            for (int index = 0; index < input.getTrackCount(); index++) {
                MediaFormat format = input.getTrackFormat(index);
                String mime = format.getString(MediaFormat.KEY_MIME);
                if (mime != null && mime.startsWith("audio/")) {
                    input.selectTrack(index);
                    input.seekTo(start, MediaExtractor.SEEK_TO_PREVIOUS_SYNC);
                    MediaCodec codec = MediaCodec.createDecoderByType(mime);
                    try {
                        codec.configure(format, null, null, 0);
                        codec.start();
                        return decode(input, codec, start, length, rate);
                    } finally {
                        codec.release();
                    }
                }
            }
            throw new IOException("Media file has no audio track.");
        } finally {
            input.release();
        }
    }

    private static short[] decode(MediaExtractor input, MediaCodec codec, long start, long length,
                                  int rate) throws IOException {
        MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
        short[] samples = new short[Math.toIntExact(length * rate / SECOND)];
        int count = 0;
        boolean ended = false;
        long deadline = SystemClock.elapsedRealtime() + 30_000L;
        while (count < samples.length) {
            if (SystemClock.elapsedRealtime() >= deadline) {
                throw new IOException("Android audio decoding timed out.");
            }
            if (!ended) {
                int slot = codec.dequeueInputBuffer(WAIT_US);
                if (slot >= 0) {
                    long time = input.getSampleTime();
                    int size = time < 0 || time >= start + length
                        ? -1 : input.readSampleData(Objects.requireNonNull(codec.getInputBuffer(slot)), 0);
                    ended = size < 0;
                    codec.queueInputBuffer(slot, 0, Math.max(size, 0), Math.max(time, 0),
                        ended ? MediaCodec.BUFFER_FLAG_END_OF_STREAM : 0);
                    if (!ended) input.advance();
                }
            }
            int slot = codec.dequeueOutputBuffer(info, WAIT_US);
            if (slot < 0) continue;
            try {
                if (info.size > 0) {
                    MediaFormat format = codec.getOutputFormat(slot);
                    if (format.containsKey(MediaFormat.KEY_PCM_ENCODING)
                        && format.getInteger(MediaFormat.KEY_PCM_ENCODING) != AudioFormat.ENCODING_PCM_16BIT) {
                        throw new IOException("Android audio decoder did not return 16-bit PCM.");
                    }
                    int hz = format.getInteger(MediaFormat.KEY_SAMPLE_RATE);
                    int channels = format.getInteger(MediaFormat.KEY_CHANNEL_COUNT);
                    if (hz <= 0 || channels <= 0) {
                        throw new IOException("Android audio decoder returned invalid metadata.");
                    }
                    ShortBuffer pcm = Objects.requireNonNull(codec.getOutputBuffer(slot))
                        .order(ByteOrder.nativeOrder()).asShortBuffer();
                    long frame = 0;
                    while (pcm.remaining() >= channels && count < samples.length) {
                        long time = info.presentationTimeUs + frame++ * SECOND / hz - start;
                        int sum = 0;
                        for (int channel = 0; channel < channels; channel++) sum += pcm.get();
                        if (time < 0) continue;
                        int target = (int) (time * rate / SECOND);
                        if (target >= samples.length) break;
                        samples[target] = (short) (sum / channels);
                        count = Math.max(count, target + 1);
                    }
                }
            } finally {
                codec.releaseOutputBuffer(slot, false);
            }
            if ((info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break;
        }
        return Arrays.copyOf(samples, count);
    }
}
