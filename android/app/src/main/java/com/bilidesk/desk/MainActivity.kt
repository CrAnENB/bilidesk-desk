package com.bilidesk.desk

import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
import android.text.InputType
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.EditText
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import coil.load

/** Home: search videos or open a pasted BV id / link. */
class MainActivity : AppCompatActivity() {
    private lateinit var query: EditText
    private lateinit var results: LinearLayout
    private lateinit var emptyView: TextView
    private lateinit var progress: ProgressBar
    private lateinit var loginBtn: Button

    private val hotWords = listOf("Rust", "SwiftUI", "原神", "黑神话悟空", "音乐", "纪录片")

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        BiliClient.init(this)

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.WHITE)
            fitsSystemWindows = true
        }
        setContentView(root)

        // Header
        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(16), dp(12), dp(16), dp(4))
        }
        header.addView(TextView(this).apply {
            text = "BiliDesk"
            textSize = 22f
            setTypeface(typeface, Typeface.BOLD)
            setTextColor(Color.BLACK)
        })
        header.addView(View(this), LinearLayout.LayoutParams(0, 1, 1f))
        header.addView(Button(this).apply {
            text = "番剧"
            isAllCaps = false
            setOnClickListener { startActivity(Intent(this@MainActivity, BangumiActivity::class.java)) }
        })
        header.addView(Button(this).apply {
            text = "课程"
            isAllCaps = false
            setOnClickListener { startActivity(Intent(this@MainActivity, CourseActivity::class.java)) }
        })
        loginBtn = Button(this).apply {
            isAllCaps = false
            setOnClickListener { startActivity(Intent(this@MainActivity, LoginActivity::class.java)) }
        }
        header.addView(loginBtn)
        root.addView(header)

        // Search row
        val searchRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(dp(12), dp(4), dp(12), dp(8))
        }
        query = EditText(this).apply {
            hint = "搜索视频，或粘贴 BV 号 / 链接"
            isSingleLine = true
            inputType = InputType.TYPE_CLASS_TEXT
            imeOptions = EditorInfo.IME_ACTION_SEARCH
            setOnEditorActionListener { _, _, _ ->
                submit()
                true
            }
        }
        searchRow.addView(query, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        searchRow.addView(Button(this).apply {
            text = "搜索"
            isAllCaps = false
            setOnClickListener { submit() }
        })
        root.addView(searchRow)

        // Hot words row
        val hotScroll = HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false }
        val hotRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(dp(12), 0, dp(12), dp(6))
        }
        for (word in hotWords) {
            hotRow.addView(TextView(this).apply {
                text = word
                textSize = 13f
                setTextColor(Color.parseColor("#2B6CB0"))
                setPadding(dp(10), dp(6), dp(10), dp(6))
                setOnClickListener {
                    query.setText(word)
                    submit()
                }
            })
        }
        hotScroll.addView(hotRow)
        root.addView(hotScroll)

        progress = ProgressBar(this).apply {
            visibility = View.GONE
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply { gravity = Gravity.CENTER_HORIZONTAL }
        }
        root.addView(progress)

        emptyView = TextView(this).apply {
            text = "搜索视频开始观看；也可以直接粘贴 BV 号或视频链接"
            textSize = 14f
            gravity = Gravity.CENTER
            setTextColor(Color.parseColor("#666666"))
            setPadding(dp(24), dp(40), dp(24), dp(8))
        }
        root.addView(emptyView)

        val scroll = ScrollView(this)
        results = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(12), 0, dp(12), dp(24))
        }
        scroll.addView(results)
        root.addView(scroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        renderRecent()
    }

    override fun onResume() {
        super.onResume()
        if (::loginBtn.isInitialized) {
            loginBtn.text = if (BiliClient.cookie().isEmpty()) "未登录" else "已登录"
        }
    }

    private fun submit() {
        val text = query.text.toString().trim()
        if (text.isEmpty()) return
        addRecent(text)
        val bvid = BilideskNative.extractBvid(text)
        if (!bvid.isNullOrEmpty()) {
            query.setText("")
            openVideo(bvid)
        } else {
            doSearch(text)
        }
    }

    private fun doSearch(keyword: String) {
        progress.visibility = View.VISIBLE
        emptyView.visibility = View.GONE
        results.removeAllViews()
        BiliClient.search(keyword) { items, error ->
            progress.visibility = View.GONE
            if (error != null) {
                emptyView.text = "搜索失败：$error"
                emptyView.visibility = View.VISIBLE
                return@search
            }
            val list = items ?: emptyList()
            if (list.isEmpty()) {
                emptyView.text = "没有找到相关视频"
                emptyView.visibility = View.VISIBLE
                return@search
            }
            renderResults(list)
        }
    }

    private fun renderResults(items: List<SearchItem>) {
        results.removeAllViews()
        for (item in items) {
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                setPadding(0, dp(8), 0, dp(8))
                setOnClickListener { openVideo(item.bvid) }
            }
            val cover = ImageView(this).apply {
                scaleType = ImageView.ScaleType.CENTER_CROP
                setBackgroundColor(Color.parseColor("#EEEEEE"))
                load(item.cover)
            }
            row.addView(cover, LinearLayout.LayoutParams(dp(140), dp(80)))
            val col = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(dp(10), 0, 0, 0)
            }
            col.addView(TextView(this).apply {
                text = item.title
                textSize = 15f
                setTextColor(Color.BLACK)
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
            })
            col.addView(TextView(this).apply {
                text = item.author
                textSize = 12f
                setTextColor(Color.parseColor("#666666"))
                setPadding(0, dp(4), 0, 0)
            })
            col.addView(TextView(this).apply {
                text = "播放 ${Format.count(item.play)}  ${item.duration}"
                textSize = 11f
                setTextColor(Color.parseColor("#999999"))
                setPadding(0, dp(2), 0, 0)
            })
            row.addView(col, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            results.addView(
                row,
                LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
                )
            )
            results.addView(
                View(this).apply { setBackgroundColor(Color.parseColor("#EEEEEE")) },
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1))
            )
        }
    }

    private fun renderRecent() {
        val list = recentList()
        if (list.isEmpty()) return
        emptyView.text = "最近搜索：${list.joinToString("  /  ")}"
        emptyView.visibility = View.VISIBLE
    }

    private fun addRecent(word: String) {
        val prefs = getSharedPreferences("bilidesk", MODE_PRIVATE)
        val list = recentList().filter { it != word }.toMutableList()
        list.add(0, word)
        prefs.edit().putString("recent", list.take(6).joinToString("\n")).apply()
    }

    private fun recentList(): List<String> {
        val raw = getSharedPreferences("bilidesk", MODE_PRIVATE).getString("recent", "") ?: ""
        return raw.split("\n").filter { it.isNotBlank() }
    }

    private fun openVideo(bvid: String) {
        startActivity(Intent(this, VideoActivity::class.java).putExtra("bvid", bvid))
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()
}
