package com.bilidesk.desk

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter

/** QR-code login (same core calls as the Swift client). */
class LoginActivity : AppCompatActivity() {
    private lateinit var status: TextView
    private lateinit var qrView: ImageView
    private lateinit var refresh: Button
    private lateinit var logout: Button
    private lateinit var progress: ProgressBar

    private val handler = Handler(Looper.getMainLooper())
    private var active = true
    private var polling = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        BiliClient.init(this)

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setBackgroundColor(Color.WHITE)
            fitsSystemWindows = true
            setPadding(dp(24), dp(24), dp(24), dp(24))
        }
        setContentView(root)

        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, 0, 0, dp(16))
        }
        header.addView(Button(this).apply {
            text = "←"
            isAllCaps = false
            setOnClickListener { finish() }
        })
        header.addView(TextView(this).apply {
            text = "B 站账号"
            textSize = 18f
            setTypeface(typeface, Typeface.BOLD)
            setTextColor(Color.BLACK)
        })
        root.addView(header, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ))

        progress = ProgressBar(this)
        root.addView(progress)

        qrView = ImageView(this).apply {
            adjustViewBounds = true
            scaleType = ImageView.ScaleType.FIT_CENTER
            visibility = View.GONE
        }
        root.addView(qrView, LinearLayout.LayoutParams(dp(240), dp(240)))

        status = TextView(this).apply {
            textSize = 14f
            setTextColor(Color.parseColor("#555555"))
            gravity = Gravity.CENTER
            setPadding(0, dp(12), 0, dp(8))
        }
        root.addView(status)

        refresh = Button(this).apply {
            text = "刷新二维码"
            isAllCaps = false
            visibility = View.GONE
            setOnClickListener { start() }
        }
        root.addView(refresh)

        logout = Button(this).apply {
            text = "退出登录"
            isAllCaps = false
            visibility = View.GONE
            setOnClickListener {
                BiliClient.logout()
                start()
            }
        }
        root.addView(logout)

        start()
    }

    override fun onDestroy() {
        active = false
        handler.removeCallbacksAndMessages(null)
        super.onDestroy()
    }

    private fun start() {
        if (!active) return
        if (BiliClient.cookie().isNotEmpty()) {
            polling = false
            progress.visibility = View.GONE
            qrView.visibility = View.GONE
            refresh.visibility = View.GONE
            logout.visibility = View.VISIBLE
            status.text = "已登录，可播放更高画质"
            return
        }
        logout.visibility = View.GONE
        refresh.visibility = View.GONE
        qrView.visibility = View.GONE
        progress.visibility = View.VISIBLE
        status.text = "正在获取二维码…"
        BiliClient.qrGenerate { info, error ->
            if (!active) return@qrGenerate
            progress.visibility = View.GONE
            if (error != null || info == null) {
                status.text = "获取二维码失败：${error ?: "未知错误"}"
                refresh.visibility = View.VISIBLE
                return@qrGenerate
            }
            qrView.setImageBitmap(qrBitmap(info.url, 480))
            qrView.visibility = View.VISIBLE
            status.text = "请使用哔哩哔哩 App 扫码登录"
            polling = true
            poll(info.qrcodeKey)
        }
    }

    private fun poll(key: String) {
        if (!active || !polling) return
        handler.postDelayed({
            if (!active || !polling) return@postDelayed
            BiliClient.qrPoll(key) { res, error ->
                if (!active || !polling) return@qrPoll
                if (error != null || res == null) {
                    poll(key)
                    return@qrPoll
                }
                when (res.state) {
                    "success" -> {
                        polling = false
                        val cookie = res.cookie
                        if (!cookie.isNullOrEmpty()) {
                            BiliClient.saveCookie(cookie)
                            status.text = "登录成功"
                            start()
                        } else {
                            status.text = "登录成功但未返回凭据"
                            refresh.visibility = View.VISIBLE
                        }
                    }
                    "scanned" -> {
                        status.text = "已扫码，请在手机上确认登录"
                        poll(key)
                    }
                    "expired" -> {
                        polling = false
                        status.text = "二维码已过期，点击刷新"
                        refresh.visibility = View.VISIBLE
                    }
                    "failed" -> {
                        polling = false
                        status.text = res.message ?: "登录失败，请刷新重试"
                        refresh.visibility = View.VISIBLE
                    }
                    else -> poll(key)
                }
            }
        }, 2000)
    }

    private fun qrBitmap(text: String, size: Int): Bitmap {
        val matrix = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, size, size)
        val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        for (x in 0 until size) {
            for (y in 0 until size) {
                bitmap.setPixel(x, y, if (matrix[x, y]) Color.BLACK else Color.WHITE)
            }
        }
        return bitmap
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()
}
