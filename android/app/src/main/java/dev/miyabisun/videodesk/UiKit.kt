package dev.miyabisun.videodesk

import android.app.Activity
import android.app.UiModeManager
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.media.MediaMetadataRetriever
import android.os.Handler
import android.os.Looper
import android.util.LruCache
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.ArrayAdapter
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.PopupWindow
import android.widget.TextView
import java.util.concurrent.Executors

/** Shared native Android view helpers using video-desk's Sumi / Kinari color resources. */
internal object UiKit {
    val mainHandler = Handler(Looper.getMainLooper())
    val ioExecutor = Executors.newCachedThreadPool()

    fun applyTheme(context: Context, pref: ThemePref) {
        val manager = context.getSystemService(UiModeManager::class.java) ?: return
        val mode = when (pref) {
            ThemePref.AUTO -> UiModeManager.MODE_NIGHT_AUTO
            ThemePref.DARK -> UiModeManager.MODE_NIGHT_YES
            ThemePref.LIGHT -> UiModeManager.MODE_NIGHT_NO
        }
        manager.setApplicationNightMode(mode)
    }

    fun Context.themeLabel(pref: ThemePref): String = when (pref) {
        ThemePref.DARK -> getString(R.string.theme_dark)
        ThemePref.LIGHT -> getString(R.string.theme_light)
        ThemePref.AUTO -> getString(R.string.theme_auto)
    }

    fun Context.themedSpinnerAdapter(items: List<String>): ArrayAdapter<String> =
        object : ArrayAdapter<String>(this, android.R.layout.simple_spinner_item, items) {
            override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
                val tv = (convertView as? TextView) ?: TextView(context).apply {
                    textSize = 15f
                    gravity = Gravity.CENTER_VERTICAL
                    minHeight = dp(32)
                    setPadding(dp(2), dp(4), dp(2), dp(4))
                }
                tv.text = getItem(position).orEmpty()
                tv.setTextColor(context.getColor(R.color.on_surface))
                return tv
            }

            override fun getDropDownView(position: Int, convertView: View?, parent: ViewGroup): View {
                val tv = (convertView as? TextView) ?: TextView(context).apply {
                    textSize = 15f
                    gravity = Gravity.CENTER_VERTICAL
                    minHeight = dp(48)
                    setPadding(dp(16), dp(10), dp(16), dp(10))
                }
                tv.text = getItem(position).orEmpty()
                tv.setTextColor(context.getColor(R.color.on_surface))
                tv.setBackgroundColor(context.getColor(R.color.surface_raised))
                return tv
            }
        }

    fun Context.dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

    fun Context.ripple(maskColor: Int = Color.WHITE): RippleDrawable = RippleDrawable(
        ColorStateList.valueOf(getColor(R.color.border)),
        null,
        ColorDrawable(maskColor),
    )

    fun Context.boxDrawable(
        fillColorRes: Int,
        strokeColorRes: Int? = R.color.border,
        radiusDp: Int = 8,
        strokeDp: Int = 1,
    ): GradientDrawable = GradientDrawable().apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadius = dp(radiusDp).toFloat()
        setColor(getColor(fillColorRes))
        if (strokeColorRes != null && strokeDp > 0) {
            setStroke(dp(strokeDp), getColor(strokeColorRes))
        }
    }

    fun Context.rippleBox(
        fillColorRes: Int,
        strokeColorRes: Int? = R.color.border,
        radiusDp: Int = 8,
        strokeDp: Int = 1,
    ): RippleDrawable = RippleDrawable(
        ColorStateList.valueOf(getColor(R.color.border)),
        boxDrawable(fillColorRes, strokeColorRes, radiusDp, strokeDp),
        null,
    )

    fun Context.hairline(parent: ViewGroup): View = View(this).apply {
        setBackgroundColor(getColor(R.color.border))
        parent.addView(this, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1)))
    }

    fun Context.badge(
        text: String,
        bgColorRes: Int = R.color.wash_base,
        textColorRes: Int = R.color.muted,
        strokeColorRes: Int? = R.color.border,
    ): TextView = TextView(this).apply {
        this.text = text
        textSize = 11f
        typeface = Typeface.DEFAULT_BOLD
        setTextColor(getColor(textColorRes))
        background = boxDrawable(bgColorRes, strokeColorRes, radiusDp = 999)
        setPadding(dp(7), dp(2), dp(7), dp(2))
        maxLines = 1
    }

    data class MenuItem(val label: String, val iconRes: Int = 0, val danger: Boolean = false, val onClick: () -> Unit)

    fun Activity.showPopupMenu(anchor: View, items: List<MenuItem>) {
        val list = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = boxDrawable(R.color.surface_raised, R.color.border, radiusDp = 12)
            setPadding(0, dp(4), 0, dp(4))
            minimumWidth = dp(200)
        }
        val popup = PopupWindow(
            list,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            true,
        ).apply {
            elevation = dp(10).toFloat()
            setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
        }
        for (item in items) {
            TextView(this).apply {
                text = item.label
                textSize = 15f
                setTextColor(getColor(if (item.danger) R.color.danger else R.color.on_surface))
                gravity = Gravity.CENTER_VERTICAL
                minHeight = dp(48)
                setPadding(dp(16), dp(8), dp(16), dp(8))
                if (item.iconRes != 0) {
                    setCompoundDrawablesRelativeWithIntrinsicBounds(item.iconRes, 0, 0, 0)
                    compoundDrawablePadding = dp(10)
                }
                background = ripple()
                setOnClickListener {
                    popup.dismiss()
                    item.onClick()
                }
                list.addView(this, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
            }
        }
        popup.showAsDropDown(anchor, 0, dp(4), Gravity.END)
    }
}

