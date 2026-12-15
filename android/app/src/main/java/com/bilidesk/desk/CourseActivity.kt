package com.bilidesk.desk

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity

/** Opens a creator series (UGC course) by the BV id of any video inside it. */
class CourseActivity : AppCompatActivity() {
    private lateinit var input: EditText
    private lateinit var status: TextView
    private lateinit var progress: ProgressBar

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        BiliClient.init(this)
        title = "课程合集"

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.WHITE)
            fitsSystemWindows = true
            setPadding(dp(16), dp(20), dp(16), dp(16))
        }
        setContentView(root)

        root.addView(TextView(this).apply {
            text = "输入合集里任意一个视频的 BV 号，查看整套课程"
            textSize = 14f
            setTextColor(Color.parseColor("#666666"))
        })

        input = EditText(this).apply {
            hint = "例如 BV1UbmgBFExH"
            isSingleLine = true
            inputType = InputType.TYPE_CLASS_TEXT
        }
        root.addView(input, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = dp(12) })

        root.addView(Button(this).apply {
            text = "查看合集"
            isAllCaps = false
            setOnClickListener { submit() }
        }, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = dp(8) })

        progress = ProgressBar(this).apply { visibility = View.GONE }
        root.addView(progress, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply {
            gravity = Gravity.CENTER_HORIZONTAL
            topMargin = dp(16)
        })

        status = TextView(this).apply {
            textSize = 13f
            setTextColor(Color.parseColor("#888888"))
            setPadding(0, dp(12), 0, 0)
        }
        root.addView(status)

        intent.getStringExtra("bvid")?.let { bvid ->
            if (bvid.isNotEmpty()) {
                input.setText(bvid)
                submit()
            }
        }
    }

    private fun submit() {
        val text = input.text.toString().trim()
        if (text.isEmpty()) {
            status.text = "请先输入 BV 号"
            return
        }
        progress.visibility = View.VISIBLE
        status.text = "加载中…"
        BiliClient.course(text) { info, error ->
            progress.visibility = View.GONE
            if (error != null) {
                status.text = "加载失败：$error"
                return@course
            }
            if (info == null) {
                status.text = "这个视频不属于任何合集"
                return@course
            }
            val episodes = info.episodes
                .filter { it.bvid.isNotEmpty() && it.cid > 0 }
                .map { EpisodeEntry(it.bvid, it.cid, it.title, it.durationSec, it.cover) }
            if (episodes.isEmpty()) {
                status.text = "这个合集暂时没有可播放的选集"
                return@course
            }
            startActivity(
                Intent(this, EpisodeListActivity::class.java)
                    .putExtra("title", info.title)
                    .putExtra("episodes", ArrayList(episodes))
            )
        }
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()
}
