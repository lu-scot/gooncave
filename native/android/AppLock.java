package app.gooncave.android;

import android.app.Activity;
import android.content.Context;
import android.content.SharedPreferences;
import android.hardware.biometrics.BiometricManager;
import android.hardware.biometrics.BiometricPrompt;
import android.os.Build;
import android.os.CancellationSignal;
import android.os.SystemClock;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.security.MessageDigest;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import javax.crypto.KeyGenerator;
import javax.crypto.Mac;
import javax.crypto.SecretKey;
import org.json.JSONObject;

@SuppressWarnings("deprecation")
public final class AppLock {
    private static final long[] WAITS = {60, 300, 900, 3600};
    private static final long AUTH_MS = 120_000;
    private static final long AWAY_MS = 300_000;
    private static final AtomicBoolean PROMPT = new AtomicBoolean();
    private static long unlockedUntil, biometricUntil, pausedAt, lastAway;
    private static boolean sessionUnlocked;

    private AppLock() {}

    private static SharedPreferences prefs(Context context) {
        return context.getSharedPreferences("lock", Context.MODE_PRIVATE);
    }

    public static boolean enabled(Context context) {
        try {
            SharedPreferences p = prefs(context);
            return p.contains("pin") || p.getBoolean("face", false);
        } catch (RuntimeException error) {
            return true;
        }
    }

    public static synchronized boolean locked(Context context) {
        return enabled(context) && !sessionUnlocked;
    }

    public static synchronized void onPause() {
        if (pausedAt == 0) pausedAt = SystemClock.elapsedRealtime();
    }

    public static synchronized void onResume(Context context) {
        long now = SystemClock.elapsedRealtime();
        lastAway = pausedAt == 0 ? 0 : Math.max(0, now - pausedAt);
        pausedAt = 0;
        if (lastAway >= AWAY_MS && enabled(context)) {
            sessionUnlocked = false;
            unlockedUntil = biometricUntil = 0;
        }
    }

