package dev.miyabisun.videodesk

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Typeface
import android.media.MediaMetadataRetriever
import android.os.Build
import android.os.Bundle
import android.text.InputType
import android.text.TextUtils
import android.view.GestureDetector
import android.view.Gravity
import android.view.MotionEvent
import android.view.TextureView
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.widget.AbsListView
import android.widget.BaseAdapter
import android.widget.CheckBox
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.GridView
import android.widget.HorizontalScrollView
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.Spinner
import android.widget.TextView
import android.widget.Toast
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.exoplayer.ExoPlayer
import dev.miyabisun.videodesk.UiKit.boxDrawable
import dev.miyabisun.videodesk.UiKit.dp
import dev.miyabisun.videodesk.UiKit.hairline
import dev.miyabisun.videodesk.UiKit.ripple
import dev.miyabisun.videodesk.UiKit.rippleBox
import dev.miyabisun.videodesk.UiKit.showPopupMenu
import dev.miyabisun.videodesk.UiKit.themedSpinnerAdapter
import java.io.ByteArrayOutputStream
import java.util.Locale
import kotlin.math.abs

/**
 * Full-screen mobile fast-triage stage:
 * - Full-bleed looping ExoPlayer (TextureView) / Still ImageView
 * - Swipe left/right to flip takes, tap to play/pause, double-tap to adopt
 * - Scrub bar + frame-step (-1F / +1F) + exact current/last frame KF capture
 * - Bottom thumb-zone 1-tap delete (auto-advances!), adopt, settle, refine/upscale/OK, reroll
 */
class TriageActivity : Activity() {
    companion object {
        const val EXTRA_JOB_ID = "job_id"
        const val EXTRA_FILTER = "filter"
    }

    private var player: ExoPlayer? = null
    private var currentVideoUrl: String? = null
    private var videoW = 0
    private var videoH = 0
    private var muted = true
    private var busy = false
    private var scrubbing = false

    private var filter: ListFilter = ListFilter.PENDING
    private var jobQueueIds: List<String> = emptyList()
    private var currentJobId: String = ""
    private var viewingTakeN: Int = 1

    private lateinit var topBar: LinearLayout
    private lateinit var titleLine: TextView
    private lateinit var subLine: TextView
    private lateinit var muteBtn: ImageButton
    private lateinit var prevJobBtn: ImageButton
    private lateinit var nextJobBtn: ImageButton
    private lateinit var stageBox: FrameLayout
    private lateinit var textureView: TextureView
    private lateinit var stillView: ImageView
    private lateinit var gestureLayer: View
    private lateinit var lastFramePane: LinearLayout
    private lateinit var lastFrameCountLabel: TextView
    private lateinit var lastFrameGrid: GridView
    private lateinit var statusCard: LinearLayout
    private lateinit var statusTitle: TextView
    private lateinit var statusDetail: TextView
    private lateinit var scrubBar: LinearLayout
    private lateinit var seekBar: SeekBar
    private lateinit var timeLabel: TextView
    private lateinit var pillScroll: HorizontalScrollView
    private lateinit var pillRow: LinearLayout
    private lateinit var lastFrameToggleBtn: ImageButton
    private lateinit var actionDeck: LinearLayout
    private lateinit var primaryRow: LinearLayout
    private lateinit var utilityRow: LinearLayout

    private var lastFrameItems: List<Take> = emptyList()
    private val lastFrameAdapter = LastFrameAdapter()
    private var backCallback: OnBackInvokedCallback? = null

    private val seekUpdater = object : Runnable {
        override fun run() {
            val exo = player
            if (exo != null && exo.isPlaying) {
                updateSeekDisplay()
                UiKit.mainHandler.postDelayed(this, 250L)
            }
        }
    }

    private val pollRunnable = object : Runnable {
        override fun run() {
            val job = currentJob()
            if (job != null && job.takes.any { it.isInFlight }) {
                refreshLabelSilent()
            }
            UiKit.mainHandler.postDelayed(this, 3500L)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        DeskSession.ensureLoaded(this)
        muted = DeskSession.config.defaultMuted
        filter = intent.getStringExtra(EXTRA_FILTER)
            ?.let { runCatching { ListFilter.valueOf(it) }.getOrNull() }
            ?: DeskSession.currentFilter
        val filtered = TriageLogic.filterJobs(DeskSession.jobs, filter)
        jobQueueIds = filtered.map { it.id }
        val requested = intent.getStringExtra(EXTRA_JOB_ID)
        currentJobId = requested?.takeIf { id -> DeskSession.jobs.any { it.id == id } }
            ?: jobQueueIds.firstOrNull()
            ?: DeskSession.jobs.firstOrNull()?.id
            ?: ""
        if (currentJobId.isNotEmpty() && currentJobId !in jobQueueIds) {
            jobQueueIds = listOf(currentJobId) + jobQueueIds
        }

        buildLayout()
        // Cinema stage keeps a dark scrim behind the status bar, so always use light status bar icons.
        window.insetsController?.setSystemBarsAppearance(0, WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS)
        if (currentJobId.isEmpty()) {
            finish()
            return
        }
        selectInitialTake()
        renderAll(reloadMedia = true)
    }

    override fun onResume() {
        super.onResume()
        UiKit.mainHandler.post(seekUpdater)
        UiKit.mainHandler.postDelayed(pollRunnable, 3500L)
        renderAll(reloadMedia = false)
    }

    override fun onPause() {
        super.onPause()
        UiKit.mainHandler.removeCallbacks(seekUpdater)
        UiKit.mainHandler.removeCallbacks(pollRunnable)
        player?.pause()
    }

    override fun onDestroy() {
        super.onDestroy()
        unregisterGridBackCallback()
        player?.release()
        player = null
    }

    private fun isShowingLastFrames(job: Job): Boolean =
        DeskSession.lastFrameCompareMode && TriageLogic.canCompareLastFrames(job)

    private fun setLastFrameMode(enabled: Boolean) {
        val job = currentJob() ?: return
        if (enabled && !TriageLogic.canCompareLastFrames(job)) {
            Toast.makeText(this, "完成したテイクが 2 本以上になると比較できます", Toast.LENGTH_SHORT).show()
            return
        }
        DeskSession.lastFrameCompareMode = enabled
        updateGridBackCallback(enabled)
        renderAll(reloadMedia = !enabled)
    }

    private fun updateGridBackCallback(active: Boolean) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        if (active && backCallback == null) {
            val cb = OnBackInvokedCallback { setLastFrameMode(false) }
            backCallback = cb
            onBackInvokedDispatcher.registerOnBackInvokedCallback(
                OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                cb,
            )
        } else if (!active) {
            unregisterGridBackCallback()
        }
    }

