package app.gooncave.android

import android.app.Activity
import android.content.ContentResolver
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.activity.result.IntentSenderRequest
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.UUID

object Imports {
    private const val MAX_BYTES = 500L * 1024 * 1024

    // Android drops a user id written before the authority, as in content://0@authority.
    fun foreign(uri: Uri) = uri.scheme == ContentResolver.SCHEME_CONTENT &&
        uri.authority?.substringAfterLast('@') != Device.context.packageName + ".fileprovider"

    fun copy(resolver: ContentResolver, uri: Uri, folder: File): File {
        require(foreign(uri))
        val type = requireNotNull(resolver.getType(uri))
        require(type.startsWith("image/") || type.startsWith("video/"))
        val ext = requireNotNull(MimeTypeMap.getSingleton().getExtensionFromMimeType(type))
        val label = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        }
        val stem = label?.substringBeforeLast('.')?.replace(Regex("[^a-zA-Z0-9 _-]"), "_")?.take(100)
        val file = File(folder, "${stem?.takeIf { it.isNotBlank() } ?: UUID.randomUUID()}.$ext")
        check(file.createNewFile())
        requireNotNull(resolver.openInputStream(uri)).use { source ->
            file.outputStream().use { out ->
                val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                var total = 0L
                while (true) {
                    val count = source.read(buffer)
                    if (count < 0) break
                    total += count
                    require(total <= MAX_BYTES)
                    out.write(buffer, 0, count)
                }
            }
        }
        return file
    }

    fun deletePicked(ids: JSONArray, result: JSONObject) {
        check(Build.VERSION.SDK_INT >= Build.VERSION_CODES.R)
        val host = requireNotNull(Device.activity.get())
        val media = (0 until ids.length()).mapNotNull { index ->
            val uri = Uri.parse(ids.getString(index))
            if (!foreign(uri) || !DocumentsContract.isDocumentUri(host, uri)) return@mapNotNull null
            try {
                val volume: String
                val id: Long
                when (uri.authority) {
                    "com.android.externalstorage.documents", "com.android.providers.media.documents" -> {
                        val item = MediaStore.getMediaUri(host, uri) ?: return@mapNotNull null
                        if (item.authority != MediaStore.AUTHORITY) return@mapNotNull null
                        volume = MediaStore.getVolumeName(item)
                        id = android.content.ContentUris.parseId(item)
                    }
                    "com.android.providers.downloads.documents" -> {
                        // A bare DownloadManager ID can point to an unrelated MediaStore row.
                        val doc = DocumentsContract.getDocumentId(uri)
                        if (!doc.startsWith("msf:")) return@mapNotNull null
                        id = doc.substringAfter(':').toLongOrNull() ?: return@mapNotNull null
                        volume = MediaStore.VOLUME_EXTERNAL
                    }
                    else -> return@mapNotNull null
                }
                if (id <= 0) return@mapNotNull null
                val type = host.contentResolver.getType(uri) ?: return@mapNotNull null
                when {
                    type.startsWith("image/") -> MediaStore.Images.Media.getContentUri(volume, id)
                    type.startsWith("video/") -> MediaStore.Video.Media.getContentUri(volume, id)
                    else -> null
                }
            } catch (e: RuntimeException) {
                android.util.Log.w("GoonCave", "[developer] Cannot resolve picked media: ${e.javaClass.simpleName}")
                null
            }
        }.distinct()
        if (media.size < ids.length()) {
            android.util.Log.i("GoonCave", "[developer] Picked originals unavailable for deletion: ${ids.length() - media.size}")
        }
        var deleted = 0
        // Android limits a MediaStore prompt to 2,000 items for apps targeting API 36+.
        for (batch in media.chunked(2000)) {
            val request = MediaStore.createDeleteRequest(host.contentResolver, batch)
            val intent = IntentSenderRequest.Builder(request.intentSender).build()
            if (host.launch { host.confirmRequest.launch(intent) }.resultCode != Activity.RESULT_OK) break
            deleted += batch.size
        }
        result.put("deleted", deleted).put("unavailable", ids.length() - media.size)
    }

    fun pick(result: JSONObject) {
        val host = requireNotNull(Device.activity.get())
        val resolver = host.contentResolver
        val files = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("image/*", "video/*"))
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        val response = host.launch { host.pickMedia.launch(files) }
        if (response.resultCode != Activity.RESULT_OK) return
        val data = requireNotNull(response.data)
        val selected = JSONArray()
        var failed = 0
        fun add(uri: Uri) {
            val folder = File(host.cacheDir, "pick-${UUID.randomUUID()}")
            try {
                check(folder.mkdir())
                selected.put(JSONObject().put("path", copy(resolver, uri, folder).path).put("assetId", uri.toString()))
            } catch (e: Exception) {
                failed++
                folder.deleteRecursively()
            }
        }
        val clip = data.clipData
        val uri = data.data
        if (clip != null) {
            for (index in 0 until clip.itemCount) clip.getItemAt(index).uri?.let(::add)
        } else if (uri != null) add(uri)
        result.put("files", selected).put("failed", failed)
    }
}
