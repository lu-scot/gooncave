package app.gooncave.nativepreview;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Color;
import android.graphics.drawable.ColorDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.provider.OpenableColumns;
import android.util.Log;
import android.view.WindowManager;
import app.gooncave.android.AppLock;
import android.webkit.MimeTypeMap;
import android.widget.Toast;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.Collections;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public final class ReceiveActivity extends Activity {
    private static final long MAX_BYTES = 500L * 1024 * 1024;
    private static final ExecutorService COPIES = Executors.newSingleThreadExecutor();
    private static boolean cleaned;
    private boolean confirmed;

    @SuppressWarnings("deprecation")
    @Override
    protected void onCreate(Bundle state) {
        if (AppLock.enabled(this)) {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
            getWindow().setBackgroundDrawable(new ColorDrawable(Color.BLACK));
        }
        super.onCreate(state);
        if (state != null && state.getBoolean("confirmed")) {
            Toast.makeText(this, "Sharing was interrupted. Check Library before sharing again.", Toast.LENGTH_LONG).show();
            finish();
            return;
        }
        Intent intent = getIntent();
        ArrayList<Uri> items = new ArrayList<>();
        try {
            if (Intent.ACTION_SEND.equals(intent.getAction())) {
                Object value = intent.getParcelableExtra(Intent.EXTRA_STREAM);
                if (value instanceof Uri) items.add((Uri) value);
            } else if (Intent.ACTION_SEND_MULTIPLE.equals(intent.getAction())) {
                ArrayList<?> values = intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
                if (values != null) for (Object value : values) {
                    if (!(value instanceof Uri)) {
                        finish();
                        return;
                    }
                    items.add((Uri) value);
                }
            }
        } catch (RuntimeException invalid) {
            Log.w("GoonCave", "[developer] Android received an invalid share payload");
            finish();
            return;
        }
        if (items.isEmpty() || items.stream().anyMatch(uri -> uri == null
                || !ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())
                || uri.getAuthority() == null
                || uri.getAuthority().startsWith(getPackageName() + "."))) {
            finish();
            return;
        }
        new AlertDialog.Builder(this).setMessage("Add shared media to GoonCave?")
                .setOnCancelListener(dialog -> finish())
                .setNegativeButton(android.R.string.cancel, (dialog, which) -> finish())
                .setPositiveButton(android.R.string.ok, (dialog, which) -> {
                    confirmed = true;
                    setFinishOnTouchOutside(false);
                    COPIES.execute(() -> receive(items));
                }).show();
    }

    @Override
    protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putBoolean("confirmed", confirmed);
    }

    private void receive(ArrayList<Uri> items) {
        File inbox = new File(getFilesDir(), "native/data/Inbox");
        String id = UUID.randomUUID().toString();
        File staging = new File(inbox, "." + id);
        try {
            if (!cleaned) {
                cleaned = true;
                File[] abandoned = inbox.listFiles();
                if (abandoned != null) for (File entry : abandoned) {
                    if (entry.isDirectory() && entry.getName().matches("[.][a-f0-9-]{36}")) {
                        remove(entry);
                    }
                }
            }
            if (!staging.mkdirs()) throw new IOException("Cannot create shared batch");
            for (Uri uri : items) {
                File folder = new File(staging, UUID.randomUUID().toString());
                if (!folder.mkdir()) throw new IOException("Cannot create shared folder");
                copy(uri, folder);
            }
            if (!staging.renameTo(new File(inbox, id))) throw new IOException("Cannot publish shared batch");
            runOnUiThread(() -> {
                startActivity(new Intent(this, MakepadApp.class)
                        .setAction("app.gooncave.nativepreview.IMPORT_SHARED")
                        .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP));
                finish();
            });
        } catch (Exception failure) {
            remove(staging);
            Log.w("GoonCave", "[developer] Android could not stage shared media");
            runOnUiThread(() -> {
                Toast.makeText(this, "Cannot import shared files. Check space and file access, then share again.", Toast.LENGTH_LONG).show();
                finish();
            });
        }
    }

    private void copy(Uri uri, File folder) throws IOException {
        ContentResolver resolver = getContentResolver();
        String type = resolver.getType(uri);
        if (type == null || !(type.startsWith("image/") || type.startsWith("video/"))) {
            throw new IOException("Unsupported media");
        }
        String extension = MimeTypeMap.getSingleton().getExtensionFromMimeType(type);
        if (extension == null || !extension.matches("[a-zA-Z0-9]+")) throw new IOException("Unsupported media");
        String label = null;
        try (Cursor cursor = resolver.query(uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) label = cursor.getString(0);
        }
        String stem = label == null ? "" : label.replaceFirst("\\.[^.]*$", "")
                .replaceAll("[^a-zA-Z0-9 _-]", "_");
        if (stem.length() > 100) stem = stem.substring(0, 100);
        if (stem.trim().isEmpty()) stem = UUID.randomUUID().toString();
        File file = new File(folder, stem + "." + extension);
        if (!file.createNewFile()) throw new IOException("Cannot create shared file");
        try (InputStream input = resolver.openInputStream(uri);
             FileOutputStream output = new FileOutputStream(file)) {
            if (input == null) throw new IOException("Cannot open shared file");
            byte[] buffer = new byte[8192];
            long total = 0;
            int count;
            while ((count = input.read(buffer)) != -1) {
                total += count;
                if (total > MAX_BYTES) throw new IOException("Shared file exceeds size limit");
                output.write(buffer, 0, count);
            }
        }
    }

    private static void remove(File file) {
        File[] children = file.listFiles();
        if (children != null) for (File child : children) remove(child);
        if (file.exists() && !file.delete()) Log.w("GoonCave", "[developer] Android could not clear a shared staging file");
    }
}
