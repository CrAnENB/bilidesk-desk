package com.bilidesk.desk

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.util.TypedValue
import android.view.Choreographer
import android.view.View

/** Scrolling danmaku overlay drawn on top of the player surface. */
class DanmakuView(context: Context) : View(context) {
    private class Flight(
        val dm: RawDanmaku,
        val lane: Int,
        val start: Double,
        val duration: Double,
        val width: Float,
        val color: Int,
    )

    private val data = ArrayList<RawDanmaku>()
    private val flights = ArrayList<Flight>()
    private val laneCount = 6
    private val laneFree = DoubleArray(laneCount)
    private var cursor = 0
    private var nextLane = 0
    private var nextStaticLane = 0
    private var lastPosition = -1.0

    var positionProvider: (() -> Long)? = null
    var danmakuEnabled = true
        set(value) {
            field = value
            if (!value) flights.clear()
        }

    private val textPx = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 15f, resources.displayMetrics)
    private val laneHeight = textPx * 1.72f

    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = textPx
        typeface = Typeface.DEFAULT_BOLD
    }
    private val shadowPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = textPx
        typeface = Typeface.DEFAULT_BOLD
        color = Color.BLACK
        alpha = 200
    }

    private val frameCallback = object : Choreographer.FrameCallback {
        override fun doFrame(frameTimeNanos: Long) {
            if (!isAttachedToWindow) return
            advance()
            invalidate()
            Choreographer.getInstance().postFrameCallback(this)
        }
    }

    fun setData(list: List<RawDanmaku>) {
        data.clear()
        data.addAll(list.sortedBy { it.time })
        flights.clear()
        cursor = 0
        lastPosition = -1.0
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        Choreographer.getInstance().postFrameCallback(frameCallback)
    }

    override fun onDetachedFromWindow() {
        super.onDetachedFromWindow()
        Choreographer.getInstance().removeFrameCallback(frameCallback)
    }

    private fun advance() {
        val posMs = positionProvider?.invoke() ?: return
        val t = posMs / 1000.0
        if (!danmakuEnabled) {
            lastPosition = t
            return
        }
        if (lastPosition < 0 || t < lastPosition - 0.5 || t > lastPosition + 2.0) {
            lastPosition = t
            flights.clear()
            realign(t)
            return
        }
        lastPosition = t
        if (flights.isNotEmpty()) {
            flights.removeAll { t > it.start + it.duration + 0.25 || t < it.start - 0.5 }
        }
        if (data.isEmpty()) return
        while (cursor < data.size && data[cursor].time <= t) {
            val dm = data[cursor]
            cursor++
            if (t - dm.time > 1.5) continue
            spawn(dm, t)
        }
    }

    private fun realign(t: Double) {
        cursor = data.indexOfFirst { it.time > t }.let { if (it < 0) data.size else it }
    }

    private fun spawn(dm: RawDanmaku, now: Double) {
        if (flights.size >= 50) return
        val text = dm.text.trim()
        if (text.isEmpty()) return
        val mode = if (dm.mode == 4 || dm.mode == 5) dm.mode else 1
        val width = paint.measureText(text)
        val lane: Int
        if (mode == 4 || mode == 5) {
            lane = nextStaticLane % laneCount
            nextStaticLane++
        } else {
            var picked = -1
            for (i in 0 until laneCount) {
                if (laneFree[i] <= now) {
                    picked = i
                    break
                }
            }
            if (picked < 0) {
                picked = nextLane % laneCount
                nextLane++
            }
            lane = picked
            laneFree[lane] = now + 1.8
        }
        val seconds = if (mode == 1) 8.0 else 4.0
        flights.add(Flight(dm, lane, now, seconds, width, 0xFF000000.toInt() or (dm.color and 0xFFFFFF)))
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        if (flights.isEmpty()) return
        val t = (positionProvider?.invoke() ?: 0L) / 1000.0
        val w = width.toFloat()
        val h = height.toFloat()
        val videoHeight = minOf(h, w * 9f / 16f)
        val top = (h - videoHeight) / 2f
        for (f in flights) {
            val x: Float
            val baseline: Float
            if (f.dm.mode == 4 || f.dm.mode == 5) {
                x = (w - f.width) / 2f
                baseline = if (f.dm.mode == 4) {
                    top + videoHeight - 22f - f.lane * laneHeight
                } else {
                    top + 18f + f.lane * laneHeight + textPx
                }
            } else {
                val progress = ((t - f.start) / f.duration).coerceIn(0.0, 1.0).toFloat()
                x = w - progress * (w + f.width)
                baseline = top + 24f + f.lane * laneHeight + textPx
            }
            paint.color = f.color
            canvas.drawText(f.dm.text, x + 1.5f, baseline + 1.5f, shadowPaint)
            canvas.drawText(f.dm.text, x, baseline, paint)
        }
    }
}
