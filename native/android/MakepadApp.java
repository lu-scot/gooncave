package app.gooncave.nativepreview;

import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Intent;
import android.content.UriPermission;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.Uri;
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
import dev.makepad.android.MakepadActivity;

public final class MakepadApp extends MakepadActivity {
    public String credential(boolean seal, String value) throws java.security.GeneralSecurityException, java.io.IOException {
        return app.gooncave.android.CredentialVault.transform(seal, value);
    }

    private static native void networkChanged(boolean unmetered);
    private static native void sharedFilesReady();

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if ("app.gooncave.nativepreview.IMPORT_SHARED".equals(intent.getAction())) {
            sharedFilesReady();
        }
    }

    private ConnectivityManager.NetworkCallback networkCallback;

    @Override
    protected void onStart() {
        super.onStart();
        networkChanged(false);
        ConnectivityManager manager = getSystemService(ConnectivityManager.class);
        networkCallback = new ConnectivityManager.NetworkCallback() {
            @Override
            public void onCapabilitiesChanged(Network network, NetworkCapabilities caps) {
                if (networkCallback == this) {
                    networkChanged(caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED));
                }
            }

            @Override
            public void onLost(Network network) {
                if (networkCallback == this) networkChanged(false);
            }
        };
        manager.registerDefaultNetworkCallback(networkCallback, new android.os.Handler(getMainLooper()));
    }

    @Override
    protected void onStop() {
        if (networkCallback != null) {
            getSystemService(ConnectivityManager.class).unregisterNetworkCallback(networkCallback);
            networkCallback = null;
        }
        networkChanged(false);
        super.onStop();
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
