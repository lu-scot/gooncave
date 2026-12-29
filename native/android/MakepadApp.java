package app.gooncave.nativepreview;

import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Intent;
import android.content.UriPermission;
import android.content.res.Configuration;
import android.net.Uri;
import android.graphics.Color;
import android.os.Bundle;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.provider.DocumentsContract;
import android.util.Log;
import android.webkit.MimeTypeMap;
import android.widget.Toast;
import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.util.UUID;
import java.util.concurrent.TimeUnit;
import java.util.Objects;
import app.gooncave.android.AppLock;
import dev.makepad.android.MakepadActivity;

public final class MakepadApp extends MakepadActivity {
    private View lockCover;
    private View lockRoot;
    private SurfaceView drawingSurface;
    private int orientation;
    private int rootAccessibility;
    private volatile boolean resumed;
    private volatile long lockGeneration;

    private void secureWindow() {
        if (AppLock.enabled(this)) getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
    }

    private void coverLock() {
        if (lockCover == null) {
            ViewGroup content = findViewById(android.R.id.content);
            lockRoot = content.getChildAt(0);
            lockCover = new View(this);
            lockCover.setVisibility(View.GONE);
            lockCover.setBackgroundColor(Color.BLACK);
            lockCover.setClickable(true);
            lockCover.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
            lockCover.setContentDescription("GoonCave locked");
            addContentView(lockCover, new ViewGroup.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        }
        if (lockRoot != null && lockCover.getVisibility() != View.VISIBLE) {
            rootAccessibility = lockRoot.getImportantForAccessibility();
            lockRoot.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        }
        lockCover.setVisibility(View.VISIBLE);
    }

    @Override
    public void onCreate(Bundle state) {
        secureWindow();
        super.onCreate(state);
        drawingSurface = findDrawingSurface(findViewById(android.R.id.content));
        orientation = getResources().getConfiguration().orientation;
        SyncJob.schedule(this);
        if (AppLock.locked(this)) coverLock();
    }

    private static SurfaceView findDrawingSurface(View view) {
        if (view instanceof SurfaceView surface) return surface;
        if (view instanceof ViewGroup group) {
            for (int index = 0; index < group.getChildCount(); index++) {
                SurfaceView surface = findDrawingSurface(group.getChildAt(index));
                if (surface != null) return surface;
            }
        }
        return null;
    }

    @Override
    public void onConfigurationChanged(Configuration configuration) {
        super.onConfigurationChanged(configuration);
        if (configuration.orientation == orientation) return;
        orientation = configuration.orientation;
        if (drawingSurface == null || !drawingSurface.isShown()) return;

        // The resized activity can still composite the previous orientation's surface buffers.
        // Recreate the surface without restarting the activity or losing the open viewer.
        drawingSurface.setVisibility(View.INVISIBLE);
        drawingSurface.postOnAnimation(() -> drawingSurface.setVisibility(View.VISIBLE));
    }

    @Override
    protected void onResume() {
        AppLock.onResume(this);
        secureWindow();
        if (AppLock.locked(this)) coverLock();
        super.onResume();
        lockGeneration++;
        resumed = true;
    }

    @Override
    protected void onPause() {
        resumed = false;
        lockGeneration++;
        if (AppLock.enabled(this)) coverLock();
        AppLock.onPause();
        super.onPause();
    }

    public String appLock(String request) {
        String result = AppLock.call(this, request);
        runOnUiThread(this::secureWindow);
        return result;
    }

    static boolean canReveal(boolean resumed, long requested, long current, boolean lockFrame, boolean locked) {
        return resumed && requested == current && (lockFrame || !locked);
    }

    public void revealLockCover(boolean lockFrame) {
        long generation = lockGeneration;
        if (!resumed) return;
        runOnUiThread(() -> {
            if (canReveal(resumed, generation, lockGeneration, lockFrame, AppLock.locked(this))
                    && lockCover != null && lockCover.getVisibility() == View.VISIBLE) {
                lockCover.setVisibility(View.GONE);
                if (lockRoot != null) lockRoot.setImportantForAccessibility(rootAccessibility);
            }
        });
    }

    private static native void sharedFilesReady();

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if ("app.gooncave.nativepreview.IMPORT_SHARED".equals(intent.getAction())) {
            sharedFilesReady();
        }
    }

    private int mediaRequest = -1;

