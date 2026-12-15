package com.bilidesk.desk

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.text.TextUtils
import android.view.View
import android.view.ViewGroup
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import coil.load

/** Shared episode picker for bangumi and creator series. */
class EpisodeListActivity : AppCompatActivity() {
    @Suppress("UNCHECKED_CAST")
    private val episodes: List<EpisodeEntry> by lazy {
        (intent.getSerializableExtra("episodes") as? ArrayList<EpisodeEntry>) ?: arrayListOf()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        BiliClient.init(this)
        title = intent.getStringExtra("title") ?: "选集"

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.WHITE)
            fitsSystemWindows = true
        }
        setContentView(root)

        root.addView(TextView(this).apply {
            text = "共 ${episodes.size} 集 · 点选观看"
            textSize = 13f
            setTextColor(Color.parseColor("#666666"))
            setPadding(dp(16), dp(10), dp(16), dp(4))
        })

        val scroll = ScrollView(this)
        val list = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(12), dp(4), dp(12), dp(20))
        }
        scroll.addView(list)
        root.addView(scroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        for ((index, ep) in episodes.withIndex()) {
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                setPadding(0, dp(6), 0, dp(6))
                setOnClickListener {
                    startActivity(Intent(this@EpisodeListActivity, PlayerActivity::class.java)
                        .putExtra("bvid", ep.bvid)
                        .putExtra("cid", ep.cid)
                        .putExtra("title", ep.title)
                        .putExtra("duration", ep.durationSec))
                }
            }
            row.addView(ImageView(this).apply {
                scaleType = ImageView.ScaleType.CENTER_CROP
                setBackgroundColor(Color.parseColor("#EEEEEE"))
                if (ep.cover.isNotEmpty()) load(ep.cover)
            }, LinearLayout.LayoutParams(dp(100), dp(62)))

            val col = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(dp(10), 0, 0, 0)
            }
            col.addView(TextView(this).apply {
                text = if (ep.title.isEmpty()) "第 ${index + 1} 集" else "${index + 1}. ${ep.title}"
                textSize = 14f
                setTextColor(Color.BLACK)
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
            })
            if (ep.durationSec > 0) {
                col.addView(TextView(this).apply {
                    text = Format.duration(ep.durationSec)
                    textSize = 11f
                    setTextColor(Color.parseColor("#999999"))
                    setPadding(0, dp(3), 0, 0)
                })
            }
            row.addView(col, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            list.addView(row)
            list.addView(View(this).apply { setBackgroundColor(Color.parseColor("#EEEEEE")) },
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1)))
        }
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()
}
