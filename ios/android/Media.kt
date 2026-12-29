package app.gooncave.android

import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.media.MediaMetadataRetriever
import androidx.annotation.Keep
import java.io.File

@Keep
object Media {
    @JvmStatic fun sound(path: String, start: Long, length: Long, rate: Int) = AudioSamples.samples(path, start, length, rate)

    @JvmStatic fun call(request: String): String = Device.call(request)

    @JvmStatic
    fun read(path: String, video: Boolean, seekUs: Long, limit: Int): IntArray {
        if (!video) {
            lateinit var size: IntArray
            val bitmap = ImageDecoder.decodeBitmap(ImageDecoder.createSource(File(path))) { decoder, info, _ ->
                size = intArrayOf(info.size.width, info.size.height, 0, 0)
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                val (width, height) = scaled(size[0], size[1], limit.coerceAtLeast(1))
                decoder.setTargetSize(width, height)
            }
            return if (limit == 0) {
                bitmap.recycle()
                size
            } else pixels(bitmap)
        }
        val reader = MediaMetadataRetriever()
        try {
            reader.setDataSource(path)
            val width = reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)!!.toInt()
            val height = reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)!!.toInt()
            val angle = reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION)?.toInt() ?: 0
            val rotated = angle % 180 != 0
            if (limit == 0) {
                val duration = reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toIntOrNull() ?: 0
                val audio = reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO) == "yes"
                return intArrayOf(if (rotated) height else width, if (rotated) width else height,
                    duration, if (audio) 1 else 0)
            }
            val (w, h) = scaled(width, height, limit)
            return pixels(requireNotNull(reader.getScaledFrameAtTime(
                seekUs, MediaMetadataRetriever.OPTION_CLOSEST, w, h
            )))
        } finally {
            reader.release()
        }
    }

    private fun scaled(width: Int, height: Int, limit: Int): Pair<Int, Int> {
        val longest = maxOf(width, height)
        val edge = minOf(longest, limit).toLong()
        fun scale(value: Int) = (value * edge / longest).toInt().coerceAtLeast(1)
        return scale(width) to scale(height)
    }

    private fun pixels(bitmap: Bitmap): IntArray {
        try {
            val width = bitmap.width
            val height = bitmap.height
            val result = IntArray(Math.addExact(2, Math.multiplyExact(width, height)))
            result[0] = width
            result[1] = height
            bitmap.getPixels(result, 2, width, 0, 0, width, height)
            return result
        } finally {
            bitmap.recycle()
        }
    }
}