    private fun unregisterGridBackCallback() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        backCallback?.let { cb ->
            onBackInvokedDispatcher.unregisterOnBackInvokedCallback(cb)
        }
        backCallback = null
    }

    private fun currentJob(): Job? = DeskSession.jobs.firstOrNull { it.id == currentJobId }

    private fun orderedTakes(job: Job): List<Take> = TriageLogic.orderedTakes(job, DeskSession.info)

    private fun currentTake(job: Job): Take? =
        job.takes.firstOrNull { it.n == viewingTakeN }
            ?: job.takes.firstOrNull { it.n == job.take }
            ?: orderedTakes(job).firstOrNull()

    private fun selectInitialTake() {
        val job = currentJob() ?: return
        val ordered = orderedTakes(job)
        viewingTakeN = job.chosen
            ?: ordered.firstOrNull { it.isMade }?.n
            ?: ordered.firstOrNull()?.n
            ?: job.take
    }

    private fun buildLayout() {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(getColor(R.color.surface))
        }

        // Top stage container (holds media + floating top bar + floating scrub strip)
        stageBox = FrameLayout(this).apply {
            setBackgroundColor(getColor(R.color.stage_bg))
            addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> fitTexture() }
        }

        textureView = TextureView(this)
        stageBox.addView(
            textureView,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT, Gravity.CENTER),
        )

        stillView = ImageView(this).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            visibility = View.GONE
        }
        stageBox.addView(
            stillView,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT),
        )

        // Centered status card for queued/generating/failed takes
        statusCard = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            background = boxDrawable(R.color.scrim, R.color.border, radiusDp = 12)
            setPadding(dp(20), dp(16), dp(20), dp(16))
            visibility = View.GONE
        }
        statusTitle = TextView(this).apply {
            textSize = 16f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(getColor(R.color.on_scrim))
            gravity = Gravity.CENTER
        }
        statusDetail = TextView(this).apply {
            textSize = 13f
            setTextColor(getColor(R.color.on_scrim_muted))
            gravity = Gravity.CENTER
        }
        statusCard.addView(statusTitle)
        statusCard.addView(
            statusDetail,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                topMargin = dp(6)
            },
        )
        stageBox.addView(
            statusCard,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER).apply {
                setMargins(dp(24), dp(24), dp(24), dp(24))
            },
        )

        // Gesture detector overlay over media (swipe left/right = takes, tap = play/pause, double-tap = adopt)
        val gestureDetector = GestureDetector(
            this,
            object : GestureDetector.SimpleOnGestureListener() {
                override fun onDown(e: MotionEvent): Boolean = true
                override fun onSingleTapConfirmed(e: MotionEvent): Boolean {
                    togglePlayPause()
                    return true
                }
                override fun onDoubleTap(e: MotionEvent): Boolean {
                    quickAdoptCurrentTake()
                    return true
                }
                override fun onFling(
                    e1: MotionEvent?,
                    e2: MotionEvent,
                    velocityX: Float,
                    velocityY: Float,
                ): Boolean {
                    val start = e1 ?: return false
                    val dx = e2.x - start.x
                    val dy = e2.y - start.y
                    if (abs(dx) > dp(48) && abs(dx) > abs(dy) * 1.2f) {
                        stepTake(if (dx < 0) +1 else -1)
                        return true
                    }
                    return false
                }
            },
        )
        gestureLayer = object : View(this) {
            override fun onTouchEvent(event: MotionEvent): Boolean {
                val handled = gestureDetector.onTouchEvent(event)
                if (event.action == MotionEvent.ACTION_UP && !handled) performClick()
                return handled
            }
            override fun performClick(): Boolean = super.performClick()
        }
        stageBox.addView(
            gestureLayer,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT),
        )

        // Last-frame comparison overlay grid (sits beneath topBar, replaces video player when active)
        lastFramePane = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(getColor(R.color.surface))
            visibility = View.GONE
        }
        val lastFrameHeader = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(getColor(R.color.wash_base))
            setPadding(dp(12), dp(4), dp(8), dp(4))
            minimumHeight = dp(44)
        }
        lastFrameCountLabel = TextView(this).apply {
            textSize = 13f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(getColor(R.color.on_surface))
        }
        lastFrameHeader.addView(
            lastFrameCountLabel,
            LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f),
        )
        lastFrameHeader.addView(
            TextView(this).apply {
                text = getString(R.string.last_frames_back)
                textSize = 13f
                typeface = Typeface.DEFAULT_BOLD
                setTextColor(getColor(R.color.accent))
                background = rippleBox(R.color.accent_subtle, R.color.accent, radiusDp = 6)
                gravity = Gravity.CENTER
                minHeight = dp(36)
                setPadding(dp(12), dp(6), dp(12), dp(6))
                setOnClickListener { setLastFrameMode(false) }
            },
        )
        lastFramePane.addView(
            lastFrameHeader,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT),
        )
        hairline(lastFramePane)
        lastFrameGrid = GridView(this).apply {
            numColumns = 2
            horizontalSpacing = dp(8)
            verticalSpacing = dp(8)
            stretchMode = GridView.STRETCH_COLUMN_WIDTH
            clipToPadding = false
            setPadding(dp(10), dp(10), dp(10), dp(10))
            adapter = lastFrameAdapter
            addOnLayoutChangeListener { _, left, top, right, bottom, oldLeft, oldTop, oldRight, oldBottom ->
                if ((right - left) != (oldRight - oldLeft) || (bottom - top) != (oldBottom - oldTop)) {
                    currentJob()?.let {
                        updateLastFrameColumns(it)
                        lastFrameAdapter.notifyDataSetChanged()
                    }
                }
            }
            setOnItemClickListener { _, _, pos, _ ->
                val picked = lastFrameItems.getOrNull(pos) ?: return@setOnItemClickListener
                if (viewingTakeN == picked.n) {
                    setLastFrameMode(false)
                } else {
                    viewingTakeN = picked.n
                    renderAll(reloadMedia = false)
                }
            }
            setOnItemLongClickListener { _, _, pos, _ ->
                val job = currentJob() ?: return@setOnItemLongClickListener true
                val picked = lastFrameItems.getOrNull(pos) ?: return@setOnItemLongClickListener true
                viewingTakeN = picked.n
                renderAll(reloadMedia = false)
                showLastFrameTileMenu(job, picked)
                true
            }
        }
        lastFramePane.addView(
            lastFrameGrid,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f),
        )
        stageBox.addView(
            lastFramePane,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT),
        )

        // Top translucent overlay bar
        topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(getColor(R.color.scrim))
            minimumHeight = dp(52)
            addOnLayoutChangeListener { v, _, _, _, _, _, _, _, _ ->
                if (lastFramePane.paddingTop != v.height) {
                    lastFramePane.setPadding(0, v.height, 0, 0)
                }
            }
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
        val titleStack = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(2), dp(4), dp(4), dp(4))
        }
        titleLine = TextView(this).apply {
            textSize = 14f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(getColor(R.color.on_scrim))
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        subLine = TextView(this).apply {
            textSize = 12f
            setTextColor(getColor(R.color.on_scrim_muted))
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        titleStack.addView(titleLine)
        titleStack.addView(subLine)
        topBar.addView(titleStack, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))

        muteBtn = ImageButton(this).apply {
            setColorFilter(getColor(R.color.on_scrim))
            contentDescription = "ミュート切替"
            background = ripple()
            setOnClickListener {
                muted = !muted
                player?.volume = if (muted) 0f else 1f
                renderTopBar()
            }
        }
        topBar.addView(muteBtn, LinearLayout.LayoutParams(dp(44), dp(48)))

        prevJobBtn = ImageButton(this).apply {
            setImageResource(R.drawable.ic_prev)
            setColorFilter(getColor(R.color.on_scrim))
            contentDescription = "前の仕事"
            background = ripple()
            setOnClickListener { stepJob(-1) }
        }
        topBar.addView(prevJobBtn, LinearLayout.LayoutParams(dp(40), dp(48)))

        nextJobBtn = ImageButton(this).apply {
            setImageResource(R.drawable.ic_next)
            setColorFilter(getColor(R.color.on_scrim))
            contentDescription = "次の仕事"
            background = ripple()
            setOnClickListener { stepJob(+1) }
        }
        topBar.addView(nextJobBtn, LinearLayout.LayoutParams(dp(40), dp(48)))

        val overflowBtn = ImageButton(this).apply {
            setImageResource(R.drawable.ic_menu)
            setColorFilter(getColor(R.color.on_scrim))
            contentDescription = getString(R.string.menu_button)
            background = ripple()
            setOnClickListener { openOverflow(this) }
        }
        topBar.addView(overflowBtn, LinearLayout.LayoutParams(dp(44), dp(48)))

        stageBox.addView(
            topBar,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP),
        )

        // Bottom translucent scrub & frame-step strip (for video takes)
        scrubBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(getColor(R.color.scrim))
            setPadding(dp(4), dp(2), dp(8), dp(2))
            visibility = View.GONE
        }
        scrubBar.addView(
            ImageButton(this).apply {
                setImageResource(R.drawable.ic_frame_prev)
                setColorFilter(getColor(R.color.on_scrim))
                contentDescription = "1 コマ戻す"
                background = ripple()
                setOnClickListener { stepFrame(-1) }
            },
            LinearLayout.LayoutParams(dp(44), dp(44)),
        )
        seekBar = SeekBar(this).apply {
            max = 1000
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(sb: SeekBar?, progress: Int, fromUser: Boolean) {
                    if (fromUser) {
                        val dur = player?.duration ?: 0L
                        if (dur > 0) player?.seekTo((dur * progress) / 1000L)
                    }
                }
                override fun onStartTrackingTouch(sb: SeekBar?) {
                    scrubbing = true
                    player?.pause()
                }
                override fun onStopTrackingTouch(sb: SeekBar?) {
                    scrubbing = false
                }
            })
        }
        scrubBar.addView(seekBar, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        timeLabel = TextView(this).apply {
            textSize = 11f
            setTextColor(getColor(R.color.on_scrim))
            fontFeatureSettings = "tnum"
            setPadding(dp(4), 0, dp(4), 0)
        }
        scrubBar.addView(timeLabel)
        scrubBar.addView(
            ImageButton(this).apply {
                setImageResource(R.drawable.ic_frame_next)
                setColorFilter(getColor(R.color.on_scrim))
                contentDescription = "1 コマ進める"
                background = ripple()
                setOnClickListener { stepFrame(+1) }
            },
            LinearLayout.LayoutParams(dp(44), dp(44)),
        )
        stageBox.addView(
            scrubBar,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM),
        )

        root.addView(stageBox, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        // Take pill strip + right-edge last-frame comparison toggle
        val pillBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(getColor(R.color.wash_raised))
        }
        pillScroll = HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
        }
        pillRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(10), dp(6), dp(6), dp(6))
        }
        pillScroll.addView(pillRow)
        pillBar.addView(
            pillScroll,
            LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f),
        )
        lastFrameToggleBtn = ImageButton(this).apply {
            setImageResource(R.drawable.ic_grid)
            contentDescription = getString(R.string.last_frames_toggle)
            setOnClickListener {
                val job = currentJob() ?: return@setOnClickListener
                setLastFrameMode(!isShowingLastFrames(job))
            }
        }
        pillBar.addView(
            lastFrameToggleBtn,
            LinearLayout.LayoutParams(dp(44), dp(40)).apply {
                marginStart = dp(4)
                marginEnd = dp(8)
            },
        )
        root.addView(pillBar, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        hairline(root)

        // Thumb-zone Action Deck
        actionDeck = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(getColor(R.color.surface_raised))
            setPadding(dp(10), dp(8), dp(10), dp(10))
        }
        primaryRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        actionDeck.addView(primaryRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        val utilScroll = HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
        }
        utilityRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, dp(8), 0, 0)
        }
        utilScroll.addView(utilityRow)
        actionDeck.addView(utilScroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        root.addView(actionDeck, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        root.setOnApplyWindowInsetsListener { _, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            topBar.setPadding(bars.left, bars.top, bars.right, 0)
            actionDeck.setPadding(dp(10) + bars.left, dp(8), dp(10) + bars.right, dp(10) + bars.bottom)
            insets
        }
        setContentView(root)
    }

    private fun renderAll(reloadMedia: Boolean) {
        val job = currentJob()
        if (job == null) {
            finish()
            return
        }
        val take = currentTake(job)
        if (take != null) viewingTakeN = take.n
        val gridActive = isShowingLastFrames(job)
        updateGridBackCallback(gridActive)
        renderTopBar()
        renderPills(job, take)
        renderLastFrameGrid(job, gridActive)
        renderActions(job, take)
        if (!gridActive && reloadMedia) bindMedia(job, take)
    }

    private fun renderTopBar() {
        val job = currentJob() ?: return
        val takes = orderedTakes(job)
        val take = currentTake(job)
        val jobIdx = jobQueueIds.indexOf(job.id)
        val jobCounter = if (jobIdx >= 0 && jobQueueIds.size > 1) "仕事 ${jobIdx + 1}/${jobQueueIds.size} ・ " else ""
        val takeIdx = takes.indexOfFirst { it.n == take?.n }
        val takeCounter = if (take != null && takeIdx >= 0) "テイク ${take.n}（${takeIdx + 1}/${takes.size}）" else "テイクなし"
        val adoptedMark = if (take != null && job.chosen == take.n) " ★採用中" else ""
        titleLine.text = getString(R.string.triage_title_fmt, jobCounter, takeCounter, adoptedMark)

        val model = take?.let { TriageLogic.takeModelName(job, it) }
        val badges = take?.let { TriageLogic.takeBadges(it) }.orEmpty()
        val parts = listOfNotNull(
            model,
            badges.joinToString(" ").takeIf { it.isNotEmpty() },
            take?.upscalePreset,
            TriageLogic.roleLabel(job),
        )
        subLine.text = parts.joinToString(" ・ ")

        muteBtn.visibility = if (job.kind == Kind.VIDEO) View.VISIBLE else View.GONE
        muteBtn.setImageResource(if (muted) R.drawable.ic_volume_off else R.drawable.ic_volume_on)
        prevJobBtn.isEnabled = jobIdx > 0
        prevJobBtn.alpha = if (prevJobBtn.isEnabled) 1f else 0.35f
        nextJobBtn.isEnabled = jobIdx in 0 until jobQueueIds.lastIndex
        nextJobBtn.alpha = if (nextJobBtn.isEnabled) 1f else 0.35f
    }

    private fun renderPills(job: Job, active: Take?) {
        pillRow.removeAllViews()
        val ordered = orderedTakes(job)
        var activeView: View? = null
        for (t in ordered) {
            val selected = t.n == active?.n
            val adopted = job.chosen == t.n
            val labelParts = buildList {
                add(if (adopted) "★${t.n}" else "${t.n}")
                if (t.upscaleMegapixels != null) add("1MP")
                else if (t.upscaledFrom != null || t.upscale) add("2倍")
                if (t.isInFlight) add("…")
                else if (t.phase == Phase.FAILED) add("!")
            }
            val pill = TextView(this).apply {
                text = labelParts.joinToString(" ")
                textSize = 13f
                typeface = if (selected || adopted) Typeface.DEFAULT_BOLD else Typeface.DEFAULT
                setTextColor(
                    getColor(
                        when {
                            t.phase == Phase.FAILED -> R.color.danger
                            selected || adopted -> R.color.accent
                            else -> R.color.on_surface
                        },
                    ),
                )
                background = rippleBox(
                    fillColorRes = if (selected) R.color.accent_subtle else R.color.surface_raised,
                    strokeColorRes = if (selected) R.color.accent else R.color.border,
                    radiusDp = 999,
                    strokeDp = if (selected) 2 else 1,
                )
                gravity = Gravity.CENTER
                minHeight = dp(38)
                minWidth = dp(44)
                setPadding(dp(12), dp(6), dp(12), dp(6))
                setOnClickListener {
                    if (viewingTakeN != t.n) {
                        viewingTakeN = t.n
                        renderAll(reloadMedia = !isShowingLastFrames(job))
                    }
                }
            }
            if (selected) activeView = pill
            pillRow.addView(
                pill,
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                    marginEnd = dp(6)
                },
            )
        }
        activeView?.let { target ->
            pillScroll.post {
                val x = (target.left - (pillScroll.width - target.width) / 2).coerceAtLeast(0)
                pillScroll.smoothScrollTo(x, 0)
            }
        }

        if (job.kind == Kind.VIDEO) {
            val canCompare = TriageLogic.canCompareLastFrames(job)
            val activeGrid = isShowingLastFrames(job)
            lastFrameToggleBtn.visibility = View.VISIBLE
            lastFrameToggleBtn.alpha = if (canCompare) 1f else 0.35f
            lastFrameToggleBtn.background = rippleBox(
                fillColorRes = if (activeGrid) R.color.accent_subtle else R.color.surface_raised,
                strokeColorRes = if (activeGrid) R.color.accent else R.color.border,
                radiusDp = 8,
                strokeDp = if (activeGrid) 2 else 1,
            )
            lastFrameToggleBtn.setColorFilter(
                getColor(if (activeGrid) R.color.accent else R.color.on_surface),
            )
        } else {
            lastFrameToggleBtn.visibility = View.GONE
        }
    }

    private fun renderLastFrameGrid(job: Job, active: Boolean) {
        if (!active) {
            lastFramePane.visibility = View.GONE
            gestureLayer.visibility = View.VISIBLE
            return
        }
        player?.pause()
        scrubBar.visibility = View.GONE
        statusCard.visibility = View.GONE
        gestureLayer.visibility = View.GONE
        lastFramePane.visibility = View.VISIBLE
        lastFrameItems = TriageLogic.lastFrameTakes(job, DeskSession.info)
        lastFrameCountLabel.text = getString(R.string.last_frames_title, lastFrameItems.size)
        updateLastFrameColumns(job)
        lastFrameAdapter.notifyDataSetChanged()
    }

    private fun updateLastFrameColumns(job: Job) {
        val widthPx = if (lastFrameGrid.width > 0) lastFrameGrid.width else resources.displayMetrics.widthPixels
        val widthDp = (widthPx / resources.displayMetrics.density).toInt()
        val cols = TriageLogic.lastFrameColumns(job.shape, widthDp)
        if (lastFrameGrid.numColumns != cols) {
            lastFrameGrid.numColumns = cols
        }
    }

    private fun showLastFrameTileMenu(job: Job, take: Take) {
        val entries = mutableListOf<Pair<String, () -> Unit>>()
        entries += "動画で再生" to { setLastFrameMode(false) }
        if (job.chosen != take.n) {
            entries += "このテイクを採用" to { adoptTake(job, take) }
        }
        if (TriageLogic.canSettle(job, take)) {
            entries += "本採用（他を消す）" to { confirmSettle(job, take) }
        }
        entries += "このテイクを削除" to { deleteCurrentTake(job, take) }
        AlertDialog.Builder(this)
            .setTitle("テイク ${take.n}")
            .setItems(entries.map { it.first }.toTypedArray()) { _, which ->
                entries.getOrNull(which)?.second?.invoke()
            }
            .show()
    }

    private fun renderActions(job: Job, take: Take?) {
        primaryRow.removeAllViews()
        utilityRow.removeAllViews()
        if (take == null) return
        val info = DeskSession.info

        // Button 1: 1-tap Delete (auto-advances when >1 take; confirms on last take)
        primaryRow.addView(
            deckButton(
                label = "消す",
                iconRes = R.drawable.ic_trash,
                fillRes = R.color.danger_subtle,
                strokeRes = R.color.danger,
                textRes = R.color.danger,
                enabled = !busy && !take.discard,
            ) { deleteCurrentTake(job, take) },
            deckButtonLp(marginEndDp = 6),
        )

        // Button 2: 採用 / 採用中
        val isAdopted = job.chosen == take.n
        primaryRow.addView(
            deckButton(
                label = if (isAdopted) "採用中" else "採用",
                iconRes = R.drawable.ic_check,
                fillRes = if (isAdopted) R.color.accent_subtle else R.color.surface,
                strokeRes = if (isAdopted) R.color.accent else R.color.border,
                textRes = if (isAdopted) R.color.accent else R.color.on_surface,
                enabled = !busy && take.isMade && !isAdopted,
            ) { adoptTake(job, take) },
            deckButtonLp(marginEndDp = 6),
        )

        // Button 3: 本採用（他を消す）
        primaryRow.addView(
            deckButton(
                label = "本採用",
                iconRes = R.drawable.ic_star,
                fillRes = R.color.surface,
                strokeRes = R.color.border,
                textRes = R.color.on_surface,
                enabled = !busy && TriageLogic.canSettle(job, take),
            ) { confirmSettle(job, take) },
            deckButtonLp(marginEndDp = 6),
        )

        // Button 4: Context-smart Primary Action (accent surface)
        val finish1Mp = TriageLogic.canFinish1Mp(job, take, info)
        val chainCut = TriageLogic.canChainRefineCut(job, take, info)
        val directUp = TriageLogic.canDirectUpscale(job, take, info)
        val promoteKf = TriageLogic.canPromoteKf(job, take)
        val cutOk = TriageLogic.canMarkCutOk(job, take)

        when {
            finish1Mp -> primaryRow.addView(
                deckButton(
                    if (take.sampleSteps == null) "1MP化" else "清書1MP",
                    R.drawable.ic_sparkles,
                    R.color.accent,
                    null,
                    R.color.on_accent,
                    !busy,
                ) {
                    runFinish1Mp(job, take)
                },
                deckButtonLp(),
            )
            chainCut -> primaryRow.addView(
                deckButton("清書", R.drawable.ic_sparkles, R.color.accent, null, R.color.on_accent, !busy) {
                    showRefineCutDialog(job, take)
                },
                deckButtonLp(),
            )
            directUp -> primaryRow.addView(
                deckButton("2倍化", R.drawable.ic_maximize, R.color.accent, null, R.color.on_accent, !busy) {
                    runDirectUpscale(job, take)
                },
                deckButtonLp(),
            )
            promoteKf -> primaryRow.addView(
                deckButton(
                    label = if (job.milestone) "KF済み" else "KF採用",
                    iconRes = if (job.milestone) R.drawable.ic_star_filled else R.drawable.ic_star,
                    fillRes = if (job.milestone) R.color.accent_subtle else R.color.accent,
                    strokeRes = if (job.milestone) R.color.accent else null,
                    textRes = if (job.milestone) R.color.accent else R.color.on_accent,
                    enabled = !busy,
                ) { toggleMilestone(job, take) },
                deckButtonLp(),
            )
            cutOk -> primaryRow.addView(
                deckButton(
                    label = if (job.milestone) "OK済み" else "カットOK",
                    iconRes = if (job.milestone) R.drawable.ic_star_filled else R.drawable.ic_star,
                    fillRes = if (job.milestone) R.color.accent_subtle else R.color.accent,
                    strokeRes = if (job.milestone) R.color.accent else null,
                    textRes = if (job.milestone) R.color.accent else R.color.on_accent,
                    enabled = !busy,
                ) { toggleMilestone(job, take) },
                deckButtonLp(),
            )
            else -> primaryRow.addView(
                deckButton(
                    label = "次の仕事",
                    iconRes = R.drawable.ic_next,
                    fillRes = R.color.surface,
                    strokeRes = R.color.border,
                    textRes = R.color.on_surface,
                    enabled = !busy && jobQueueIds.indexOf(job.id) in 0 until jobQueueIds.lastIndex,
                ) { stepJob(+1) },
                deckButtonLp(),
            )
        }

        // Secondary quick utility row (44dp chips)
        if (canRetake(job)) {
            addUtilChip(getString(R.string.retake), R.drawable.ic_edit, accentStroke = true) {
                showRetakeDialog(job, take)
            }
        }
        if (cutOk && (chainCut || directUp)) {
            addUtilChip(if (job.milestone) "カットOK解除" else "カットOK", R.drawable.ic_star) {
                toggleMilestone(job, take)
            }
        }
        if (job.kind == Kind.VIDEO && take.isMade) {
            addUtilChip("今のコマKF", R.drawable.ic_camera) { captureFrameAsKf(job, take, lastFrame = false) }
            addUtilChip("最終コマKF", R.drawable.ic_camera) { captureFrameAsKf(job, take, lastFrame = true) }
        }
        val canReroll = job.kind == Kind.VIDEO || job.hasTemplates || job.takes.any { it.imageModel != null }
        if (canReroll) {
            addUtilChip("＋1", 0) { rerollTakes(job, take, 1) }
            addUtilChip("＋3", 0) { rerollTakes(job, take, 3) }
        }
        if (!job.milestone) {
            addUtilChip(if (job.archived) "作業場へ戻す" else "保管庫へ", R.drawable.ic_archive) {
                toggleArchived(job)
            }
        }
    }

    private fun canRetake(job: Job): Boolean = when {
        job.kind == Kind.VIDEO -> true
        job.hasTemplates -> false
        else -> job.takes.any { it.imageModel != null } || job.pictures.base != null
    }

    private fun deckButton(
        label: String,
        iconRes: Int,
        fillRes: Int,
        strokeRes: Int?,
        textRes: Int,
        enabled: Boolean,
        onClick: () -> Unit,
    ): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        gravity = Gravity.CENTER
        background = rippleBox(fillRes, strokeRes, radiusDp = 8)
        minimumHeight = dp(54)
        setPadding(dp(4), dp(6), dp(4), dp(6))
        isEnabled = enabled
        alpha = if (enabled) 1f else 0.4f
        addView(
            ImageView(this@TriageActivity).apply {
                setImageResource(iconRes)
                setColorFilter(getColor(textRes))
            },
            LinearLayout.LayoutParams(dp(20), dp(20)),
        )
        addView(
            TextView(this@TriageActivity).apply {
                text = label
                textSize = 12f
                typeface = Typeface.DEFAULT_BOLD
                setTextColor(getColor(textRes))
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
            },
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                topMargin = dp(2)
            },
        )
        setOnClickListener { if (isEnabled) onClick() }
    }

    private fun deckButtonLp(marginEndDp: Int = 0) =
        LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply {
            marginEnd = dp(marginEndDp)
        }

    private fun addUtilChip(label: String, iconRes: Int, accentStroke: Boolean = false, onClick: () -> Unit) {
        val chip = TextView(this).apply {
            text = label
            textSize = 13f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(getColor(if (accentStroke) R.color.accent else R.color.on_surface))
            background = rippleBox(
                fillColorRes = if (accentStroke) R.color.accent_subtle else R.color.surface,
                strokeColorRes = if (accentStroke) R.color.accent else R.color.border,
                radiusDp = 8,
            )
            gravity = Gravity.CENTER_VERTICAL
            minHeight = dp(40)
            setPadding(dp(12), dp(6), dp(12), dp(6))
            setCompoundDrawablesRelativeWithIntrinsicBounds(iconRes, 0, 0, 0)
            if (iconRes != 0) {
                compoundDrawablePadding = dp(5)
                if (accentStroke) {
                    compoundDrawablesRelative[0]?.mutate()?.setTint(getColor(R.color.accent))
                }
            }
            isEnabled = !busy
            alpha = if (isEnabled) 1f else 0.45f
            setOnClickListener { if (!busy) onClick() }
        }
        utilityRow.addView(
            chip,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                marginEnd = dp(8)
            },
        )
    }

    private fun bindMedia(job: Job, take: Take?) {
        if (take == null || !take.isMade) {
            releaseVideoPlayback()
            textureView.visibility = View.GONE
            stillView.visibility = View.GONE
            scrubBar.visibility = View.GONE
            statusCard.visibility = View.VISIBLE
            statusTitle.text = take?.let { TriageLogic.phaseLabel(it) } ?: "メディアなし"
            statusDetail.text = take?.failure?.message ?: "完了すると自動で切り替わります"
            return
        }

        statusCard.visibility = View.GONE
        val api = DeskSession.api
        if (job.kind == Kind.STILL) {
            releaseVideoPlayback()
            textureView.visibility = View.GONE
            scrubBar.visibility = View.GONE
            stillView.visibility = View.VISIBLE
            ThumbLoader.loadImage(stillView, api.takeStillUrl(job.id, take.n), api, maxSidePx = 1440)
            return
        }

        stillView.visibility = View.GONE
        textureView.visibility = View.VISIBLE
        scrubBar.visibility = View.VISIBLE
        val url = api.takeVideoUrl(job.id, take.n)
        if (url == currentVideoUrl && player != null) {
            player?.playWhenReady = true
            return
        }
        currentVideoUrl = url
        val exo = player ?: ExoPlayer.Builder(this).build().also { created ->
            player = created
            created.setVideoTextureView(textureView)
            created.repeatMode = Player.REPEAT_MODE_ONE
            created.addListener(object : Player.Listener {
                override fun onVideoSizeChanged(size: VideoSize) {
                    videoW = size.width
                    videoH = size.height
                    fitTexture()
                }
                override fun onIsPlayingChanged(isPlaying: Boolean) {
                    UiKit.mainHandler.removeCallbacks(seekUpdater)
                    updateSeekDisplay()
                    if (isPlaying) UiKit.mainHandler.postDelayed(seekUpdater, 250L)
                }
            })
        }
        exo.volume = if (muted) 0f else 1f
        exo.setMediaItem(MediaItem.fromUri(url))
        exo.prepare()
        exo.playWhenReady = true
    }

    private fun releaseVideoPlayback() {
        currentVideoUrl = null
        player?.stop()
        player?.clearMediaItems()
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

    private fun togglePlayPause() {
        val exo = player ?: return
        if (textureView.visibility != View.VISIBLE) return
        if (exo.isPlaying) exo.pause() else exo.play()
    }

    private fun stepFrame(delta: Int) {
        val exo = player ?: return
        val fps = (DeskSession.info?.fps ?: 24).coerceAtLeast(1)
        val frameMs = 1000L / fps
        exo.pause()
        val dur = exo.duration.coerceAtLeast(0L)
        val next = (exo.currentPosition + delta * frameMs).coerceIn(0L, dur)
        exo.seekTo(next)
        updateSeekDisplay()
    }

    private fun updateSeekDisplay() {
        val exo = player ?: return
        if (scrubBar.visibility != View.VISIBLE) return
        val dur = exo.duration
        if (dur <= 0L) return
        val pos = exo.currentPosition.coerceIn(0L, dur)
        if (!scrubbing) seekBar.progress = ((pos * 1000L) / dur).toInt()
        timeLabel.text = String.format(Locale.US, "%.1f / %.1fs", pos / 1000.0, dur / 1000.0)
    }

    private fun stepTake(delta: Int) {
        val job = currentJob() ?: return
        val ordered = orderedTakes(job)
        if (ordered.size < 2) return
        val idx = ordered.indexOfFirst { it.n == viewingTakeN }
        val nextIdx = (idx + delta).coerceIn(0, ordered.lastIndex)
        if (nextIdx != idx) {
            viewingTakeN = ordered[nextIdx].n
            renderAll(reloadMedia = true)
        }
    }

    private fun stepJob(delta: Int) {
        val idx = jobQueueIds.indexOf(currentJobId)
        val nextId = jobQueueIds.getOrNull(idx + delta) ?: return
        currentJobId = nextId
        selectInitialTake()
        renderAll(reloadMedia = true)
    }

    private fun advanceToNextJobOrStay(completedJobId: String) {
        val idx = jobQueueIds.indexOf(completedJobId)
        val nextId = jobQueueIds.getOrNull(idx + 1) ?: jobQueueIds.getOrNull(idx - 1)
        jobQueueIds = jobQueueIds.filterNot { it == completedJobId }
        if (nextId != null && DeskSession.jobs.any { it.id == nextId }) {
            currentJobId = nextId
            selectInitialTake()
            renderAll(reloadMedia = true)
        } else if (DeskSession.jobs.any { it.id == completedJobId }) {
            renderAll(reloadMedia = false)
        } else {
            finish()
        }
    }

    private fun quickAdoptCurrentTake() {
        val job = currentJob() ?: return
        val take = currentTake(job) ?: return
        if (!take.isMade || busy) return
        adoptTake(job, take)
    }

    private fun adoptTake(job: Job, take: Take) {
        runMutation(
            successToast = "テイク ${take.n} を採用",
            network = { DeskSession.api.chooseTake(job.id, take.n) },
        ) { updated ->
            DeskSession.replaceJob(updated)
            renderAll(reloadMedia = false)
        }
    }

    private fun deleteCurrentTake(job: Job, take: Take) {
        if (job.takes.size <= 1) {
            AlertDialog.Builder(this)
                .setTitle("最後のテイクを削除")
                .setMessage("このテイクが最後のため、仕事ごと削除されます。削除しますか？")
                .setNegativeButton("キャンセル", null)
                .setPositiveButton("削除") { _, _ -> performDeleteTake(job, take) }
                .show()
        } else {
            performDeleteTake(job, take)
        }
    }

    private fun performDeleteTake(job: Job, take: Take) {
        val nextTakeN = TriageLogic.neighborTake(orderedTakes(job), take.n)
        val labelId = DeskSession.currentLabelId
        runMutation(
            successToast = "テイク ${take.n} を削除",
            network = {
                val stoppingJob = DeskSession.api.deleteTake(job.id, take.n)
                if (stoppingJob != null) {
                    // 202 Accepted: take is still stopping on GPU; server sent updated Job
                    stoppingJob to null
                } else {
                    // 204 No Content: take was deleted (either job still has other takes, or job is gone)
                    val freshJobs = DeskSession.api.jobs(labelId)
                    freshJobs.firstOrNull { it.id == job.id } to freshJobs
                }
            },
        ) { (remaining, freshJobs) ->
            if (freshJobs != null) {
                DeskSession.jobs = freshJobs
            }
            if (remaining == null) {
                DeskSession.removeJob(job.id)
                advanceToNextJobOrStay(job.id)
            } else {
                DeskSession.replaceJob(remaining)
                if (nextTakeN != null && remaining.takes.any { it.n == nextTakeN }) {
                    viewingTakeN = nextTakeN
                } else {
                    selectInitialTake()
                }
                renderAll(reloadMedia = true)
            }
        }
    }

    private fun confirmSettle(job: Job, take: Take) {
        val others = job.takes.size - 1
        AlertDialog.Builder(this)
            .setTitle("本採用（他を消す）")
            .setMessage("テイク ${take.n} を本採用し、他の $others 件のテイクを削除しますか？")
            .setNegativeButton("キャンセル", null)
            .setPositiveButton("本採用") { _, _ ->
                runMutation(
                    successToast = "テイク ${take.n} を本採用しました",
                    network = { DeskSession.api.settleTake(job.id, take.n) },
                ) { updated ->
                    DeskSession.replaceJob(updated)
                    if (filter == ListFilter.PENDING && !TriageLogic.needsReview(updated)) {
                        advanceToNextJobOrStay(job.id)
                    } else {
                        viewingTakeN = take.n
                        renderAll(reloadMedia = false)
                    }
                }
            }
            .show()
    }

    private fun runFinish1Mp(job: Job, take: Take) {
        val preset = DeskSession.resolvedUpscale().rough
        val label = preset?.let { "「$it」で 1MP 清書をキューに入れました" } ?: "1MP 清書をキューに入れました"
        runMutation(
            successToast = label,
            network = {
                DeskSession.api.refineTake(
                    jobId = job.id,
                    n = take.n,
                    upscale = false,
                    upscaleMegapixels = 1.0,
                    upscalePreset = preset,
                )
            },
        ) { updated ->
            DeskSession.replaceJob(updated)
            renderAll(reloadMedia = false)
        }
    }

    private fun showRefineCutDialog(job: Job, take: Take) {
        val steps = take.model?.steps ?: 8
        val preset = DeskSession.resolvedUpscale().cut
        val box = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(20), dp(12), dp(20), dp(4))
        }
        val stepsCb = CheckBox(this).apply {
            text = getString(R.string.refine_steps_label, "${steps}step")
            isChecked = true
            textSize = 15f
        }
        val upCb = CheckBox(this).apply {
            text = if (preset != null) "解像度 2 倍化（$preset）" else "解像度 2 倍化"
            isChecked = true
            textSize = 15f
        }
        box.addView(stepsCb)
        box.addView(
            upCb,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                topMargin = dp(8)
            },
        )
        AlertDialog.Builder(this)
            .setTitle("清書")
            .setView(box)
            .setNegativeButton("キャンセル", null)
            .setPositiveButton("実行") { _, _ ->
                if (!stepsCb.isChecked && !upCb.isChecked) return@setPositiveButton
                if (stepsCb.isChecked) {
                    val wantUp = upCb.isChecked
                    runMutation(
                        successToast = if (wantUp) "清書＋2倍化をキューに入れました" else "標準ステップ清書をキューに入れました",
                        network = {
                            DeskSession.api.refineTake(
                                jobId = job.id,
                                n = take.n,
                                upscale = wantUp,
                                upscalePreset = if (wantUp) preset else null,
                            )
                        },
                    ) { updated ->
                        DeskSession.replaceJob(updated)
                        renderAll(reloadMedia = false)
                    }
                } else {
                    runDirectUpscale(job, take)
                }
            }
            .show()
    }

    private fun runDirectUpscale(job: Job, take: Take) {
        val preset = DeskSession.resolvedUpscale().cut
        val msg = preset?.let { "「$it」で 2 倍化をキューに入れました" } ?: "2 倍化をキューに入れました"
        runMutation(
            successToast = msg,
            network = { DeskSession.api.upscaleTake(job.id, take.n, upscalePreset = preset) },
        ) { updated ->
            DeskSession.replaceJob(updated)
            renderAll(reloadMedia = false)
        }
    }

    private fun toggleMilestone(job: Job, take: Take) {
        val next = !job.milestone
        val msg = when {
            job.kind == Kind.STILL && next -> "絵コンテの KF に採用しました"
            job.kind == Kind.STILL -> "絵コンテ KF を解除しました"
            next -> "カット OK にしました"
            else -> "カット OK を解除しました"
        }
        runMutation(
            successToast = msg,
            network = { DeskSession.api.setMilestone(job.id, next, if (next) take.n else null) },
        ) { updated ->
            DeskSession.replaceJob(updated)
            if (next && (filter == ListFilter.PENDING || filter == ListFilter.WORKSHOP)) {
                advanceToNextJobOrStay(job.id)
            } else {
                renderAll(reloadMedia = false)
            }
        }
    }

    private fun toggleArchived(job: Job) {
        val next = !job.archived
        runMutation(
            successToast = if (next) "保管庫へ送りました" else "作業場へ戻しました",
            network = { DeskSession.api.setArchived(job.id, next) },
        ) { updated ->
            DeskSession.replaceJob(updated)
            advanceToNextJobOrStay(job.id)
        }
    }

    private fun rerollTakes(job: Job, take: Take, count: Int) {
        val opts = TriageLogic.rerollQualityOpts(job, take, count)
        val offeredNames = if (job.kind == Kind.STILL) {
            DeskSession.info?.imageModels?.map { it.name }?.toSet()
        } else {
            DeskSession.info?.models?.map { it.name }?.toSet()
        }
        val rawModel = if (job.hasTemplates) null else TriageLogic.takeModelName(job, take)
        val modelName = rawModel?.takeIf { offeredNames == null || it in offeredNames }
        runMutation(
            successToast = "テイクを ＋$count 追加しました",
            network = { DeskSession.api.addTakes(job.id, modelName, opts) },
        ) { updated ->
            DeskSession.replaceJob(updated)
            renderAll(reloadMedia = false)
        }
    }

    private fun captureFrameAsKf(job: Job, take: Take, lastFrame: Boolean) {
        if (busy) return
        val currentBitmap = if (!lastFrame) textureView.bitmap else null
        val posSecs = if (!lastFrame) (player?.currentPosition ?: 0L) / 1000.0 else null
        val videoUrl = DeskSession.api.takeVideoUrl(job.id, take.n)
        runMutation(
            successToast = "作業場へ KF候補を追加しました",
            network = {
                val bmp: Bitmap = currentBitmap ?: run {
                    val retriever = MediaMetadataRetriever()
                    try {
                        retriever.setDataSource(videoUrl, emptyMap())
                        val durMs = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
                            ?.toLongOrNull() ?: 0L
                        val us = (durMs - 40L).coerceAtLeast(0L) * 1000L
                        retriever.getFrameAtTime(us, MediaMetadataRetriever.OPTION_CLOSEST)
                            ?: retriever.getFrameAtTime(us, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                            ?: error("コマを取得できませんでした")
                    } finally {
                        retriever.release()
                    }
                }
                val out = ByteArrayOutputStream()
                bmp.compress(Bitmap.CompressFormat.PNG, 100, out)
                val title = job.instruction.ifBlank { "KF候補" }.take(40)
                DeskSession.api.importKeyframePng(
                    labelId = job.label,
                    pngBytes = out.toByteArray(),
                    title = title,
                    sourceJobId = job.id,
                    sourceTake = take.n,
                    sourceTimeSecs = posSecs,
                )
            },
        ) { created ->
            DeskSession.replaceJob(created)
            renderAll(reloadMedia = false)
        }
    }

    private fun openOverflow(anchor: View) {
        val job = currentJob() ?: return
        val take = currentTake(job)
        val items = mutableListOf<UiKit.MenuItem>()
        if (canRetake(job)) {
            items += UiKit.MenuItem("リテイク（プロンプト編集）", R.drawable.ic_edit) {
                showRetakeDialog(job, take)
            }
        }
        if (job.kind == Kind.VIDEO && TriageLogic.canCompareLastFrames(job)) {
            val active = isShowingLastFrames(job)
            items += UiKit.MenuItem(
                if (active) "動画再生に戻る" else "最後のコマを並べて比較",
                R.drawable.ic_grid,
            ) { setLastFrameMode(!active) }
        }
        items += UiKit.MenuItem("清書設定・接続設定", R.drawable.ic_settings) {
            startActivity(Intent(this, SettingsActivity::class.java))
        }
        items += UiKit.MenuItem("この仕事を丸ごと削除", R.drawable.ic_trash, danger = true) {
            AlertDialog.Builder(this)
                .setTitle("仕事を削除")
                .setMessage("この仕事のすべてのテイクを削除しますか？")
                .setNegativeButton("キャンセル", null)
                .setPositiveButton("削除") { _, _ ->
                    runMutation(
                        successToast = "仕事を削除しました",
                        network = { DeskSession.api.deleteJob(job.id) },
                    ) { remaining ->
                        if (remaining == null) DeskSession.removeJob(job.id) else DeskSession.replaceJob(remaining)
                        advanceToNextJobOrStay(job.id)
                    }
                }
                .show()
        }
        showPopupMenu(anchor, items)
    }

    private fun showRetakeDialog(job: Job, take: Take?) {
        val info = DeskSession.info
        val initial = TriageLogic.buildRetakeDraft(job, take, info)
        var selectedCount = initial.count
        var selectedSeconds = initial.seconds
        var selectedSteps = initial.sampleSteps
        var selectedMp = initial.megapixels
        var selectedModel = initial.model

        val scroll = ScrollView(this).apply { isFillViewport = true }
        val col = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(18), dp(10), dp(18), dp(8))
        }
        scroll.addView(col)

        fun fieldLabel(text: String, topDp: Int = 10) {
            col.addView(
                TextView(this).apply {
                    this.text = text
                    textSize = 12f
                    typeface = Typeface.DEFAULT_BOLD
                    setTextColor(getColor(R.color.muted))
                },
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                    topMargin = dp(topDp)
                    bottomMargin = dp(4)
                },
            )
        }

        fun multilineBox(initialText: String, hint: String, minLinesCount: Int): EditText = EditText(this).apply {
            setText(initialText)
            setSelection(initialText.length)
            this.hint = hint
            textSize = 14f
            setTextColor(getColor(R.color.on_surface))
            setHintTextColor(getColor(R.color.muted))
            background = boxDrawable(R.color.surface, R.color.border, radiusDp = 8)
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
            gravity = Gravity.TOP or Gravity.START
            minLines = minLinesCount
            maxLines = 6
            setPadding(dp(12), dp(10), dp(12), dp(10))
        }

        // Carry-over summary so the user knows pictures and cut binding stay intact
        val carried = buildList {
            if (initial.firstRef != null) add("開始画")
            if (initial.lastRef != null) add("終了画")
            if (initial.baseRef != null) add("元画像")
            if (initial.refPics.isNotEmpty()) add("設定画 ${initial.refPics.size} 枚")
            if (initial.between != null) add("絵コンテ紐づけ")
            else if (initial.cut) add("本動画カット")
        }
        if (carried.isNotEmpty()) {
            col.addView(
                TextView(this).apply {
                    text = getString(R.string.retake_carry_fmt, carried.joinToString("・"))
                    textSize = 12f
                    setTextColor(getColor(R.color.muted))
                    background = boxDrawable(R.color.wash_base, R.color.border, radiusDp = 6)
                    setPadding(dp(10), dp(6), dp(10), dp(6))
                },
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                    bottomMargin = dp(4)
                },
            )
        }

        var settingEdit: EditText? = null
        if (initial.kind == Kind.VIDEO) {
            fieldLabel("設定（場所・見た目・カメラ）", topDp = 6)
            settingEdit = multilineBox(initial.setting, "省略可: 背景やライティングなど固定条件", 2)
            col.addView(settingEdit, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        }

        fieldLabel(if (initial.kind == Kind.VIDEO) "タイムライン（動きの指示）" else "指示（プロンプト）", topDp = 10)
        val instructionEdit = multilineBox(
            initial.instruction,
            if (initial.kind == Kind.VIDEO) "例: ゆっくりこちらを振り返って右手を振る" else "例: 笑顔にして背景を青空にする",
            3,
        )
        col.addView(instructionEdit, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        val stepEdits = mutableListOf<Pair<RetakeStep, EditText>>()
        if (initial.kind == Kind.STILL && initial.steps.isNotEmpty()) {
            initial.steps.forEachIndexed { idx, step ->
                fieldLabel("段 ${idx + 2}", topDp = 8)
                val ed = multilineBox(step.instruction, "追加の指示", 2)
                stepEdits += step to ed
                col.addView(ed, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
            }
        }

        fun <T> addChipRow(label: String, options: List<Pair<T, String>>, current: () -> T, onSelect: (T) -> Unit) {
            fieldLabel(label, topDp = 12)
            val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            val views = mutableListOf<Pair<T, TextView>>()
            fun styleChips() {
                val cur = current()
                for ((value, tv) in views) {
                    val active = value == cur
                    tv.setTextColor(getColor(if (active) R.color.accent else R.color.on_surface))
                    tv.typeface = if (active) Typeface.DEFAULT_BOLD else Typeface.DEFAULT
                    tv.background = rippleBox(
                        fillColorRes = if (active) R.color.accent_subtle else R.color.surface,
                        strokeColorRes = if (active) R.color.accent else R.color.border,
                        radiusDp = 8,
                        strokeDp = if (active) 2 else 1,
                    )
                }
            }
            for ((value, text) in options) {
                val tv = TextView(this).apply {
                    this.text = text
                    textSize = 13f
                    gravity = Gravity.CENTER
                    minHeight = dp(40)
                    setPadding(dp(12), dp(6), dp(12), dp(6))
                    setOnClickListener {
                        onSelect(value)
                        styleChips()
                    }
                }
                views += value to tv
                row.addView(
                    tv,
                    LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                        marginEnd = dp(8)
                    },
                )
            }
            styleChips()
            val hScroll = HorizontalScrollView(this).apply {
                isHorizontalScrollBarEnabled = false
                addView(row)
            }
            col.addView(hScroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        }

        addChipRow(
            label = "生成回数",
            options = listOf(1 to "1 回", 3 to "3 回", 5 to "5 回"),
            current = { selectedCount },
            onSelect = { selectedCount = it },
        )

        if (initial.kind == Kind.VIDEO) {
            val baseQualityOptions = mutableListOf<Pair<Pair<Double?, Int?>, String>>(
                (0.2 to 2) to "0.2MP 2step",
                (0.4 to 2) to "0.4MP 2step",
                (0.4 to null) to "0.4MP 標準",
            )
            val initQ: Pair<Double?, Int?> = (initial.megapixels ?: (info?.videoMegapixels ?: 0.4)) to initial.sampleSteps
            if (baseQualityOptions.none { it.first == initQ }) {
                val mpTxt = initQ.first?.let { "${if (it % 1.0 == 0.0) it.toInt() else it}MP" } ?: "既定"
                val stepTxt = initQ.second?.let { "${it}step" } ?: "標準"
                baseQualityOptions.add(0, initQ to "$mpTxt $stepTxt")
            }
            var curQuality = initQ
            addChipRow(
                label = "品質",
                options = baseQualityOptions,
                current = { curQuality },
                onSelect = {
                    curQuality = it
                    selectedMp = it.first
                    selectedSteps = it.second
                },
            )

            val secOptions = (info?.seconds?.takeIf { it.isNotEmpty() } ?: listOf(1, 3, 5, 8))
                .let { if (selectedSeconds in it) it else (it + selectedSeconds).sorted() }
                .map { it to "${it}秒" }
            addChipRow(
                label = "長さ",
                options = secOptions,
                current = { selectedSeconds },
                onSelect = { selectedSeconds = it },
            )
        }

        val offeredModels = if (initial.kind == Kind.STILL) {
            info?.imageModels?.map { it.name }.orEmpty()
        } else {
            info?.models?.map { it.name }.orEmpty()
        }
        if (offeredModels.size >= 2) {
            fieldLabel("モデル", topDp = 12)
            val spinner = Spinner(this).apply {
                background = boxDrawable(R.color.surface, R.color.border, radiusDp = 8)
                minimumHeight = dp(44)
                setPadding(dp(10), dp(4), dp(10), dp(4))
                adapter = themedSpinnerAdapter(offeredModels)
                val idx = offeredModels.indexOf(selectedModel).coerceAtLeast(0)
                setSelection(idx, false)
                onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener {
                    override fun onItemSelected(parent: android.widget.AdapterView<*>?, view: View?, pos: Int, id: Long) {
                        selectedModel = offeredModels.getOrNull(pos)
                    }
                    override fun onNothingSelected(parent: android.widget.AdapterView<*>?) {}
                }
            }
            col.addView(spinner, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        }

        val errView = TextView(this).apply {
            textSize = 13f
            setTextColor(getColor(R.color.danger))
            visibility = View.GONE
        }
        col.addView(
            errView,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                topMargin = dp(8)
            },
        )

        val dialog = AlertDialog.Builder(this)
            .setTitle(R.string.retake_title)
            .setView(scroll)
            .setNegativeButton("キャンセル", null)
            .setPositiveButton(getString(R.string.retake_send), null)
            .create()
        dialog.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE)
        dialog.show()
        dialog.getButton(AlertDialog.BUTTON_POSITIVE)?.setOnClickListener {
            val nextSetting = settingEdit?.text?.toString()?.trim().orEmpty()
            val nextInstruction = instructionEdit.text.toString().trim()
            if (initial.kind == Kind.VIDEO && nextSetting.isEmpty() && nextInstruction.isEmpty()) {
                errView.text = "設定またはタイムラインを入力してください"
                errView.visibility = View.VISIBLE
                return@setOnClickListener
            }
            if (initial.kind == Kind.STILL && nextInstruction.isEmpty()) {
                errView.text = "プロンプトを入力してください"
                errView.visibility = View.VISIBLE
                return@setOnClickListener
            }
            val nextSteps = stepEdits.mapNotNull { (orig, ed) ->
                val txt = ed.text.toString().trim()
                if (txt.isEmpty()) null else orig.copy(instruction = txt)
            }
            val finalDraft = initial.copy(
                setting = nextSetting,
                instruction = nextInstruction,
                seconds = selectedSeconds,
                model = selectedModel,
                count = selectedCount,
                sampleSteps = selectedSteps,
                megapixels = selectedMp,
                steps = nextSteps,
            )
            dialog.dismiss()
            submitRetake(finalDraft)
        }
    }

    private fun submitRetake(draft: RetakeDraft) {
        val pausedNote = if (DeskSession.holding?.held == true) "（現在一時停止中）" else ""
        val unit = if (draft.kind == Kind.STILL) "枚" else "テイク"
        val toast = "リテイクをキューに追加しました（${draft.count}$unit）$pausedNote"
        runMutation(
            successToast = toast,
            network = { DeskSession.api.createJob(draft) },
        ) { created ->
            DeskSession.replaceJob(created)
            renderAll(reloadMedia = false)
        }
    }

    private inner class LastFrameAdapter : BaseAdapter() {
        override fun getCount(): Int = lastFrameItems.size
        override fun getItem(position: Int): Take = lastFrameItems[position]
        override fun getItemId(position: Int): Long = lastFrameItems[position].n.toLong()

        override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
            val job = currentJob() ?: return View(this@TriageActivity)
            val take = lastFrameItems[position]
            val holder: TileHolder
            val tile: FrameLayout
            if (convertView == null) {
                holder = createTile()
                tile = holder.frame
                tile.tag = holder
            } else {
                tile = convertView as FrameLayout
                holder = tile.tag as TileHolder
            }
            bindTile(holder, job, take)
            return tile
        }

        private fun createTile(): TileHolder {
            val frame = FrameLayout(this@TriageActivity).apply {
                clipToOutline = true
            }
            val image = ImageView(this@TriageActivity).apply {
                scaleType = ImageView.ScaleType.FIT_CENTER
            }
            frame.addView(
                image,
                FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT),
            )
            val selectedTag = TextView(this@TriageActivity).apply {
                text = "選択中"
                textSize = 10f
                typeface = Typeface.DEFAULT_BOLD
                setTextColor(getColor(R.color.on_accent))
                background = boxDrawable(R.color.accent, null, radiusDp = 4, strokeDp = 0)
                setPadding(dp(6), dp(2), dp(6), dp(2))
            }
            frame.addView(
                selectedTag,
                FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                    gravity = Gravity.TOP or Gravity.END
                    setMargins(dp(6), dp(6), dp(6), dp(6))
                },
            )
            val badgeBox = LinearLayout(this@TriageActivity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                background = boxDrawable(R.color.scrim, null, radiusDp = 6, strokeDp = 0)
                setPadding(dp(7), dp(3), dp(7), dp(3))
            }
            val numView = TextView(this@TriageActivity).apply {
                textSize = 12f
                typeface = Typeface.DEFAULT_BOLD
                fontFeatureSettings = "tnum"
            }
            val metaView = TextView(this@TriageActivity).apply {
                textSize = 10f
                setTextColor(getColor(R.color.on_scrim_muted))
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
                setPadding(dp(5), 0, 0, 0)
            }
            badgeBox.addView(numView)
            badgeBox.addView(metaView)
            frame.addView(
                badgeBox,
                FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                    gravity = Gravity.BOTTOM or Gravity.START
                    setMargins(dp(6), dp(6), dp(6), dp(6))
                },
            )
            return TileHolder(frame, image, selectedTag, numView, metaView)
        }

        private fun bindTile(h: TileHolder, job: Job, take: Take) {
            val cols = lastFrameGrid.numColumns.coerceAtLeast(2)
            val rawGridW = lastFrameGrid.width.takeIf { it > 0 }
                ?: stageBox.width.takeIf { it > 0 }
                ?: resources.displayMetrics.widthPixels
            val gridW = (rawGridW - lastFrameGrid.paddingLeft - lastFrameGrid.paddingRight).coerceAtLeast(dp(200))
            val tileW = ((gridW - dp(8) * (cols - 1)) / cols).coerceAtLeast(dp(110))
            val aspectH = when (job.shape) {
                "wide" -> (tileW * 9) / 16
                "tall" -> (tileW * 16) / 9
                else -> tileW
            }
            val availGridH = lastFrameGrid.height.takeIf { it > 0 }
                ?: (stageBox.height - topBar.height - dp(48)).coerceAtLeast(dp(360))
            val maxH = ((availGridH - dp(28)) / 2).coerceAtLeast(dp(150))
            val tileH = aspectH.coerceIn(dp(100), maxH)
            val existingLp = h.frame.layoutParams as? AbsListView.LayoutParams
            if (existingLp == null || existingLp.height != tileH) {
                h.frame.layoutParams = AbsListView.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, tileH)
            }

            val selected = take.n == viewingTakeN
            val adopted = job.chosen == take.n
            h.frame.background = boxDrawable(
                fillColorRes = R.color.stage_bg,
                strokeColorRes = if (selected) R.color.accent else R.color.border,
                radiusDp = 8,
                strokeDp = if (selected) 2 else 1,
            )
            h.selectedTag.visibility = if (selected) View.VISIBLE else View.GONE
            h.numView.text = if (adopted) "★${take.n}" else "#${take.n}"
            h.numView.setTextColor(getColor(if (adopted) R.color.accent else R.color.on_scrim))

            val distinctModels = lastFrameItems.mapNotNull { TriageLogic.takeModelName(job, it) }.distinct().size
            val metaParts = buildList {
                if (distinctModels >= 2) TriageLogic.takeModelName(job, take)?.let(::add)
                if (take.upscaleMegapixels != null) add("1MP")
                else if (take.upscaledFrom != null || take.upscale) add("2倍")
            }
            if (metaParts.isNotEmpty()) {
                h.metaView.text = metaParts.joinToString(" ")
                h.metaView.visibility = View.VISIBLE
            } else {
                h.metaView.visibility = View.GONE
            }

            ThumbLoader.loadVideoLastFrame(
                h.image,
                DeskSession.api.takeVideoUrl(job.id, take.n),
                maxSidePx = 540,
            )
        }
    }

    private class TileHolder(
        val frame: FrameLayout,
        val image: ImageView,
        val selectedTag: TextView,
        val numView: TextView,
        val metaView: TextView,
    )

    private fun refreshLabelSilent() {
        val labelId = DeskSession.currentLabelId
        UiKit.ioExecutor.execute {
            runCatching { DeskSession.api.jobs(labelId) }.onSuccess { jobs ->
                UiKit.mainHandler.post {
                    val prevTake = currentJob()?.let { currentTake(it) }
                    DeskSession.jobs = jobs
                    val nowTake = currentJob()?.let { currentTake(it) }
                    val becameReady = prevTake?.isMade != true && nowTake?.isMade == true
                    renderAll(reloadMedia = becameReady)
                }
            }
        }
    }

    private fun <T> runMutation(
        successToast: String,
        network: () -> T,
        onDone: (T) -> Unit,
    ) {
        if (busy) return
        busy = true
        currentJob()?.let { renderActions(it, currentTake(it)) }
        UiKit.ioExecutor.execute {
            val result = runCatching(network)
            UiKit.mainHandler.post {
                busy = false
                result.onSuccess { value ->
                    Toast.makeText(this, successToast, Toast.LENGTH_SHORT).show()
                    onDone(value)
                }.onFailure { err ->
                    Toast.makeText(this, err.message ?: "操作に失敗しました", Toast.LENGTH_SHORT).show()
                    renderAll(reloadMedia = false)
                }
            }
        }
    }
}
