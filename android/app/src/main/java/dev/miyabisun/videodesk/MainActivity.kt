package dev.miyabisun.videodesk

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.graphics.Typeface
import android.os.Bundle
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.widget.BaseAdapter
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.TextView
import android.widget.Toast
import androidx.swiperefreshlayout.widget.SwipeRefreshLayout
import dev.miyabisun.videodesk.UiKit.boxDrawable
import dev.miyabisun.videodesk.UiKit.dp
import dev.miyabisun.videodesk.UiKit.hairline
import dev.miyabisun.videodesk.UiKit.ripple
import dev.miyabisun.videodesk.UiKit.rippleBox
import dev.miyabisun.videodesk.UiKit.showPopupMenu
import dev.miyabisun.videodesk.UiKit.themeLabel
import org.json.JSONException
import java.io.IOException

/**
 * Landing screen optimized for rapid mobile triage:
 * compact label/hold header -> 4-tab filter strip -> one-tap "続けて選別する" launch -> dense job cards.
 */
class MainActivity : Activity() {
    private lateinit var labelChip: TextView
    private lateinit var holdButton: ImageButton
    private lateinit var holdBanner: LinearLayout
    private lateinit var holdBannerText: TextView
    private lateinit var filterRow: LinearLayout
    private lateinit var errorBanner: LinearLayout
    private lateinit var errorText: TextView
    private lateinit var ctaContainer: FrameLayout
    private lateinit var ctaButton: TextView
    private lateinit var swipeRefresh: SwipeRefreshLayout
    private lateinit var listView: ListView
    private lateinit var emptyView: LinearLayout
    private lateinit var emptyMessage: TextView
    private lateinit var emptyAction: TextView

    private val adapter = JobListAdapter()
    private var visibleJobs: List<Job> = emptyList()
    private var loading = false
    private val pollRunnable = Runnable {
        if (DeskSession.jobs.any { j -> j.takes.any { it.isInFlight } }) {
            refreshAll(silent = true)
        }
        schedulePoll()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        DeskSession.ensureLoaded(this)
        UiKit.applyTheme(this, DeskSession.config.theme)
        buildLayout()
    }

    override fun onResume() {
        super.onResume()
        DeskSession.ensureLoaded(this)
        renderState()
        refreshAll(silent = DeskSession.jobs.isNotEmpty())
        schedulePoll()
    }

    override fun onPause() {
        super.onPause()
        UiKit.mainHandler.removeCallbacks(pollRunnable)
    }

    private fun schedulePoll() {
        UiKit.mainHandler.removeCallbacks(pollRunnable)
        UiKit.mainHandler.postDelayed(pollRunnable, 4000L)
    }

    private fun buildLayout() {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(getColor(R.color.surface))
        }

