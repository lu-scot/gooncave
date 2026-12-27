package app.gooncave.android

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.widget.Toast
import java.io.File
import java.util.UUID

class ReceiveActivity : Activity() {
    private companion object {
        val cleaned = java.util.concurrent.atomic.AtomicBoolean()
    }

    @Suppress("DEPRECATION")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Device.context = applicationContext
        if (cleaned.compareAndSet(false, true)) {
            val abandoned = File(dataDir, "Inbox").listFiles()?.filter { it.name.matches(Regex("[.][a-f0-9-]{36}")) && it.isDirectory }.orEmpty()
            Thread { abandoned.forEach { it.deleteRecursively() } }.start()
        }
        val items = when (intent.action) {
            Intent.ACTION_SEND -> listOfNotNull(intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM))
            Intent.ACTION_SEND_MULTIPLE -> intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM).orEmpty()
            else -> emptyList()
        }
        if (items.isEmpty() || items.any { it.scheme != "content" || it.authority == "$packageName.fileprovider" }) {
            finish()
            return
        }
        AlertDialog.Builder(this).setMessage("Add shared media to GoonCave?")
            .setOnCancelListener { finish() }
            .setNegativeButton(android.R.string.cancel) { _, _ -> finish() }
            .setPositiveButton(android.R.string.ok) { _, _ ->
                Thread {
                    val inbox = File(dataDir, "Inbox")
                    val name = UUID.randomUUID().toString()
                    val batch = File(inbox, ".$name")
                    try {
                        check(batch.mkdirs())
                        for (uri in items) {
                            val folder = File(batch, UUID.randomUUID().toString())
                            check(folder.mkdir())
                            Imports.copy(contentResolver, uri, folder)
                        }
                        check(batch.renameTo(File(inbox, name)))
                        runOnUiThread {
                            startActivity(Intent(this, MainActivity::class.java))
                            finish()
                        }
                    } catch (e: Exception) {
                        batch.deleteRecursively()
                        runOnUiThread {
                            Toast.makeText(this, "Cannot import shared files. Check space and file access, then share again.", Toast.LENGTH_LONG).show()
                            finish()
                        }
                    }
                }.start()
            }.show()
    }
}
