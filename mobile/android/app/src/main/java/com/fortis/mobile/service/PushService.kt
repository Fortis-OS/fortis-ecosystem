package com.fortis.mobile.service

import android.os.Handler
import android.os.Looper
import android.util.Log
import com.fortis.mobile.data.DeviceRepository
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * Wake-up push (architecture §5.11). On XOS the app is frozen in the background and the events
 * socket is dead; an FCM data message unfreezes it for about 5 s. The message carries the same
 * signed frame as the events stream, so this only verifies it against a paired laptop's key and
 * posts the notification: no network, nothing slow, nothing runs without the user's tap.
 */
class PushService : FirebaseMessagingService() {
    override fun onMessageReceived(message: RemoteMessage) {
        val frame = message.data["frame"] ?: return
        val laptops = DeviceRepository.get(this).devices.value
        for (laptop in laptops) {
            val msg = EventFrames.verify(laptop.agentPubkey, frame) ?: continue
            Log.i(TAG, "push ${msg.optString("type")} from ${laptop.name} (priority ${message.priority})")
            // Same thread as the events stream handlers; wait so the notification is posted
            // before this returns and the OS may freeze the app again.
            val done = CountDownLatch(1)
            Handler(Looper.getMainLooper()).post {
                try { EventDispatch.handle(this, laptop, msg) } finally { done.countDown() }
            }
            done.await(2, TimeUnit.SECONDS)
            return
        }
        Log.w(TAG, "push dropped: not signed by a paired laptop")
    }

    override fun onNewToken(token: String) {
        PushTokens.registerAll(this, token)
    }

    private companion object {
        const val TAG = "FortisPush"
    }
}