        // Top app header (48dp + status bar inset)
        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(getColor(R.color.wash_base))
            minimumHeight = dp(48)
        }
        root.addView(header, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        labelChip = TextView(this).apply {
            text = DeskSession.currentLabelId
            textSize = 17f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(getColor(R.color.on_surface))
            gravity = Gravity.CENTER_VERTICAL
            minHeight = dp(48)
            setPadding(dp(16), 0, dp(12), 0)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            setCompoundDrawablesRelativeWithIntrinsicBounds(0, 0, R.drawable.ic_chevron_down, 0)
            compoundDrawablePadding = dp(6)
            background = ripple()
            setOnClickListener { openLabelMenu() }
        }
        header.addView(labelChip, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        header.addView(View(this), LinearLayout.LayoutParams(0, 1, 1f))

        holdButton = ImageButton(this).apply {
            setImageResource(R.drawable.ic_pause)
            contentDescription = getString(R.string.hold_pause)
            background = ripple()
            setOnClickListener { toggleHold() }
        }
        header.addView(holdButton, LinearLayout.LayoutParams(dp(48), dp(48)))

        val menuButton = ImageButton(this).apply {
            setImageResource(R.drawable.ic_menu)
            contentDescription = getString(R.string.menu_button)
            background = ripple()
            setOnClickListener { openHeaderMenu(this) }
        }
        header.addView(menuButton, LinearLayout.LayoutParams(dp(48), dp(48)).apply { marginEnd = dp(4) })

        hairline(root)

        // Hold status banner (only visible while paused)
        holdBanner = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(getColor(R.color.accent_subtle))
            setPadding(dp(16), dp(8), dp(12), dp(8))
            visibility = View.GONE
        }
        holdBannerText = TextView(this).apply {
            textSize = 13f
            setTextColor(getColor(R.color.on_surface))
        }
        holdBanner.addView(holdBannerText, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        val resumeChip = TextView(this).apply {
            text = "再開"
            textSize = 13f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(getColor(R.color.on_accent))
            background = rippleBox(R.color.accent, null, radiusDp = 6)
            gravity = Gravity.CENTER
            minHeight = dp(36)
            setPadding(dp(14), dp(6), dp(14), dp(6))
            setOnClickListener { toggleHold() }
        }
        holdBanner.addView(resumeChip, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        root.addView(holdBanner, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        // Filter tab strip (選別待ち / 作業場 / 絵コンテ / 保管庫)
        val filterScroll = HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            setBackgroundColor(getColor(R.color.wash_raised))
        }
        filterRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(dp(8), 0, dp(8), 0)
        }
        filterScroll.addView(filterRow)
        root.addView(filterScroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(44)))
        hairline(root)

        // Connection / API error banner
        errorBanner = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = boxDrawable(R.color.danger_subtle, R.color.danger, radiusDp = 8)
            setPadding(dp(12), dp(10), dp(12), dp(10))
            visibility = View.GONE
        }
        errorText = TextView(this).apply {
            textSize = 13f
            setTextColor(getColor(R.color.danger))
            gravity = Gravity.CENTER_VERTICAL
            setCompoundDrawablesRelativeWithIntrinsicBounds(R.drawable.ic_error, 0, 0, 0)
            compoundDrawablePadding = dp(8)
        }
        errorBanner.addView(errorText)
        val errorActions = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(8), 0, 0)
        }
        errorActions.addView(
            TextView(this).apply {
                text = getString(R.string.retry)
                textSize = 13f
                typeface = Typeface.DEFAULT_BOLD
                setTextColor(getColor(R.color.danger))
                background = rippleBox(R.color.surface_raised, R.color.danger, radiusDp = 6)
                minHeight = dp(40)
                gravity = Gravity.CENTER
                setPadding(dp(14), dp(6), dp(14), dp(6))
                setOnClickListener { refreshAll(silent = false) }
            },
        )
        errorActions.addView(
            TextView(this).apply {
                text = "接続先を設定"
                textSize = 13f
                typeface = Typeface.DEFAULT_BOLD
                setTextColor(getColor(R.color.on_surface))
                background = rippleBox(R.color.surface_raised, R.color.border, radiusDp = 6)
                minHeight = dp(40)
                gravity = Gravity.CENTER
                setPadding(dp(14), dp(6), dp(14), dp(6))
                setOnClickListener { startActivity(Intent(this@MainActivity, SettingsActivity::class.java)) }
            },
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                marginStart = dp(8)
            },
        )
        errorBanner.addView(errorActions)
        root.addView(
            errorBanner,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                setMargins(dp(12), dp(10), dp(12), 0)
            },
        )

        // Primary one-tap triage CTA banner for 選別待ち
        ctaContainer = FrameLayout(this).apply {
            setPadding(dp(12), dp(10), dp(12), dp(4))
            visibility = View.GONE
        }
        ctaButton = TextView(this).apply {
            textSize = 15f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(getColor(R.color.on_accent))
            background = rippleBox(R.color.accent, null, radiusDp = 8)
            gravity = Gravity.CENTER
            minHeight = dp(48)
            setPadding(dp(16), dp(10), dp(16), dp(10))
            setOnClickListener {
                visibleJobs.firstOrNull()?.let { openTriage(it.id) }
            }
        }
        ctaContainer.addView(ctaButton, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        root.addView(ctaContainer, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        // Main swipe-to-refresh list + empty state
        swipeRefresh = SwipeRefreshLayout(this).apply {
            setColorSchemeColors(getColor(R.color.accent))
            setProgressBackgroundColorSchemeColor(getColor(R.color.surface_raised))
            setOnRefreshListener { refreshAll(silent = false) }
        }
        val bodyBox = FrameLayout(this)
        listView = ListView(this).apply {
            divider = null
            dividerHeight = 0
            clipToPadding = false
            setPadding(dp(12), dp(6), dp(12), dp(24))
            adapter = this@MainActivity.adapter
            setOnItemClickListener { _, _, pos, _ ->
                visibleJobs.getOrNull(pos)?.let { openTriage(it.id) }
            }
            setOnItemLongClickListener { _, _, pos, _ ->
                visibleJobs.getOrNull(pos)?.let { showJobLongPressDialog(it) }
                true
            }
        }
        bodyBox.addView(listView, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        // SwipeRefreshLayout wraps bodyBox (FrameLayout) to overlay emptyView, so delegate
        // scroll-up detection to listView; allow pull-to-refresh only when item 0's top edge
        // sits inside the viewport.
        swipeRefresh.setOnChildScrollUpCallback { _, _ ->
            listView.visibility == View.VISIBLE && (
                listView.canScrollVertically(-1) || TriageLogic.canListScrollUp(
                    childCount = listView.childCount,
                    firstVisiblePosition = listView.firstVisiblePosition,
                    firstChildTop = listView.getChildAt(0)?.top ?: 0,
                    listPaddingTop = listView.paddingTop,
                )
            )
        }

        emptyView = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setPadding(dp(24), dp(48), dp(24), dp(48))
            visibility = View.GONE
        }
        emptyMessage = TextView(this).apply {
            textSize = 15f
            setTextColor(getColor(R.color.muted))
            gravity = Gravity.CENTER
        }
        emptyAction = TextView(this).apply {
            text = "作業場を見る"
            textSize = 14f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(getColor(R.color.accent))
            background = rippleBox(R.color.accent_subtle, R.color.accent, radiusDp = 8)
            gravity = Gravity.CENTER
            minHeight = dp(48)
            setPadding(dp(18), dp(10), dp(18), dp(10))
            setOnClickListener {
                DeskSession.currentFilter = ListFilter.WORKSHOP
                renderState()
            }
        }
        emptyView.addView(emptyMessage)
        emptyView.addView(
            emptyAction,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                topMargin = dp(14)
            },
        )
        bodyBox.addView(emptyView, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        swipeRefresh.addView(bodyBox)
        root.addView(swipeRefresh, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        root.setOnApplyWindowInsetsListener { _, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            root.setPadding(bars.left, 0, bars.right, bars.bottom)
            header.setPadding(0, bars.top, 0, 0)
            insets
        }
        setContentView(root)
    }

    private fun refreshAll(silent: Boolean) {
        if (loading) return
        loading = true
        if (!silent) swipeRefresh.isRefreshing = true
        val api = DeskSession.api
        val requestedLabel = DeskSession.currentLabelId
        UiKit.ioExecutor.execute {
            try {
                val info = api.info()
                val labels = api.labels()
                val resolvedLabel = labels.firstOrNull { it.id == requestedLabel }?.id
                    ?: labels.firstOrNull { !it.r18 }?.id
                    ?: labels.firstOrNull()?.id
                    ?: "default"
                val jobs = api.jobs(resolvedLabel)
                val holding = runCatching { api.holding() }.getOrNull()
                UiKit.mainHandler.post {
                    loading = false
                    swipeRefresh.isRefreshing = false
                    DeskSession.info = info
                    DeskSession.labels = labels
                    DeskSession.selectLabel(this, resolvedLabel)
                    DeskSession.jobs = jobs
                    DeskSession.holding = holding
                    errorBanner.visibility = View.GONE
                    renderState()
                }
            } catch (e: Exception) {
                UiKit.mainHandler.post {
                    loading = false
                    swipeRefresh.isRefreshing = false
                    val detail = (e.message ?: e.javaClass.simpleName).let {
                        if (it.length > 200) it.take(200) + "…" else it
                    }
                    val target = api.activeBaseUrl.ifEmpty { DeskSession.config.primaryUrl }
                    val resId = when (e) {
                        is DeskRefusedException -> R.string.api_error
                        is JSONException -> R.string.parse_error
                        is IOException -> R.string.conn_error
                        else -> R.string.parse_error
                    }
                    errorText.text = getString(resId, target, detail)
                    errorBanner.visibility = View.VISIBLE
                    renderState()
                }
            }
        }
    }

    private fun renderState() {
        val currentLabel = DeskSession.labels.firstOrNull { it.id == DeskSession.currentLabelId }
        labelChip.text = currentLabel?.let {
            if (it.r18) "${it.name} (R18)" else it.name
        } ?: DeskSession.currentLabelId

        // Hold icon + banner
        val hold = DeskSession.holding
        val paused = hold?.held == true
        holdButton.setImageResource(if (paused) R.drawable.ic_play else R.drawable.ic_pause)
        holdButton.contentDescription = getString(if (paused) R.string.hold_resume else R.string.hold_pause)
        holdButton.setColorFilter(getColor(if (paused) R.color.accent else R.color.on_surface))
        if (hold != null && hold.held) {
            holdBannerText.text = getString(R.string.hold_banner, hold.making, hold.queued)
            holdBanner.visibility = View.VISIBLE
        } else {
            holdBanner.visibility = View.GONE
        }

        // Filter tabs with live counts
        val allJobs = DeskSession.jobs
        val counts = mapOf(
            ListFilter.PENDING to TriageLogic.filterJobs(allJobs, ListFilter.PENDING).size,
            ListFilter.WORKSHOP to TriageLogic.filterJobs(allJobs, ListFilter.WORKSHOP).size,
            ListFilter.STORYBOARD to TriageLogic.filterJobs(allJobs, ListFilter.STORYBOARD).size,
            ListFilter.ARCHIVE to TriageLogic.filterJobs(allJobs, ListFilter.ARCHIVE).size,
        )
        filterRow.removeAllViews()
        val tabs = listOf(
            ListFilter.PENDING to getString(R.string.tab_pending),
            ListFilter.WORKSHOP to getString(R.string.tab_workshop),
            ListFilter.STORYBOARD to getString(R.string.tab_storyboard),
            ListFilter.ARCHIVE to getString(R.string.tab_archive),
        )
        for ((filter, title) in tabs) {
            val active = DeskSession.currentFilter == filter
            val count = counts[filter] ?: 0
            val tabBox = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER
                background = ripple()
                setOnClickListener {
                    DeskSession.currentFilter = filter
                    renderState()
                }
            }
            val labelView = TextView(this).apply {
                text = if (count > 0) "$title $count" else title
                textSize = 14f
                typeface = if (active) Typeface.DEFAULT_BOLD else Typeface.DEFAULT
                setTextColor(getColor(if (active) R.color.accent else R.color.muted))
                gravity = Gravity.CENTER
                setPadding(dp(12), 0, dp(12), 0)
            }
            tabBox.addView(labelView, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, 0, 1f))
            val bar = View(this).apply {
                setBackgroundColor(getColor(if (active) R.color.accent else android.R.color.transparent))
            }
            tabBox.addView(bar, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(2)))
            filterRow.addView(tabBox, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.MATCH_PARENT))
        }

        visibleJobs = TriageLogic.filterJobs(allJobs, DeskSession.currentFilter)
        adapter.notifyDataSetChanged()

        if (DeskSession.currentFilter == ListFilter.PENDING && visibleJobs.isNotEmpty()) {
            ctaButton.text = getString(R.string.start_triage, visibleJobs.size)
            ctaContainer.visibility = View.VISIBLE
        } else {
            ctaContainer.visibility = View.GONE
        }

        if (visibleJobs.isEmpty() && errorBanner.visibility != View.VISIBLE) {
            emptyView.visibility = View.VISIBLE
            emptyMessage.text = when (DeskSession.currentFilter) {
                ListFilter.PENDING -> "選別待ちはありません"
                ListFilter.WORKSHOP -> "作業場に仕事がありません"
                ListFilter.STORYBOARD -> "絵コンテに登録された KF・カットはまだありません"
                ListFilter.ARCHIVE -> "保管庫は空です"
            }
            emptyAction.visibility = if (DeskSession.currentFilter == ListFilter.PENDING && (counts[ListFilter.WORKSHOP] ?: 0) > 0) {
                View.VISIBLE
            } else {
                View.GONE
            }
        } else {
            emptyView.visibility = View.GONE
        }
    }

    private fun openLabelMenu() {
        val labels = DeskSession.labels
        if (labels.isEmpty()) {
            refreshAll(silent = false)
            return
        }
        val items = labels.map { l ->
            val mark = if (l.id == DeskSession.currentLabelId) "✓ " else ""
            val tag = if (l.r18) " (R18)" else ""
            UiKit.MenuItem("$mark${l.name}$tag（${l.jobs}）") {
                if (l.id != DeskSession.currentLabelId) {
                    DeskSession.selectLabel(this, l.id)
                    DeskSession.jobs = emptyList()
                    renderState()
                    refreshAll(silent = false)
                }
            }
        }
        showPopupMenu(labelChip, items)
    }

    private fun openHeaderMenu(anchor: View) {
        val themeName = themeLabel(DeskSession.config.theme)
        val items = listOf(
            UiKit.MenuItem(getString(R.string.menu_preview), R.drawable.ic_play) {
                if (TriageLogic.previewVideos(DeskSession.jobs).isEmpty()) {
                    Toast.makeText(this, "再生できる完成動画がありません", Toast.LENGTH_SHORT).show()
                } else {
                    startActivity(Intent(this, PreviewActivity::class.java))
                }
            },
            UiKit.MenuItem(getString(R.string.menu_theme, themeName), R.drawable.ic_moon) {
                showThemeDialog()
            },
            UiKit.MenuItem(getString(R.string.menu_settings), R.drawable.ic_settings) {
                startActivity(Intent(this, SettingsActivity::class.java))
            },
        )
        showPopupMenu(anchor, items)
    }

    private fun showThemeDialog() {
        val options = listOf(
            ThemePref.DARK to getString(R.string.theme_dark),
            ThemePref.LIGHT to getString(R.string.theme_light),
            ThemePref.AUTO to getString(R.string.theme_auto),
        )
        val checked = options.indexOfFirst { it.first == DeskSession.config.theme }.coerceAtLeast(0)
        AlertDialog.Builder(this)
            .setTitle("テーマ")
            .setSingleChoiceItems(options.map { it.second }.toTypedArray(), checked) { dialog, which ->
                val chosen = options[which].first
                dialog.dismiss()
                if (chosen != DeskSession.config.theme || !DeskSession.config.themeExplicit) {
                    DeskSession.applyConfig(
                        this,
                        DeskSession.config.copy(theme = chosen, themeExplicit = true),
                    )
                    UiKit.applyTheme(this, chosen)
                    recreate()
                }
            }
            .setNegativeButton("キャンセル", null)
            .show()
    }

    private fun toggleHold() {
        val nextPaused = DeskSession.holding?.held != true
        UiKit.ioExecutor.execute {
            runCatching { DeskSession.api.setHold(nextPaused) }.onSuccess { updated ->
                UiKit.mainHandler.post {
                    DeskSession.holding = updated
                    renderState()
                }
            }.onFailure { err ->
                UiKit.mainHandler.post {
                    Toast.makeText(this, err.message ?: "切り替えに失敗しました", Toast.LENGTH_SHORT).show()
                }
            }
        }
    }

    private fun openTriage(jobId: String) {
        val intent = Intent(this, TriageActivity::class.java).apply {
            putExtra(TriageActivity.EXTRA_JOB_ID, jobId)
            putExtra(TriageActivity.EXTRA_FILTER, DeskSession.currentFilter.name)
        }
        startActivity(intent)
    }

    private fun showJobLongPressDialog(job: Job) {
        val archiveLabel = if (job.archived) "作業場へ戻す" else "保管庫へ送る"
        val items = arrayOf("選別を開く", archiveLabel, "この仕事を削除")
        AlertDialog.Builder(this)
            .setTitle(job.instruction.ifBlank { TriageLogic.roleLabel(job) })
            .setItems(items) { _, which ->
                when (which) {
                    0 -> openTriage(job.id)
                    1 -> mutateJob { DeskSession.api.setArchived(job.id, !job.archived) }
                    2 -> confirmDeleteJob(job)
                }
            }
            .show()
    }

    private fun confirmDeleteJob(job: Job) {
        AlertDialog.Builder(this)
            .setTitle("仕事を削除")
            .setMessage("「${job.instruction.take(40)}」のすべてのテイクを削除しますか？")
            .setNegativeButton("キャンセル", null)
            .setPositiveButton("削除") { _, _ ->
                UiKit.ioExecutor.execute {
                    runCatching { DeskSession.api.deleteJob(job.id) }.onSuccess { remaining ->
                        UiKit.mainHandler.post {
                            if (remaining == null) DeskSession.removeJob(job.id) else DeskSession.replaceJob(remaining)
                            renderState()
                        }
                    }.onFailure { err ->
                        UiKit.mainHandler.post {
                            Toast.makeText(this, err.message ?: "削除に失敗しました", Toast.LENGTH_SHORT).show()
                        }
                    }
                }
            }
            .show()
    }

    private fun mutateJob(block: () -> Job) {
        UiKit.ioExecutor.execute {
            runCatching(block).onSuccess { updated ->
                UiKit.mainHandler.post {
                    DeskSession.replaceJob(updated)
                    renderState()
                }
            }.onFailure { err ->
                UiKit.mainHandler.post {
                    Toast.makeText(this, err.message ?: "更新に失敗しました", Toast.LENGTH_SHORT).show()
                }
            }
        }
    }

    private inner class JobListAdapter : BaseAdapter() {
        override fun getCount(): Int = visibleJobs.size
        override fun getItem(position: Int): Job = visibleJobs[position]
        override fun getItemId(position: Int): Long = visibleJobs[position].id.hashCode().toLong()

        override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
            val holder: RowHolder
            val row: View
            if (convertView == null) {
                holder = createRow()
                row = holder.wrapper
                row.tag = holder
            } else {
                row = convertView
                holder = convertView.tag as RowHolder
            }
            bindRow(holder, visibleJobs[position])
            return row
        }

        private fun createRow(): RowHolder {
            val wrapper = FrameLayout(this@MainActivity).apply {
                setPadding(0, dp(4), 0, dp(4))
            }
            val card = LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                background = rippleBox(R.color.surface_raised, R.color.border, radiusDp = 10)
                setPadding(dp(10), dp(10), dp(12), dp(10))
            }
            val thumbBox = FrameLayout(this@MainActivity).apply {
                background = boxDrawable(R.color.stage_bg, R.color.border, radiusDp = 6)
                clipToOutline = true
            }
            val thumb = ImageView(this@MainActivity).apply {
                scaleType = ImageView.ScaleType.CENTER_CROP
            }
            thumbBox.addView(thumb, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
            val kindChip = TextView(this@MainActivity).apply {
                textSize = 10f
                typeface = Typeface.DEFAULT_BOLD
                setTextColor(getColor(R.color.on_scrim))
                background = boxDrawable(R.color.scrim, null, radiusDp = 4, strokeDp = 0)
                setPadding(dp(5), dp(1), dp(5), dp(1))
            }
            thumbBox.addView(
                kindChip,
                FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                    gravity = Gravity.BOTTOM or Gravity.END
                    setMargins(dp(4), dp(4), dp(4), dp(4))
                },
            )
            card.addView(thumbBox, LinearLayout.LayoutParams(dp(72), dp(92)))

            val meta = LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(dp(12), 0, 0, 0)
            }
            val badgeRow = LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            val title = TextView(this@MainActivity).apply {
                textSize = 15f
                setTextColor(getColor(R.color.on_surface))
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
                setLineSpacing(0f, 1.25f)
            }
            val sub = TextView(this@MainActivity).apply {
                textSize = 12f
                setTextColor(getColor(R.color.muted))
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
            }
            meta.addView(badgeRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
            meta.addView(
                title,
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                    topMargin = dp(4)
                },
            )
            meta.addView(
                sub,
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                    topMargin = dp(4)
                },
            )
            card.addView(meta, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            wrapper.addView(card, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
            return RowHolder(wrapper, thumb, kindChip, badgeRow, title, sub)
        }

        private fun bindRow(h: RowHolder, job: Job) {
            val shown = job.takes.firstOrNull { it.n == job.take } ?: job.takes.lastOrNull()
            val api = DeskSession.api
            val fallbackPic = (job.pictures.first ?: job.pictures.base)?.let { api.jobPictureUrl(job.id, it.file) }

            if (job.kind == Kind.STILL && shown?.isMade == true) {
                ThumbLoader.loadImage(h.thumb, api.takeStillUrl(job.id, shown.n), api, 320)
            } else if (job.kind == Kind.VIDEO && shown?.isMade == true) {
                ThumbLoader.loadVideoThumb(h.thumb, api.takeVideoUrl(job.id, shown.n), fallbackPic, api, 320)
            } else if (fallbackPic != null) {
                ThumbLoader.loadImage(h.thumb, fallbackPic, api, 320)
            } else {
                h.thumb.tag = null
                h.thumb.setImageDrawable(null)
            }

            h.kindChip.text = if (job.kind == Kind.STILL) "静止画" else "${job.seconds}s"

            h.badgeRow.removeAllViews()
            fun addPill(text: String, bg: Int = R.color.wash_base, fg: Int = R.color.muted, stroke: Int? = R.color.border) {
                val pill = UiKit.run { badge(text, bg, fg, stroke) }
                h.badgeRow.addView(
                    pill,
                    LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                        marginEnd = dp(5)
                    },
                )
            }
            addPill(TriageLogic.roleLabel(job))
            val doneCount = job.takes.count { it.isMade }
            val inFlightCount = job.takes.count { it.isInFlight }
            if (inFlightCount > 0) {
                addPill("生成中 $inFlightCount", R.color.accent_subtle, R.color.accent, R.color.accent)
            }
            if (job.chosen != null) {
                addPill("採用 #${job.chosen}", R.color.accent_subtle, R.color.accent, R.color.accent)
            } else if (doneCount > 0) {
                addPill("完了 $doneCount/${job.takes.size}")
            }
            if (shown != null) {
                TriageLogic.takeBadges(shown).take(2).forEach { addPill(it) }
            }

            h.title.text = job.instruction.ifBlank { job.setting.orEmpty().ifBlank { "（無題）" } }
            val modelName = shown?.let { TriageLogic.takeModelName(job, it) }
            val parts = listOfNotNull(
                modelName,
                shown?.upscalePreset,
                if (doneCount == 0 && shown != null) TriageLogic.phaseLabel(shown) else null,
            )
            h.sub.text = parts.joinToString(" ・ ").ifEmpty { "テイク ${job.takes.size} 件" }
        }
    }

    private class RowHolder(
        val wrapper: View,
        val thumb: ImageView,
        val kindChip: TextView,
        val badgeRow: LinearLayout,
        val title: TextView,
        val sub: TextView,
    )
}
