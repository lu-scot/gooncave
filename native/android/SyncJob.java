package app.gooncave.nativepreview;

import android.app.Activity;
import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.util.Log;
import java.lang.ref.WeakReference;
import java.util.concurrent.TimeUnit;

public final class SyncJob extends JobService {
    private static final int SYNC = 1;
    private static WeakReference<Activity> activity = new WeakReference<>(null);
    private static ConnectivityManager.NetworkCallback monitor;
    private static Network currentNetwork;
    private static long sequence;
    private volatile JobParameters running;
    private long current;

    static {
        System.loadLibrary("makepad");
    }

    private static native boolean refresh(Context app, String data, String cache, long token);
    private static native void cancel(long token);
    private static native void networkChanged(boolean unmetered);
    private static native void networkAvailabilityChanged(boolean online);

    private static void updateNetwork(ConnectivityManager manager) {
        Network network = manager.getActiveNetwork();
        NetworkCapabilities active = network == null ? null : manager.getNetworkCapabilities(network);
        networkChanged(active != null && active.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED));
    }

    private static synchronized void monitor(Context context) {
        if (monitor != null) return;
        ConnectivityManager manager = context.getSystemService(ConnectivityManager.class);
        ConnectivityManager.NetworkCallback callback = new ConnectivityManager.NetworkCallback() {
            @Override public void onAvailable(Network network) {
                synchronized (SyncJob.class) {
                    currentNetwork = network;
                    networkAvailabilityChanged(true);
                }
            }
            @Override public void onCapabilitiesChanged(Network network, NetworkCapabilities caps) {
                networkChanged(caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED));
            }
            @Override public void onLost(Network network) {
                synchronized (SyncJob.class) {
                    if (network.equals(currentNetwork)) {
                        currentNetwork = null;
                        networkAvailabilityChanged(false);
                    }
                    updateNetwork(manager);
                }
            }
        };
        manager.registerDefaultNetworkCallback(callback);
        monitor = callback;
        currentNetwork = manager.getActiveNetwork();
        networkAvailabilityChanged(currentNetwork != null);
        updateNetwork(manager);
    }

    public static void schedule(Activity foreground) {
        activity = new WeakReference<>(foreground);
        monitor(foreground.getApplicationContext());
        JobScheduler scheduler = foreground.getSystemService(JobScheduler.class);
        JobInfo existing = scheduler.getPendingJob(SYNC);
        if (existing != null && existing.isPersisted()) return;
        JobInfo job = new JobInfo.Builder(SYNC, new ComponentName(foreground, SyncJob.class))
                .setPeriodic(TimeUnit.MINUTES.toMillis(15))
                .setPersisted(true)
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setRequiresStorageNotLow(true)
                .setRequiresBatteryNotLow(true)
                .build();
        if (scheduler.schedule(job) != JobScheduler.RESULT_SUCCESS) {
            Log.w("GoonCave", "[developer] Android could not schedule background sync");
        }
    }

    @Override public boolean onStartJob(JobParameters params) {
        Activity foreground = activity.get();
        if (foreground != null && foreground.hasWindowFocus()) return false;
        running = params;
        long token = ++sequence;
        current = token;
        Log.i("GoonCave", "[developer] Background sync started");
        new Thread(() -> {
            boolean done = false;
            try {
                monitor(getApplicationContext());
                if (running == params) {
                    done = refresh(getApplicationContext(), getFilesDir().getAbsolutePath(),
                            getCacheDir().getAbsolutePath(), token);
                }
            } catch (RuntimeException | LinkageError failure) {
                Log.w("GoonCave", "[developer] Background sync could not start");
            }
            boolean completed = done;
            getMainExecutor().execute(() -> {
                if (running == params) {
                    running = null;
                    Log.i("GoonCave", completed ? "[developer] Background sync completed"
                            : "[developer] Background sync cancelled or deferred");
                    jobFinished(params, !completed);
                }
            });
        }, "gooncave-background-sync").start();
        return true;
    }

    @Override public boolean onStopJob(JobParameters params) {
        if (running != params) return false;
        running = null;
        cancel(current);
        Log.i("GoonCave", "[developer] Background sync cancelled");
        return true;
    }
}
