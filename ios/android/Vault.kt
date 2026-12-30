package app.gooncave.android

import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.os.CancellationSignal
import android.os.SystemClock
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONObject
import java.security.KeyStore
import java.security.MessageDigest
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.Mac
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

object Vault {
    private val prefs get() = Device.context.getSharedPreferences("lock", 0)
    private val waits = longArrayOf(60, 300, 900, 3600)
    private var unlockedUntil = 0L
    private var biometricUntil = 0L

    private val keys = Any()
    private fun key(pin: Boolean): SecretKey = synchronized(keys) {
        val alias = if (pin) "gooncave.pin" else "gooncave.credentials"
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(alias, null) as? SecretKey)?.let { return it }
        val builder = if (pin) {
            KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_SIGN or KeyProperties.PURPOSE_VERIFY)
        } else {
            KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
        }
        return KeyGenerator.getInstance(if (pin) "HmacSHA256" else "AES", "AndroidKeyStore").run {
            init(builder.setKeySize(256).build())
            generateKey()
        }
    }

    fun credential(action: String, value: String): String {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        if (action == "seal") {
            cipher.init(Cipher.ENCRYPT_MODE, key(false))
            return Base64.encodeToString(cipher.iv + cipher.doFinal(value.toByteArray()), Base64.NO_WRAP)
        }
        val bytes = Base64.decode(value, Base64.NO_WRAP)
        cipher.init(Cipher.DECRYPT_MODE, key(false), GCMParameterSpec(128, bytes, 0, 12))
        return String(cipher.doFinal(bytes, 12, bytes.size - 12), Charsets.UTF_8)
    }

    private fun pin(input: JSONObject): ByteArray = Mac.getInstance("HmacSHA256").run {
        init(key(true))
        doFinal(input.getString("code").toByteArray())
    }

    fun enabled() = prefs.contains("pin") || prefs.getBoolean("face", false)

    private fun biometric(): Boolean {
        val activity = requireNotNull(Device.activity.get())
        val done = CompletableFuture<Boolean>()
        val signal = CancellationSignal()
        activity.runOnUiThread {
            if (activity.isFinishing || activity.isDestroyed) {
                done.complete(false)
                return@runOnUiThread
            }
            BiometricPrompt.Builder(activity).setTitle("Unlock GoonCave")
                .setNegativeButton(activity.getString(android.R.string.cancel), activity.mainExecutor) { _, _ -> done.complete(false) }
                .build().authenticate(signal, activity.mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                    override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) { done.complete(true) }
                    override fun onAuthenticationError(code: Int, message: CharSequence) { done.complete(false) }
                })
        }
        return try { done.get(2, TimeUnit.MINUTES) } finally { signal.cancel() }
    }

    @Suppress("DEPRECATION")
    @Synchronized fun lock(input: JSONObject, result: JSONObject) {
        val now = SystemClock.elapsedRealtime()
        val failures = prefs.getInt("failures", 0)
        val maxWait = if (failures < 5) 0 else waits[(failures - 5).coerceAtMost(waits.lastIndex)]
        val wait = ((prefs.getLong("until", 0) - now + 999) / 1000).coerceIn(0, maxWait)
        if (prefs.getLong("until", 0) > now + maxWait * 1000) {
            check(prefs.edit().putLong("until", now + maxWait * 1000).commit())
        }
        when (val action = input.getString("action")) {
            "state" -> {
                val ready = Device.context.getSystemService(BiometricManager::class.java).canAuthenticate() == BiometricManager.BIOMETRIC_SUCCESS
                result.put("code", prefs.contains("pin")).put("face", prefs.getBoolean("face", false))
                    .put("biometry", if (ready) "biometric" else "none").put("wait", wait)
            }
            "biometric" -> {
                val ok = biometric()
                if (ok) {
                    unlockedUntil = SystemClock.elapsedRealtime() + 120000
                    biometricUntil = unlockedUntil
                    check(prefs.edit().remove("until").remove("failures").commit())
                }
                result.put("ok", ok)
            }
            "check" -> {
                if (wait > 0) {
                    result.put("ok", false).put("wait", wait)
                    return
                }
                val ok = MessageDigest.isEqual(pin(input), Base64.decode(requireNotNull(prefs.getString("pin", null)), Base64.NO_WRAP))
                val attempts = if (ok) 0 else failures + 1
                val delay = if (attempts < 5) 0 else waits[(attempts - 5).coerceAtMost(waits.lastIndex)]
                check(prefs.edit().putInt("failures", attempts).putLong("until", now + delay * 1000).commit())
                if (ok) unlockedUntil = now + 120000
                result.put("ok", ok).put("wait", delay)
            }
            else -> {
                require(!enabled() || now < unlockedUntil)
                val edit = prefs.edit()
                when (action) {
                    "set" -> edit.putString("pin", Base64.encodeToString(pin(input), Base64.NO_WRAP))
                    "clear" -> edit.remove("pin")
                    "faceOn" -> {
                        require(now < biometricUntil)
                        edit.putBoolean("face", true)
                    }
                    "faceOff" -> edit.remove("face")
                    else -> error("Unknown lock action")
                }
                check(edit.commit())
                Device.activity.get()?.let { host -> host.runOnUiThread { host.hideInRecents() } }
            }
        }
    }
}
