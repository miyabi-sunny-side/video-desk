package dev.miyabisun.videodesk

import android.app.Activity
import android.content.Intent
import android.graphics.Typeface
import android.os.Bundle
import android.text.TextUtils
import android.view.Gravity
import android.view.TextureView
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.TextView
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.exoplayer.ExoPlayer
import dev.miyabisun.videodesk.UiKit.dp
import dev.miyabisun.videodesk.UiKit.ripple
import dev.miyabisun.videodesk.UiKit.rippleBox

/** Gapless sequential playback (`通し再生`) of Storyboard cuts (or all done videos) via Media3 ExoPlayer. */
class PreviewActivity : Activity() {
    private var player: ExoPlayer? = null
    private lateinit var textureView: TextureView
    private lateinit var stageBox: FrameLayout
    private lateinit var titleView: TextView
    private lateinit var subView: TextView
    private lateinit var playPauseBtn: ImageButton
    private lateinit var muteBtn: ImageButton

    private var cuts: List<Job> = emptyList()
    private var muted: Boolean = false
    private var videoW = 0
    private var videoH = 0

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        DeskSession.ensureLoaded(this)
        muted = DeskSession.config.defaultMuted
        cuts = TriageLogic.previewVideos(DeskSession.jobs)
        buildLayout()
        window.insetsController?.setSystemBarsAppearance(0, WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS)
        if (cuts.isEmpty()) {
            finish()
            return
        }
        setupPlayer()
    }

    override fun onDestroy() {
        super.onDestroy()
        player?.release()
        player = null
    }

    private fun buildLayout() {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(getColor(R.color.stage_bg))
        }
        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(getColor(R.color.scrim))
            minimumHeight = dp(52)
        }
        topBar.addView(
            ImageButton(this).apply {
                setImageResource(R.drawable.ic_back)
                setColorFilter(getColor(R.color.on_scrim))
                contentDescription = getString(R.string.back)
                background = ripple()
                setOnClickListener { finish() }
            },
            LinearLayout.LayoutParams(dp(48), dp(48)),
        )
        val textCol = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        titleView = TextView(this).apply {
            textSize = 15f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(getColor(R.color.on_scrim))
            maxLines = 1
        }
        subView = TextView(this).apply {
            textSize = 12f
            setTextColor(getColor(R.color.on_scrim_muted))
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        textCol.addView(titleView)
        textCol.addView(subView)
        topBar.addView(textCol, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))

        muteBtn = ImageButton(this).apply {
            setColorFilter(getColor(R.color.on_scrim))
            contentDescription = "ミュート切替"
            background = ripple()
            setOnClickListener {
                muted = !muted
                player?.volume = if (muted) 0f else 1f
                renderChrome()
            }
        }
        topBar.addView(muteBtn, LinearLayout.LayoutParams(dp(48), dp(48)))
        root.addView(topBar, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        stageBox = FrameLayout(this).apply {
            setBackgroundColor(getColor(R.color.stage_bg))
            addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> fitTexture() }
        }
        textureView = TextureView(this).apply {
            setOnClickListener { togglePlay() }
        }
        stageBox.addView(textureView, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT, Gravity.CENTER))
        root.addView(stageBox, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        val controls = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(getColor(R.color.surface_raised))
            setPadding(dp(12), dp(8), dp(12), dp(8))
        }
        controls.addView(
            ImageButton(this).apply {
                setImageResource(R.drawable.ic_prev)
                contentDescription = "前のカット"
                background = ripple()
                setOnClickListener { player?.seekToPreviousMediaItem() }
            },
            LinearLayout.LayoutParams(dp(48), dp(48)),
        )
        playPauseBtn = ImageButton(this).apply {
            setImageResource(R.drawable.ic_pause)
            contentDescription = "再生・一時停止"
            background = ripple()
            setOnClickListener { togglePlay() }
        }
        controls.addView(playPauseBtn, LinearLayout.LayoutParams(dp(48), dp(48)))
        controls.addView(
            ImageButton(this).apply {
                setImageResource(R.drawable.ic_next)
                contentDescription = "次のカット"
                background = ripple()
                setOnClickListener { player?.seekToNextMediaItem() }
            },
            LinearLayout.LayoutParams(dp(48), dp(48)),
        )
        controls.addView(
            TextView(this).apply {
                text = "このカットを選別"
                textSize = 14f
                typeface = Typeface.DEFAULT_BOLD
                setTextColor(getColor(R.color.on_accent))
                background = rippleBox(R.color.accent, null, radiusDp = 8)
                gravity = Gravity.CENTER
                minHeight = dp(44)
                setPadding(dp(14), dp(8), dp(14), dp(8))
                setOnClickListener {
                    val idx = player?.currentMediaItemIndex ?: 0
                    val job = cuts.getOrNull(idx) ?: return@setOnClickListener
                    startActivity(
                        Intent(this@PreviewActivity, TriageActivity::class.java)
                            .putExtra(TriageActivity.EXTRA_JOB_ID, job.id),
                    )
                }
            },
            LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = dp(10) },
        )
        root.addView(controls, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        root.setOnApplyWindowInsetsListener { _, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            topBar.setPadding(bars.left, bars.top, bars.right, 0)
            controls.setPadding(dp(12) + bars.left, dp(8), dp(12) + bars.right, dp(8) + bars.bottom)
            insets
        }
        setContentView(root)
    }

    private fun setupPlayer() {
        val exo = ExoPlayer.Builder(this).build()
        player = exo
        exo.setVideoTextureView(textureView)
        exo.repeatMode = Player.REPEAT_MODE_ALL
        exo.volume = if (muted) 0f else 1f
        val api = DeskSession.api
        val items = cuts.mapNotNull { job ->
            val n = job.using ?: return@mapNotNull null
            MediaItem.fromUri(api.takeVideoUrl(job.id, n))
        }
        exo.setMediaItems(items)
        exo.addListener(object : Player.Listener {
            override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) = renderChrome()
            override fun onIsPlayingChanged(isPlaying: Boolean) = renderChrome()
            override fun onVideoSizeChanged(size: VideoSize) {
                videoW = size.width
                videoH = size.height
                fitTexture()
            }
        })
        exo.prepare()
        exo.playWhenReady = true
        renderChrome()
    }

    private fun togglePlay() {
        val exo = player ?: return
        if (exo.isPlaying) exo.pause() else exo.play()
        renderChrome()
    }

    private fun renderChrome() {
        val exo = player
        val idx = (exo?.currentMediaItemIndex ?: 0).coerceIn(0, (cuts.size - 1).coerceAtLeast(0))
        val cut = cuts.getOrNull(idx)
        titleView.text = getString(R.string.preview_title, idx + 1, cuts.size)
        subView.text = cut?.instruction.orEmpty()
        playPauseBtn.setImageResource(if (exo?.isPlaying == true) R.drawable.ic_pause else R.drawable.ic_play)
        muteBtn.setImageResource(if (muted) R.drawable.ic_volume_off else R.drawable.ic_volume_on)
    }

    private fun fitTexture() {
        val sw = stageBox.width
        val sh = stageBox.height
        if (sw <= 0 || sh <= 0 || videoW <= 0 || videoH <= 0) return
        val scale = minOf(sw.toFloat() / videoW, sh.toFloat() / videoH)
        val lp = textureView.layoutParams as FrameLayout.LayoutParams
        val targetW = (videoW * scale).toInt().coerceAtLeast(1)
        val targetH = (videoH * scale).toInt().coerceAtLeast(1)
        if (lp.width != targetW || lp.height != targetH) {
            lp.width = targetW
            lp.height = targetH
            textureView.layoutParams = lp
        }
    }
}
