package com.fortis.mobile.service

import android.content.Context
import com.fortis.mobile.backup.BackupRequests
import com.fortis.mobile.data.Device
import com.fortis.mobile.sudo.SudoRequests
import org.json.JSONObject

/**
 * The requests a laptop sends the phone (api §4), handled the same whether they came over the
 * events stream or a wake-up push (architecture §5.11). Each handler ignores a request it
 * already shows, so getting both copies is harmless. Call on the main thread with a verified
 * message.
 */
object EventDispatch {
    fun handle(context: Context, laptop: Device, m: JSONObject) {
        val app = context.applicationContext
        when (m.optString("type")) {
            "sudo_request" -> SudoRequests.show(app, laptop, m)
            "sudo_cancelled" -> SudoRequests.cancel(app, m.optString("request_id"))
            "backup_request" -> BackupRequests.show(app, laptop, m)
        }
    }
}
