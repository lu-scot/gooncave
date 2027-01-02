package app.gooncave.android

import android.accounts.Account
import android.accounts.AccountManager
import android.app.Activity
import androidx.activity.result.IntentSenderRequest
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.Scope
import com.google.android.gms.tasks.Tasks
import org.json.JSONObject
import java.util.concurrent.TimeUnit

object Drive {
    private const val SCOPE = "https://www.googleapis.com/auth/drive.file"

    fun authorize(input: JSONObject, result: JSONObject) {
        try {
            val host = Device.activity.get()
            val interactive = input.isNull("account")
            val name = if (interactive) {
                val picker = AccountManager.newChooseAccountIntent(null, null, arrayOf("com.google"), null, null, null, null)
                val response = requireNotNull(host).launch { host.chooseAccount.launch(picker) }
                if (response.resultCode != Activity.RESULT_OK) return
                requireNotNull(response.data?.getStringExtra(AccountManager.KEY_ACCOUNT_NAME))
            } else input.getString("account")
            val client = Identity.getAuthorizationClient(Device.context)
            val request = AuthorizationRequest.builder().setAccount(Account(name, "com.google"))
                .setRequestedScopes(listOf(Scope(SCOPE))).build()
            var grant = Tasks.await(client.authorize(request), 30, TimeUnit.SECONDS)
            if (grant.hasResolution()) {
                if (!interactive || host == null) {
                    result.put("error", "Google needs permission again. Reconnect Drive in Settings.")
                    return
                }
                val intent = IntentSenderRequest.Builder(requireNotNull(grant.pendingIntent)).build()
                val response = host.launch { host.confirmRequest.launch(intent) }
                if (response.resultCode != Activity.RESULT_OK) return
                grant = client.getAuthorizationResultFromIntent(response.data)
            }
            require(SCOPE in grant.grantedScopes)
            result.put("account", name).put("token", requireNotNull(grant.accessToken))
        } catch (e: Exception) {
            result.put("error", "Google Drive could not sign in. Check Google Play services and this build’s registration, then reconnect.")
        }
    }
}