    private static SecretKey pinKey(boolean create) throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        java.security.Key key = store.getKey("gooncave.pin", null);
        if (key instanceof SecretKey) return (SecretKey) key;
        if (!create) throw new IllegalStateException("The lock key is unavailable");
        KeyGenerator generator = KeyGenerator.getInstance("HmacSHA256", "AndroidKeyStore");
        generator.init(new KeyGenParameterSpec.Builder("gooncave.pin",
                KeyProperties.PURPOSE_SIGN | KeyProperties.PURPOSE_VERIFY).setKeySize(256).build());
        return generator.generateKey();
    }

    private static byte[] pin(JSONObject request, boolean create) throws Exception {
        String code = request.getString("code");
        if (!code.matches("[0-9]{4,12}")) throw new IllegalArgumentException();
        Mac mac = Mac.getInstance("HmacSHA256");
        mac.init(pinKey(create));
        return mac.doFinal(code.getBytes(StandardCharsets.UTF_8));
    }

    private static boolean biometricReady(Context context) {
        if (Build.VERSION.SDK_INT >= 29) {
            BiometricManager manager = context.getSystemService(BiometricManager.class);
            return manager != null && manager.canAuthenticate() == BiometricManager.BIOMETRIC_SUCCESS;
        }
        // FingerprintManager is available on API 28 but absent from the current SDK stubs.
        try {
            Object manager = context.getSystemService("fingerprint");
            if (manager == null) return false;
            Class<?> type = Class.forName("android.hardware.fingerprint.FingerprintManager");
            return (Boolean) type.getMethod("isHardwareDetected").invoke(manager)
                    && (Boolean) type.getMethod("hasEnrolledFingerprints").invoke(manager);
        } catch (ReflectiveOperationException error) {
            return false;
        }
    }

    private static boolean biometric(Activity activity) throws Exception {
        if (!biometricReady(activity) || !PROMPT.compareAndSet(false, true)) return false;
        CompletableFuture<Boolean> done = new CompletableFuture<>();
        CancellationSignal signal = new CancellationSignal();
        try {
            activity.runOnUiThread(() -> {
                if (activity.isFinishing() || activity.isDestroyed()) {
                    done.complete(false);
                    return;
                }
                try {
                    new BiometricPrompt.Builder(activity).setTitle("Unlock GoonCave")
                            .setNegativeButton(activity.getString(android.R.string.cancel), activity.getMainExecutor(),
                                    (dialog, which) -> done.complete(false))
                            .build().authenticate(signal, activity.getMainExecutor(), new BiometricPrompt.AuthenticationCallback() {
                                @Override public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult result) {
                                    done.complete(true);
                                }
                                @Override public void onAuthenticationError(int code, CharSequence message) {
                                    done.complete(false);
                                }
                            });
                } catch (RuntimeException error) {
                    done.complete(false);
                }
            });
            return done.get(2, TimeUnit.MINUTES);
        } finally {
            signal.cancel();
            PROMPT.set(false);
        }
    }

    public static String call(Activity activity, String text) {
        try {
            JSONObject request = new JSONObject(text);
            JSONObject result = new JSONObject();
            String action = request.getString("action");
            if (action.equals("biometric")) {
                synchronized (AppLock.class) {
                    if (locked(activity) && !prefs(activity).getBoolean("face", false)) {
                        throw new IllegalStateException();
                    }
                }
                boolean ok = biometric(activity);
                synchronized (AppLock.class) {
                    if (ok) {
                        if (!prefs(activity).edit().remove("until").remove("failures").commit()) throw new IllegalStateException();
                        unlockedUntil = SystemClock.elapsedRealtime() + AUTH_MS;
                        biometricUntil = unlockedUntil;
                        sessionUnlocked = true;
                    }
                }
                result.put("ok", ok);
            } else {
                synchronized (AppLock.class) {
                    answer(activity, request, result, action);
                }
            }
            return result.toString();
        } catch (Exception error) {
            return "{\"error\":\"The app lock could not complete this action. Check device security and retry.\"}";
        }
    }

    private static void answer(Context context, JSONObject request, JSONObject result, String action) throws Exception {
        SharedPreferences p = prefs(context);
        long now = SystemClock.elapsedRealtime();
        int failures = p.getInt("failures", 0);
        long maxWait = failures < 5 ? 0 : WAITS[Math.min(failures - 5, WAITS.length - 1)];
        long until = p.getLong("until", 0);
        long wait = Math.max(0, Math.min(maxWait, (until - now + 999) / 1000));
        if (until > now + maxWait * 1000 && !p.edit().putLong("until", now + maxWait * 1000).commit()) {
            throw new IllegalStateException();
        }
        switch (action) {
            case "state":
                result.put("code", p.contains("pin")).put("face", p.getBoolean("face", false))
                        .put("biometry", biometricReady(context) ? "biometric" : "none").put("wait", wait)
                        .put("locked", locked(context));
                break;
            case "away":
                result.put("away", lastAway / 1000);
                break;
            case "check":
                if (wait > 0) {
                    result.put("ok", false).put("wait", wait);
                    break;
                }
                byte[] expected = Base64.decode(p.getString("pin", null), Base64.NO_WRAP);
                boolean ok = MessageDigest.isEqual(pin(request, false), expected);
                int attempts = ok ? 0 : failures + 1;
                long delay = attempts < 5 ? 0 : WAITS[Math.min(attempts - 5, WAITS.length - 1)];
                if (!p.edit().putInt("failures", attempts).putLong("until", now + delay * 1000).commit()) {
                    throw new IllegalStateException();
                }
                if (ok) {
                    unlockedUntil = now + AUTH_MS;
                    sessionUnlocked = true;
                }
                result.put("ok", ok).put("wait", delay);
                break;
            case "set": case "clear": case "faceOn": case "faceOff":
                if (enabled(context) && (!sessionUnlocked || now >= unlockedUntil)) throw new IllegalStateException();
                SharedPreferences.Editor edit = p.edit();
                if (action.equals("set")) edit.putString("pin", Base64.encodeToString(pin(request, !p.contains("pin")), Base64.NO_WRAP));
                if (action.equals("clear")) edit.remove("pin");
                if (action.equals("faceOn")) {
                    if (now >= biometricUntil) throw new IllegalStateException();
                    edit.putBoolean("face", true);
                }
                if (action.equals("faceOff")) edit.remove("face");
                if (!edit.commit()) throw new IllegalStateException();
                sessionUnlocked = true;
                break;
            default:
                throw new IllegalArgumentException();
        }
    }
}