    @Override
    public void startActivityForResult(Intent intent, int code) {
        if (!Intent.ACTION_OPEN_DOCUMENT.equals(intent.getAction())
                || !intent.getBooleanExtra(Intent.EXTRA_ALLOW_MULTIPLE, false)) {
            super.startActivityForResult(intent, code);
            return;
        }

        Intent tree = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                        | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        for (UriPermission grant : getContentResolver().getPersistedUriPermissions()) {
            if (grant.isReadPermission() && DocumentsContract.isTreeUri(grant.getUri())) {
                tree.putExtra(DocumentsContract.EXTRA_INITIAL_URI, grant.getUri());
                break;
            }
        }
        intent.setType("*/*").putExtra(Intent.EXTRA_MIME_TYPES, new String[]{"image/*", "video/*"});
        mediaRequest = code;
        // The resolver collapses both choices when DocumentsUI handles both intents.
        if (Objects.equals(intent.resolveActivity(getPackageManager()), tree.resolveActivity(getPackageManager()))) {
            new AlertDialog.Builder(this)
                    .setItems(new String[]{"Files", "Folder"}, (dialog, index) ->
                            launchPicker(index == 0 ? intent : tree, code))
                    .setOnCancelListener(dialog -> onActivityResult(code, RESULT_CANCELED, null))
                    .show();
        } else {
            launchPicker(Intent.createChooser(intent, null)
                    .putExtra(Intent.EXTRA_INITIAL_INTENTS, new Intent[]{tree}), code);
        }
    }

    public void shareOriginal(String path) throws IOException {
        File source = new File(path);
        File outgoing = new File(getCacheDir(), "outgoing");
        File[] entries = outgoing.listFiles();
        if (entries != null) {
            long expiration = System.currentTimeMillis() - TimeUnit.DAYS.toMillis(1);
            for (File entry : entries) {
                if (entry.lastModified() >= expiration) continue;
                File[] files = entry.listFiles();
                if (files == null) continue;
                for (File file : files) {
                    if (!file.delete()) Log.w("GoonCave", "[developer] Could not clear an expired share file");
                }
                if (!entry.delete()) Log.w("GoonCave", "[developer] Could not clear an expired share folder");
            }
        }
        String id = UUID.randomUUID().toString();
        File folder = new File(outgoing, id);
        Files.createDirectories(folder.toPath());
        File copy = new File(folder, source.getName());
        try {
            Files.copy(source.toPath(), copy.toPath());
        } catch (IOException failure) {
            Files.deleteIfExists(copy.toPath());
            Files.deleteIfExists(folder.toPath());
            throw failure;
        }
        Uri uri = new Uri.Builder().scheme("content").authority(getPackageName() + ".share")
            .appendPath("outgoing").appendPath(id).appendPath(copy.getName()).build();
        String extension = copy.getName().substring(copy.getName().lastIndexOf('.') + 1);
        String mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension.toLowerCase(java.util.Locale.ROOT));
        Intent send = new Intent(Intent.ACTION_SEND).setType(mime == null ? "application/octet-stream" : mime);
        send.putExtra(Intent.EXTRA_STREAM, uri);
        send.setClipData(ClipData.newRawUri("GoonCave", uri));
        send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        runOnUiThread(() -> {
            try {
                startActivity(Intent.createChooser(send, null));
            } catch (ActivityNotFoundException failure) {
                Log.w("GoonCave", "[developer] Android could not open the file share sheet");
                Toast.makeText(this, "No app can share this file", Toast.LENGTH_SHORT).show();
            }
        });
    }

    public void shareExplorePost(String url) {
        runOnUiThread(() -> {
            try {
                Intent send = new Intent(Intent.ACTION_SEND)
                        .setType("text/plain")
                        .putExtra(Intent.EXTRA_TEXT, url);
                startActivity(Intent.createChooser(send, null));
            } catch (ActivityNotFoundException | SecurityException e) {
                Log.w("GoonCave", "[developer] Android could not open the share sheet");
                try {
                    copyToClipboard(url);
                    Toast.makeText(this, "Post link copied", Toast.LENGTH_SHORT).show();
                } catch (SecurityException clipboardError) {
                    Log.w("GoonCave", "[developer] Android could not copy the post link");
                    Toast.makeText(this, "Could not copy the post link", Toast.LENGTH_LONG).show();
                }
            }
        });
    }

    private void launchPicker(Intent picker, int code) {
        try {
            super.startActivityForResult(picker, code);
        } catch (ActivityNotFoundException | SecurityException e) {
            Log.w("GoonCave", "[developer] Android could not open the media picker");
            Toast.makeText(this, "Cannot open the picker. Check your Files app.", Toast.LENGTH_LONG).show();
            onActivityResult(code, RESULT_CANCELED, null);
        }
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        if (code == mediaRequest && code >= 0) {
            mediaRequest = -1;
            if (result == RESULT_OK && data != null) {
                Uri uri = data.getData();
                if (data.getClipData() == null && uri != null && DocumentsContract.isTreeUri(uri)) {
                    rememberFolder(uri);
                }
                // Makepad otherwise persists every individual document grant.
                data.setFlags(0);
            }
        }
        super.onActivityResult(code, result, data);
    }

    private void rememberFolder(Uri uri) {
        try {
            getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
            for (UriPermission grant : getContentResolver().getPersistedUriPermissions()) {
                Uri old = grant.getUri();
                if (grant.isReadPermission() && !old.equals(uri) && DocumentsContract.isTreeUri(old)) {
                    getContentResolver().releasePersistableUriPermission(old, Intent.FLAG_GRANT_READ_URI_PERMISSION);
                }
            }
        } catch (SecurityException e) {
            Log.w("GoonCave", "[developer] Android could not remember the selected folder");
        }
    }
}
