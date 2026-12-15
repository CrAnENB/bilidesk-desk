package com.bilidesk.desk

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.net.Uri
import android.os.Bundle
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import coil.load

/** Video detail: metadata, part selection, entry to the player. */
class VideoActivity : AppCompatActivity() {
    private lateinit var bvid: String
    private var info: VideoInfo? = null
    private var pageIndex = 0

    private lateinit var content: LinearLayout
    private lateinit var loading: ProgressBar
    private lateinit var errorView: TextView
    private lateinit var pageBtn: Button

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        BiliClient.init(this)
        bvid = intent.getStringExtra("bvid") ?: ""
        if (bvid.isEmpty()) {
            finish()
            return
        }

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.WHITE)
            fitsSystemWindows = true
        }
        setContentView(root)

        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(8), dp(8), dp(12), dp(4))
        }
        header.addView(Button(this).apply {
            text = "←"
            isAllCaps = false
            setOnClickListener { finish() }
        })
        header.addView(TextView(this).apply {
            text = "视频详情"
            textSize = 18f
            setTypeface(typeface, Typeface.BOLD)
            setTextColor(Color.BLACK)
        })
        root.addView(header)

        loading = ProgressBar(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply { gravity = Gravity.CENTER_HORIZONTAL }
        }
        root.addView(loading)

        errorView = TextView(this).apply {
            textSize = 14f
            gravity = Gravity.CENTER
            setTextColor(Color.parseColor("#666666"))
            setPadding(dp(24), dp(30), dp(24), dp(8))
            visibility = View.GONE
            setOnClickListener { load() }
        }
        root.addView(errorView)

        val scroll = ScrollView(this)
        content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
            setPadding(0, 0, 0, dp(24))
        }
        scroll.addView(content)
        root.addView(scroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        load()
    }

    private fun load() {
        loading.visibility = View.VISIBLE
        errorView.visibility = View.GONE
        content.visibility = View.GONE
        BiliClient.view(bvid) { data, error ->
            loading.visibility = View.GONE
            if (error != null || data == null) {
                errorView.text = "加载失败：${error ?: "未知错误"}\n点击重试"
                errorView.visibility = View.VISIBLE
                return@view
            }
            info = data
            pageIndex = 0
            render(data)
        }
    }

    private fun render(data: VideoInfo) {
        content.removeAllViews()
        content.visibility = View.VISIBLE

        val cover = ImageView(this).apply {
            scaleType = ImageView.ScaleType.CENTER_CROP
            setBackgroundColor(Color.parseColor("#EEEEEE"))
            load(data.pic)
        }
        val coverHeight = resources.displayMetrics.widthPixels * 9 / 16
        content.addView(cover, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, coverHeight))

        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(14), dp(12), dp(14), 0)
        }
        content.addView(body)

        body.addView(TextView(this).apply {
            text = data.title
            textSize = 17f
            setTypeface(typeface, Typeface.BOLD)
            setTextColor(Color.BLACK)
        })
        body.addView(TextView(this).apply {
            text = data.ownerName
            textSize = 13f
            setTextColor(Color.parseColor("#D95A8A"))
            setPadding(0, dp(6), 0, 0)
        })
        body.addView(TextView(this).apply {
            text = "播放 ${Format.count(data.view)}   弹幕 ${Format.count(data.danmaku)}   点赞 ${Format.count(data.like)}   投币 ${Format.count(data.coin)}   收藏 ${Format.count(data.favorite)}"
            textSize = 12f
            setTextColor(Color.parseColor("#666666"))
            setPadding(0, dp(6), 0, 0)
        })

        if (data.pages.size > 1) {
            pageBtn = Button(this).apply {
                isAllCaps = false
                setOnClickListener { choosePage(data) }
            }
            body.addView(pageBtn, LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = dp(8) })
            updatePageButton(data)
        }

        body.addView(Button(this).apply {
            text = "▶ 播放视频"
            textSize = 16f
            isAllCaps = false
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.parseColor("#FA73AD"))
            setOnClickListener { openPlayer(data) }
        }, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = dp(12) })

        val actions = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(8), 0, 0)
        }
        actions.addView(Button(this).apply {
            text = "复制链接"
            isAllCaps = false
            setOnClickListener {
                val url = "https://www.bilibili.com/video/${data.bvid}"
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                cm.setPrimaryClip(ClipData.newPlainText("bilibili", url))
                Toast.makeText(this@VideoActivity, "链接已复制", Toast.LENGTH_SHORT).show()
            }
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        actions.addView(Button(this).apply {
            text = "浏览器打开"
            isAllCaps = false
            setOnClickListener {
                val url = "https://www.bilibili.com/video/${data.bvid}"
                startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
            }
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        body.addView(actions)

        if (data.desc.isNotBlank()) {
            body.addView(TextView(this).apply {
                text = data.desc
                textSize = 13f
                setTextColor(Color.parseColor("#555555"))
                maxLines = 4
                ellipsize = TextUtils.TruncateAt.END
                setPadding(0, dp(10), 0, 0)
            })
        }
    }

    private fun updatePageButton(data: VideoInfo) {
        val page = data.pages.getOrNull(pageIndex) ?: return
        pageBtn.text = "P${page.page}  ${page.part}  (${Format.duration(page.duration)})  ▾"
    }

    private fun choosePage(data: VideoInfo) {
        val labels = data.pages.map { "P${it.page}  ${it.part}  (${Format.duration(it.duration)})" }.toTypedArray()
        AlertDialog.Builder(this)
            .setTitle("选择分P")
            .setSingleChoiceItems(labels, pageIndex) { dialog, which ->
                pageIndex = which
                updatePageButton(data)
                dialog.dismiss()
            }
            .show()
    }

    private fun openPlayer(data: VideoInfo) {
        val page = data.pages.getOrNull(pageIndex)
        val cid = page?.cid ?: data.cid
        val title = if (page != null && page.part.isNotBlank()) "P${page.page} ${page.part}" else data.title
        val duration = if (page != null && page.duration > 0) page.duration else data.duration
        startActivity(
            Intent(this, PlayerActivity::class.java)
                .putExtra("bvid", data.bvid)
                .putExtra("cid", cid)
                .putExtra("title", title)
                .putExtra("duration", duration)
        )
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()
}
