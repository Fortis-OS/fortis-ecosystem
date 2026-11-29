package com.fortis.mobile.service

import android.content.Context
import android.util.Log
import com.fortis.mobile.BuildConfig
import com.fortis.mobile.data.Device
import com.fortis.mobile.data.DeviceRepository
import com.fortis.mobile.network.FortisApiClient
import com.google.firebase.messaging.FirebaseMessaging
import okhttp3.Call
import okhttp3.Callback
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import org.json.JSONObject
import java.io.IOException

/**
 * Gives each paired laptop this phone's FCM token (`POST /push-token`, api §4), so it can send
 * the wake-up push. Sent on every events `hello` and whenever FCM rotates the token. A build
 * without the user's google-services.json has push off and sends nothing.
 */
object PushTokens {
    private const val TAG = "FortisPush"
    private val JSON = "application/json".toMediaType()

    val enabled: Boolean get() = BuildConfig.PUSH_ENABLED

    fun register(laptop: Device) {
        if (!enabled) return
        runCatching { FirebaseMessaging.getInstance().token }
            .onFailure { Log.w(TAG, "push unavailable: ${it.message}") }
            .getOrNull()
            ?.addOnSuccessListener { send(laptop, it) }
            ?.addOnFailureListener { Log.w(TAG, "no push token: ${it.message}") }
    }

    fun registerAll(context: Context, token: String) {
        if (!enabled) return
        DeviceRepository.get(context).devices.value.forEach { send(it, token) }
    }

    private fun send(laptop: Device, token: String) {
        val body = JSONObject().put("token", token).toString().toRequestBody(JSON)
        val req = runCatching { FortisApiClient.buildRequest("/api/v1/push-token", laptop) { post(body) } }
            .getOrElse { return }
        FortisApiClient.getClient().newCall(req).enqueue(object : Callback {
            override fun onFailure(call: Call, e: IOException) {
                Log.w(TAG, "push token to ${laptop.name} failed: ${e.message}")
            }

            override fun onResponse(call: Call, response: Response) {
                response.use { Log.i(TAG, "push token to ${laptop.name}: HTTP ${it.code} ${it.body?.string().orEmpty()}") }
            }
        })
    }
}
