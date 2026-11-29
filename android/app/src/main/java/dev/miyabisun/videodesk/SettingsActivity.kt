package dev.miyabisun.videodesk

import android.app.Activity
import android.graphics.Typeface
import android.os.Bundle
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.widget.AdapterView
import android.widget.EditText
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Spinner
import android.widget.Switch
import android.widget.TextView
import android.widget.Toast
import dev.miyabisun.videodesk.UiKit.boxDrawable
import dev.miyabisun.videodesk.UiKit.dp
import dev.miyabisun.videodesk.UiKit.hairline
import dev.miyabisun.videodesk.UiKit.ripple
import dev.miyabisun.videodesk.UiKit.rippleBox
import dev.miyabisun.videodesk.UiKit.themedSpinnerAdapter

/** Settings screen: server URL + connection check, upscale presets (`清書設定`), theme, and default mute. */
class SettingsActivity : Activity() {
    private lateinit var primaryEdit: EditText
    private lateinit var fallbackEdit: EditText
    private lateinit var statusView: TextView
    private lateinit var upscaleSection: LinearLayout
    private var roughSpinner: Spinner? = null
    private var cutSpinner: Spinner? = null
    private var presetNames: List<String> = emptyList()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        DeskSession.ensureLoaded(this)
        buildLayout()
        populateUpscalePresets()
    }

    private fun buildLayout() {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(getColor(R.color.surface))
        }
        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(getColor(R.color.wash_base))
            minimumHeight = dp(48)
        }
        header.addView(
            ImageButton(this).apply {
                setImageResource(R.drawable.ic_back)
                contentDescription = getString(R.string.back)
                background = ripple()
                setOnClickListener { finish() }
            },
            LinearLayout.LayoutParams(dp(48), dp(48)),
        )
        header.addView(
            TextView(this).apply {
                text = getString(R.string.settings_title)
                textSize = 17f
                typeface = Typeface.DEFAULT_BOLD
                setTextColor(getColor(R.color.on_surface))
                setPadding(dp(4), 0, dp(16), 0)
            },
        )
        root.addView(header, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        hairline(root)

        val scroll = ScrollView(this).apply { isFillViewport = true }
        val col = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(16), dp(16), dp(32))
        }
        scroll.addView(col)
        root.addView(scroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        // Section 1: Server connection
        sectionTitle(col, "接続先サーバー")
        fieldLabel(col, "優先 URL（Tailscale 等）")
        primaryEdit = urlField(DeskSession.config.primaryUrl)
        col.addView(primaryEdit, matchWrap(top = 4))

        fieldLabel(col, "予備 URL（LAN 等・任意）", top = 12)
        fallbackEdit = urlField(DeskSession.config.fallbackUrl)
        col.addView(fallbackEdit, matchWrap(top = 4))

        val connRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        connRow.addView(
            TextView(this).apply {
                text = "保存して接続テスト"
                textSize = 14f
                typeface = Typeface.DEFAULT_BOLD
                setTextColor(getColor(R.color.on_accent))
                background = rippleBox(R.color.accent, null, radiusDp = 8)
                gravity = Gravity.CENTER
                minHeight = dp(48)
                setPadding(dp(18), dp(10), dp(18), dp(10))
                setOnClickListener { saveAndTestConnection() }
            },
        )
        col.addView(connRow, matchWrap(top = 12))

        statusView = TextView(this).apply {
            textSize = 13f
            setTextColor(getColor(R.color.muted))
            text = DeskSession.info?.let { "接続中: video-desk v${it.version}（プリセット ${it.upscalePresets.size} 件）" }
                ?: "未接続"
        }
        col.addView(statusView, matchWrap(top = 8))

        // Section 2: Refine / Upscale presets (清書設定)
        sectionTitle(col, "清書設定", top = 24)
        upscaleSection = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        col.addView(upscaleSection, matchWrap(top = 6))

        // Section 3: Theme & playback
        sectionTitle(col, "表示と再生", top = 24)
        fieldLabel(col, "テーマ")
        val themeOptions = listOf(
            ThemePref.DARK to getString(R.string.theme_dark),
            ThemePref.LIGHT to getString(R.string.theme_light),
            ThemePref.AUTO to getString(R.string.theme_auto),
        )
        val themeSpinner = Spinner(this).apply {
            background = boxDrawable(R.color.surface_raised, R.color.border, radiusDp = 8)
            minimumHeight = dp(48)
            setPadding(dp(12), dp(8), dp(12), dp(8))
            adapter = themedSpinnerAdapter(themeOptions.map { it.second })
            setSelection(themeOptions.indexOfFirst { it.first == DeskSession.config.theme }.coerceAtLeast(0), false)
            onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
                override fun onItemSelected(parent: AdapterView<*>?, view: View?, pos: Int, id: Long) {
                    val chosen = themeOptions[pos].first
                    if (chosen != DeskSession.config.theme) {
                        DeskSession.applyConfig(
                            this@SettingsActivity,
                            DeskSession.config.copy(theme = chosen, themeExplicit = true),
                        )
                        UiKit.applyTheme(this@SettingsActivity, chosen)
                        recreate()
                    }
                }
                override fun onNothingSelected(parent: AdapterView<*>?) {}
            }
        }
        col.addView(themeSpinner, matchWrap(top = 4))

        val muteRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(52)
        }
        muteRow.addView(
            TextView(this).apply {
                text = "動画選別を既定でミュート再生"
                textSize = 15f
                setTextColor(getColor(R.color.on_surface))
            },
            LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f),
        )
        val muteSwitch = Switch(this).apply {
            isChecked = DeskSession.config.defaultMuted
            setOnCheckedChangeListener { _, checked ->
                DeskSession.applyConfig(this@SettingsActivity, DeskSession.config.copy(defaultMuted = checked))
            }
        }
        muteRow.addView(muteSwitch)
        col.addView(muteRow, matchWrap(top = 12))

        root.setOnApplyWindowInsetsListener { _, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime())
            root.setPadding(bars.left, 0, bars.right, bars.bottom)
            header.setPadding(0, bars.top, 0, 0)
            insets
        }
        setContentView(root)
    }

    private fun populateUpscalePresets() {
        upscaleSection.removeAllViews()
        val info = DeskSession.info
        val presets = info?.upscalePresets.orEmpty()
        presetNames = presets.map { it.name }
        if (presets.isEmpty()) {
            upscaleSection.addView(
                TextView(this).apply {
                    text = "サーバーに清書プリセットが設定されていないか、未接続です。"
                    textSize = 13f
                    setTextColor(getColor(R.color.muted))
                },
            )
            roughSpinner = null
            cutSpinner = null
            return
        }
        val resolved = DeskSession.resolvedUpscale()

        fieldLabel(upscaleSection, "ラフ動画（1MP 化）")
        roughSpinner = presetSpinner(presetNames, resolved.rough) { chosen ->
            DeskSession.applyConfig(this, DeskSession.config.copy(roughUpscale = chosen))
        }.also { upscaleSection.addView(it, matchWrap(top = 4)) }

        fieldLabel(upscaleSection, "本動画カット（2 倍化）", top = 12)
        cutSpinner = presetSpinner(presetNames, resolved.cut) { chosen ->
            DeskSession.applyConfig(this, DeskSession.config.copy(cutUpscale = chosen))
        }.also { upscaleSection.addView(it, matchWrap(top = 4)) }
    }

    private fun presetSpinner(names: List<String>, selected: String?, onPicked: (String) -> Unit): Spinner =
        Spinner(this).apply {
            background = boxDrawable(R.color.surface_raised, R.color.border, radiusDp = 8)
            minimumHeight = dp(48)
            setPadding(dp(12), dp(8), dp(12), dp(8))
            adapter = themedSpinnerAdapter(names)
            val idx = names.indexOf(selected).coerceAtLeast(0)
            setSelection(idx, false)
            onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
                override fun onItemSelected(parent: AdapterView<*>?, view: View?, pos: Int, id: Long) {
                    names.getOrNull(pos)?.let(onPicked)
                }
                override fun onNothingSelected(parent: AdapterView<*>?) {}
            }
        }

    private fun saveAndTestConnection() {
        val primary = ServerConfig.normalizeUrl(primaryEdit.text.toString())
        if (primary == null) {
            statusView.setTextColor(getColor(R.color.danger))
            statusView.text = getString(R.string.url_invalid_primary)
            return
        }
        val fallbackRaw = fallbackEdit.text.toString().trim()
        val fallback = if (fallbackRaw.isEmpty()) "" else (ServerConfig.normalizeUrl(fallbackRaw) ?: run {
            statusView.setTextColor(getColor(R.color.danger))
            statusView.text = getString(R.string.url_invalid_fallback)
            return
        })
        val updated = DeskSession.config.copy(primaryUrl = primary, fallbackUrl = fallback)
        DeskSession.applyConfig(this, updated)
        statusView.setTextColor(getColor(R.color.muted))
        statusView.text = "接続確認中..."
        val api = DeskSession.api
        UiKit.ioExecutor.execute {
            runCatching {
                val info = api.info()
                val labels = api.labels()
                info to labels
            }.onSuccess { (info, labels) ->
                UiKit.mainHandler.post {
                    DeskSession.info = info
                    DeskSession.labels = labels
                    statusView.setTextColor(getColor(R.color.accent))
                    statusView.text = getString(R.string.conn_ok, info.version, info.upscalePresets.size)
                    populateUpscalePresets()
                    Toast.makeText(this, "設定を保存しました", Toast.LENGTH_SHORT).show()
                }
            }.onFailure { err ->
                UiKit.mainHandler.post {
                    statusView.setTextColor(getColor(R.color.danger))
                    statusView.text = getString(R.string.conn_fail, err.message ?: err.javaClass.simpleName)
                }
            }
        }
    }

    private fun sectionTitle(parent: LinearLayout, title: String, top: Int = 0) {
        parent.addView(
            TextView(this).apply {
                text = title
                textSize = 16f
                typeface = Typeface.DEFAULT_BOLD
                setTextColor(getColor(R.color.on_surface))
            },
            matchWrap(top = top),
        )
    }

    private fun fieldLabel(parent: LinearLayout, label: String, top: Int = 8) {
        parent.addView(
            TextView(this).apply {
                text = label
                textSize = 13f
                setTextColor(getColor(R.color.muted))
            },
            matchWrap(top = top),
        )
    }

    private fun urlField(initial: String): EditText = EditText(this).apply {
        setText(initial)
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
        textSize = 15f
        setTextColor(getColor(R.color.on_surface))
        setHintTextColor(getColor(R.color.muted))
        background = boxDrawable(R.color.surface_raised, R.color.border, radiusDp = 8)
        minHeight = dp(48)
        setPadding(dp(12), dp(10), dp(12), dp(10))
        isSingleLine = true
    }

    private fun matchWrap(top: Int = 0) =
        LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = dp(top)
        }
}
