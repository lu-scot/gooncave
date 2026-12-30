package app.gooncave.android

import android.app.Activity
import android.content.ContentResolver
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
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

    fun pick(result: JSONObject) {
        val host = requireNotNull(Device.activity.get())
        val resolver = host.contentResolver
        val files = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("image/*", "video/*"))
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        val tree = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
            resolver.persistedUriPermissions.firstOrNull { it.isReadPermission }?.let {
                putExtra(DocumentsContract.EXTRA_INITIAL_URI, it.uri)
            }
        }
        val picker = Intent.createChooser(files, null).putExtra(Intent.EXTRA_INITIAL_INTENTS, arrayOf(tree))
        val response = host.launch { host.pickMedia.launch(picker) }
        if (response.resultCode != Activity.RESULT_OK) return
        val data = requireNotNull(response.data)
        val selected = JSONArray()
        var failed = 0
        fun add(uri: Uri) {
            val folder = File(host.cacheDir, "pick-${UUID.randomUUID()}")
            try {
                check(folder.mkdir())
                selected.put(JSONObject().put("path", copy(resolver, uri, folder).path))
            } catch (e: Exception) {
                failed++
                folder.deleteRecursively()
            }
        }
        val clip = data.clipData
        val uri = data.data
        if (clip != null) {
            for (index in 0 until clip.itemCount) clip.getItemAt(index).uri?.let(::add)
        } else if (uri != null && DocumentsContract.isTreeUri(uri)) {
            resolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            resolver.persistedUriPermissions.filter { it.uri != uri && it.isReadPermission && DocumentsContract.isTreeUri(it.uri) }
                .forEach { resolver.releasePersistableUriPermission(it.uri, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(uri, DocumentsContract.getTreeDocumentId(uri))
            val columns = arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_MIME_TYPE)
            requireNotNull(resolver.query(children, columns, null, null, null)).use {
                while (it.moveToNext()) {
                    val mime = it.getString(1) ?: continue
                    if (mime.startsWith("image/") || mime.startsWith("video/")) {
                        add(DocumentsContract.buildDocumentUriUsingTree(uri, it.getString(0)))
                    }
                }
            }
        } else if (uri != null) add(uri)
        result.put("files", selected).put("failed", failed)
    }
}
