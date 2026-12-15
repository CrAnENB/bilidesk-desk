package com.bilidesk.desk

import android.graphics.Color
import android.os.Bundle
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.ui.AspectRatioFrameLayout
import androidx.media3.ui.PlayerView

/** Native ExoPlayer playback with muxed MP4 stream, danmaku overlay and quality switch. */
class PlayerActivity : AppCompatActivity() {
    private lateinit var bvid: String
    private var cid: Long = 0L
    private var title: String = ""
    private var durationSec: Long = 0L

    private var player: ExoPlayer? = null
    private lateinit var playerView: PlayerView
    private lateinit var danmakuView: DanmakuView
    private lateinit var loading: ProgressBar
    private lateinit var errorView: TextView
    private lateinit var qualityBtn: Button
    private lateinit var danmakuBtn: Button

    private var qualities: List<Int> = emptyList()
    private var selectedQn = 80
    private var pendingResumeMs = 0L

    private val listener = object : Player.Listener {
        override fun onPlaybackStateChanged(state: Int) {
            if (state == Player.STATE_READY) {
                loading.visibility = View.GONE
            }
        }

        override fun onPlayerError(error: PlaybackException) {
            loading.visibility = View.GONE
            showError(error.message ?: "播放失败")
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        BiliClient.init(this)
        bvid = intent.getStringExtra("bvid") ?: ""
        cid = intent.getLongExtra("cid", 0L)
        title = intent.getStringExtra("title") ?: ""
        durationSec = intent.getLongExtra("duration", 0L)
        if (bvid.isEmpty() || cid <= 0L) {
            finish()
            return
        }

        val root = FrameLayout(this).apply { setBackgroundColor(Color.BLACK) }
        setContentView(root)

        playerView = PlayerView(this).apply {
            useController = true
            resizeMode = AspectRatioFrameLayout.RESIZE_MODE_FIT
            keepScreenOn = true
            setBackgroundColor(Color.BLACK)
        }
        root.addView(playerView, FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT
        ))

        danmakuView = DanmakuView(this)
        root.addView(danmakuView, FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT
        ))

        // Top overlay bar
        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(8), dp(8), dp(8), dp(8))
            setBackgroundColor(Color.parseColor("#66000000"))
        }
        topBar.addView(Button(this).apply {
            text = "←"
            isAllCaps = false
            setOnClickListener { finish() }
        })
        topBar.addView(TextView(this).apply {
            text = title
            textSize = 14f
            setTextColor(Color.WHITE)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            setPadding(dp(6), 0, dp(6), 0)
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        danmakuBtn = Button(this).apply {
            text = "弹幕"
            isAllCaps = false
            setOnClickListener {
                danmakuView.danmakuEnabled = !danmakuView.danmakuEnabled
                danmakuBtn.text = if (danmakuView.danmakuEnabled) "弹幕" else "弹幕关"
            }
        }
        topBar.addView(danmakuBtn)
        qualityBtn = Button(this).apply {
            text = "画质"
            isAllCaps = false
            setOnClickListener { chooseQuality() }
        }
        topBar.addView(qualityBtn)
        root.addView(topBar, FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { gravity = Gravity.TOP })

        loading = ProgressBar(this).apply { visibility = View.GONE }
        root.addView(loading, FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { gravity = Gravity.CENTER })

        errorView = TextView(this).apply {
            textSize = 14f
            setTextColor(Color.WHITE)
            gravity = Gravity.CENTER
            setPadding(dp(24), dp(16), dp(24), dp(16))
            setBackgroundColor(Color.parseColor("#99000000"))
            visibility = View.GONE
            setOnClickListener { loadStream(selectedQn, pendingResumeMs) }
        }
        root.addView(errorView, FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { gravity = Gravity.CENTER })

        createPlayer()
        loadStream(80, 0L)
        loadDanmaku()
    }

    private fun createPlayer() {
        val headers = HashMap<String, String>()
        headers["Referer"] = "https://www.bilibili.com/"
        headers["User-Agent"] = BiliHTTP.userAgent
        val cookie = BiliClient.cookie()
        if (cookie.isNotEmpty()) headers["Cookie"] = cookie

        val httpFactory = DefaultHttpDataSource.Factory()
            .setDefaultRequestProperties(headers)
            .setAllowCrossProtocolRedirects(true)
        val dataSourceFactory = DefaultDataSource.Factory(this, httpFactory)
        val exo = ExoPlayer.Builder(this)
            .setMediaSourceFactory(DefaultMediaSourceFactory(dataSourceFactory))
            .build()
        exo.addListener(listener)
        player = exo
        playerView.player = exo
        danmakuView.positionProvider = { exo.currentPosition }
    }

    private fun loadStream(qn: Int, resumeMs: Long) {
        loading.visibility = View.VISIBLE
        errorView.visibility = View.GONE
        pendingResumeMs = resumeMs
        BiliClient.playUrlMuxed(bvid, cid, qn) { result, error ->
            if (error != null || result == null) {
                loading.visibility = View.GONE
                showError("获取播放地址失败：${error ?: "未知错误"}")
                return@playUrlMuxed
            }
            qualities = result.qualities
            selectedQn = result.quality
            qualityBtn.text = Format.quality(selectedQn)
            val exo = player ?: return@playUrlMuxed
            if (result.videoUrl.isEmpty()) {
                loading.visibility = View.GONE
                showError("没有可用的播放地址")
                return@playUrlMuxed
            }
            errorView.visibility = View.GONE
            exo.setMediaItem(MediaItem.fromUri(result.videoUrl))
            exo.prepare()
            if (resumeMs > 0L) exo.seekTo(resumeMs)
            exo.playWhenReady = true
        }
    }

    private fun loadDanmaku() {
        BiliClient.danmaku(cid, durationSec.toInt()) { list, _ ->
            if (list != null) danmakuView.setData(list)
        }
    }

    private fun chooseQuality() {
        if (qualities.isEmpty()) return
        val labels = qualities.map { Format.quality(it) }.toTypedArray()
        val checked = qualities.indexOf(selectedQn)
        AlertDialog.Builder(this)
            .setTitle("选择画质")
            .setSingleChoiceItems(labels, checked) { dialog, which ->
                dialog.dismiss()
                val qn = qualities[which]
                if (qn != selectedQn) {
                    val pos = player?.currentPosition ?: 0L
                    loadStream(qn, pos)
                }
            }
            .show()
    }

    private fun showError(message: String) {
        errorView.text = "$message\n点击重试"
        errorView.visibility = View.VISIBLE
    }

    override fun onPause() {
        super.onPause()
        player?.pause()
    }

    override fun onDestroy() {
        player?.release()
        player = null
        playerView.player = null
        super.onDestroy()
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()
}