/** Lightweight async image and video-frame thumbnail loader with bounded LRU memory cache. */
internal object ThumbLoader {
    private val cache = object : LruCache<String, Bitmap>(32 * 1024) {
        override fun sizeOf(key: String, value: Bitmap): Int = (value.byteCount / 1024).coerceAtLeast(1)
    }
    private val executor = Executors.newFixedThreadPool(4)

    fun loadImage(target: ImageView, url: String, api: VideoDeskApi, maxSidePx: Int = 512) {
        val key = "img:$maxSidePx:$url"
        target.tag = key
        cache.get(key)?.let {
            target.setImageBitmap(it)
            return
        }
        target.setImageDrawable(null)
        executor.execute {
            val bmp = runCatching {
                val bytes = api.downloadBytes(url)
                decodeSampled(bytes, maxSidePx)
            }.getOrNull() ?: return@execute
            cache.put(key, bmp)
            UiKit.mainHandler.post {
                if (target.tag == key) target.setImageBitmap(bmp)
            }
        }
    }

    fun loadVideoThumb(
        target: ImageView,
        videoUrl: String,
        fallbackImageUrl: String?,
        api: VideoDeskApi,
        maxSidePx: Int = 320,
    ) {
        val key = "vid:$maxSidePx:$videoUrl"
        target.tag = key
        cache.get(key)?.let {
            target.setImageBitmap(it)
            return
        }
        if (fallbackImageUrl != null) {
            val fbKey = "img:$maxSidePx:$fallbackImageUrl"
            cache.get(fbKey)?.let { target.setImageBitmap(it) } ?: target.setImageDrawable(null)
        } else {
            target.setImageDrawable(null)
        }
        executor.execute {
            val bmp = runCatching {
                val retriever = MediaMetadataRetriever()
                try {
                    retriever.setDataSource(videoUrl, emptyMap())
                    retriever.getScaledFrameAtTime(
                        0L,
                        MediaMetadataRetriever.OPTION_CLOSEST_SYNC,
                        maxSidePx,
                        maxSidePx,
                    )
                } finally {
                    retriever.release()
                }
            }.getOrNull() ?: fallbackImageUrl?.let { fb ->
                runCatching { decodeSampled(api.downloadBytes(fb), maxSidePx) }.getOrNull()
            } ?: return@execute
            cache.put(key, bmp)
            UiKit.mainHandler.post {
                if (target.tag == key) target.setImageBitmap(bmp)
            }
        }
    }

    fun loadVideoLastFrame(
        target: ImageView,
        videoUrl: String,
        maxSidePx: Int = 540,
    ) {
        val key = "last:$maxSidePx:$videoUrl"
        target.tag = key
        cache.get(key)?.let {
            target.setImageBitmap(it)
            return
        }
        target.setImageDrawable(null)
        executor.execute {
            val bmp = runCatching {
                val retriever = MediaMetadataRetriever()
                try {
                    retriever.setDataSource(videoUrl, emptyMap())
                    val durMs = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
                        ?.toLongOrNull() ?: 0L
                    val us = (durMs - 40L).coerceAtLeast(0L) * 1000L
                    retriever.getScaledFrameAtTime(
                        us,
                        MediaMetadataRetriever.OPTION_CLOSEST,
                        maxSidePx,
                        maxSidePx,
                    ) ?: retriever.getScaledFrameAtTime(
                        us,
                        MediaMetadataRetriever.OPTION_CLOSEST_SYNC,
                        maxSidePx,
                        maxSidePx,
                    )
                } finally {
                    retriever.release()
                }
            }.getOrNull() ?: return@execute
            cache.put(key, bmp)
            UiKit.mainHandler.post {
                if (target.tag == key) target.setImageBitmap(bmp)
            }
        }
    }

    fun clear() {
        cache.evictAll()
    }

    private fun decodeSampled(bytes: ByteArray, maxSidePx: Int): Bitmap? {
        if (bytes.isEmpty()) return null
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        var sample = 1
        val longest = maxOf(bounds.outWidth, bounds.outHeight)
        while (longest / sample > maxSidePx * 2) sample *= 2
        val opts = BitmapFactory.Options().apply { inSampleSize = sample }
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
    }
}
