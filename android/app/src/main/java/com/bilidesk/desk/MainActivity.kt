package com.bilidesk.desk

import android.os.Bundle
import android.view.ViewGroup
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity

/** Minimal demo shell: exercises the Rust core through JNI, no playback UI. */
class MainActivity : AppCompatActivity() {
    private lateinit var output: TextView
    private var client: Long = 0L

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val scroll = ScrollView(this)
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(32, 32, 32, 32)
        }
        scroll.addView(root, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
        setContentView(scroll)

        output = TextView(this).apply { textSize = 13f }
        root.addView(output)

        root.addView(button("1. Core version / BV↔AV / quality / WBI vector") { runSelfTest() })
        root.addView(button("2. Parse BV from text") {
            BilideskNative.background(
                { BilideskNative.extractBvid("看看这个 https://www.bilibili.com/video/BV17x411w7KC?p=1") },
                { show(it) }
            )
        })
        root.addView(button("3. Danmaku XML → JSON") {
            val xml = "<i><d p=\"1.5,1,25,16777215,0,0,0,0\">前方高能</d></i>"
            BilideskNative.background({ BilideskNative.danmakuXmlToJson(xml) }, { show(it) })
        })
        root.addView(button("4. Subtitle JSON → SRT") {
            val json = "{\"body\":[{\"from\":0,\"to\":1.5,\"content\":\"hi\"}]}"
            BilideskNative.background({ BilideskNative.subtitleToSrt(json) }, { show(it) })
        })
        root.addView(button("5. Network: view(BV17x411w7KC) [requires INTERNET]") {
            BilideskNative.background({
                if (client == 0L) client = BilideskNative.clientNew()
                BilideskNative.viewJson(client, "BV17x411w7KC")
            }, { show(it) })
        })
        root.addView(button("6. Network: search(bilibili) [requires INTERNET]") {
            BilideskNative.background({
                if (client == 0L) client = BilideskNative.clientNew()
                BilideskNative.searchJson(client, "bilibili", 1)
            }, { show(it) })
        })

        show("Rust core: ${BilideskNative.version()}\nTap a button to exercise the native library.")
    }

    private fun button(label: String, action: () -> Unit): Button =
        Button(this).apply {
            text = label
            isAllCaps = false
            setOnClickListener { action() }
        }

    private fun show(text: String) {
        output.text = "RESULT:\n$text"
    }

    private fun runSelfTest() {
        BilideskNative.background({
            val bv = BilideskNative.avToBv(2)
            val aid = BilideskNative.bvToAv("BV17x411w7KC")
            val qn = BilideskNative.qualityLabel(80)
            val mixin = BilideskNative.wbiMixinKey(
                "7cd084941338484aae1ad9425b84077c", "4932caff0ff746eab6f01bf08b70ac45")
            buildString {
                appendLine("core   = ${BilideskNative.version()}")
                appendLine("av2bv  = $bv (expect BV1xx411c7mD)")
                appendLine("bv2av  = $aid (expect 170001)")
                appendLine("qn=80  = $qn (expect 1080P)")
                appendLine("mixin  = $mixin (expect ea1db124af3c7062474693fa704f4ff8)")
            }
        }, { show(it) })
    }

    override fun onDestroy() {
        if (client != 0L) {
            BilideskNative.clientFree(client)
            client = 0L
        }
        super.onDestroy()
    }
}
