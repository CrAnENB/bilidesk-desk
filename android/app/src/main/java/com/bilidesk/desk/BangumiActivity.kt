package com.bilidesk.desk

import android.content.Intent
import android.graphics.Color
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
import androidx.appcompat.app.AppCompatActivity
import coil.load

/** PGC bangumi list; tapping an item opens its episode list. */
class BangumiActivity : AppCompatActivity() {
    private lateinit var list: LinearLayout
    private lateinit var status: TextView
    private lateinit var progress: ProgressBar
    private lateinit var nextBtn: Button
    private var page = 1
    private var hasNext = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        BiliClient.init(this)
        title = "番剧"

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.WHITE)
            fitsSystemWindows = true
        }
        setContentView(root)

        progress = ProgressBar(this).apply { visibility = View.GONE }
        root.addView(progress, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { gravity = Gravity.CENTER_HORIZONTAL })

        status = TextView(this).apply {
            textSize = 14f
            setTextColor(Color.parseColor("#666666"))
            setPadding(dp(16), dp(8), dp(16), dp(8))
        }
        root.addView(status)

        val scroll = ScrollView(this)
        list = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(12), 0, dp(12), dp(20))
        }
        scroll.addView(list)
        root.addView(scroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        nextBtn = Button(this).apply {
            text = "下一页"
            isAllCaps = false
            setOnClickListener { load(page + 1) }
            visibility = View.GONE
        }
        root.addView(nextBtn, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { setMargins(dp(12), 0, dp(12), dp(12)) })

        load(1)
    }

    private fun load(target: Int) {
        progress.visibility = View.VISIBLE
        status.visibility = View.GONE
        nextBtn.visibility = View.GONE
        BiliClient.bangumiList(target) { result, error ->
            progress.visibility = View.GONE
            if (error != null || result == null) {
                status.text = "加载失败：${error ?: "未知错误"}"
                status.visibility = View.VISIBLE
                return@bangumiList
            }
            page = target
            hasNext = result.hasNext
            render(result.items)
            nextBtn.visibility = if (hasNext) View.VISIBLE else View.GONE
        }
    }

    private fun render(items: List<BangumiItem>) {
        list.removeAllViews()
        if (items.isEmpty()) {
            status.text = "暂时没有番剧"
            status.visibility = View.VISIBLE
            return
        }
        for (item in items) {
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                setPadding(0, dp(8), 0, dp(8))
                setOnClickListener { openDetail(item.seasonId) }
            }
            row.addView(ImageView(this).apply {
                scaleType = ImageView.ScaleType.CENTER_CROP
                setBackgroundColor(Color.parseColor("#EEEEEE"))
                load(item.cover)
            }, LinearLayout.LayoutParams(dp(110), dp(76)))

            val col = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(dp(10), 0, 0, 0)
            }
            col.addView(TextView(this).apply {
                text = item.title
                textSize = 14f
                setTextColor(Color.BLACK)
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
            })
            val meta = buildString {
                if (item.score.isNotEmpty()) append("评分 ${item.score}  ")
                append(if (item.isFinish) "已完结" else "连载中")
                if (item.indexShow.isNotEmpty()) append("  ${item.indexShow}")
            }
            col.addView(TextView(this).apply {
                text = meta
                textSize = 11f
                setTextColor(Color.parseColor("#888888"))
                setPadding(0, dp(4), 0, 0)
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
            })
            row.addView(col, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            list.addView(row)
            list.addView(View(this).apply { setBackgroundColor(Color.parseColor("#EEEEEE")) },
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1)))
        }
    }

    private fun openDetail(seasonId: Long) {
        progress.visibility = View.VISIBLE
        BiliClient.bangumiDetail(seasonId) { detail, error ->
            progress.visibility = View.GONE
            if (error != null || detail == null) {
                status.text = "加载详情失败：${error ?: "未知错误"}"
                status.visibility = View.VISIBLE
                return@bangumiDetail
            }
            val episodes = detail.episodes
                .filter { it.bvid.isNotEmpty() && it.cid > 0 }
                .map { EpisodeEntry(it.bvid, it.cid, it.title, it.durationSec, "") }
            if (episodes.isEmpty()) {
                status.text = "这部番剧暂时没有可播放的选集"
                status.visibility = View.VISIBLE
                return@bangumiDetail
            }
            startActivity(
                Intent(this, EpisodeListActivity::class.java)
                    .putExtra("title", detail.title)
                    .putExtra("episodes", ArrayList(episodes))
            )
        }
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()
}
