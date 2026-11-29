package dev.miyabisun.videodesk

import okhttp3.MediaType.Companion.toMediaType
import okhttp3.MultipartBody
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import java.io.IOException
import java.net.URLEncoder
import java.util.concurrent.TimeUnit

class DeskRefusedException(val code: String, message: String) : IOException(message)

/**
 * Synchronous OkHttp client for video-desk's HTTP API with primary + fallback URL failover.
 * Call from background executors, never the main thread.
 */
class VideoDeskApi(private val baseUrls: List<String>) {
    @Volatile
    var activeBaseUrl: String = baseUrls.firstOrNull().orEmpty()
        private set

    private val client: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(3, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .writeTimeout(20, TimeUnit.SECONDS)
        .build()

    fun info(): DeskInfo = JsonCodec.parseInfo(request("GET", "/api/info"))

    fun labels(): List<Label> = JsonCodec.parseLabels(request("GET", "/api/labels"))

    fun jobs(labelId: String): List<Job> =
        JsonCodec.parseJobs(request("GET", "/api/jobs?label=${encode(labelId)}"))

    fun holding(): Holding = JsonCodec.parseHolding(request("GET", "/api/hold"))

    fun setHold(paused: Boolean): Holding =
        if (paused) {
            val body = JSONObject()
                .put("by", "画面")
                .put("reason", "画面から")
                .put("minutes", JSONObject.NULL)
            JsonCodec.parseHolding(request("PUT", "/api/hold", body))
        } else {
            JsonCodec.parseHolding(request("DELETE", "/api/hold"))
        }

    fun chooseTake(jobId: String, n: Int): Job =
        JsonCodec.parseJob(request("PATCH", "/api/jobs/$jobId", JSONObject().put("chosen", n)))

    fun settleTake(jobId: String, n: Int): Job =
        JsonCodec.parseJob(request("POST", "/api/jobs/$jobId/takes/$n/settle"))

    fun setMilestone(jobId: String, milestone: Boolean, chosen: Int? = null): Job {
        val body = JSONObject().put("milestone", milestone)
        if (chosen != null) body.put("chosen", chosen)
        return JsonCodec.parseJob(request("PATCH", "/api/jobs/$jobId", body))
    }

    fun setArchived(jobId: String, archived: Boolean): Job =
        JsonCodec.parseJob(request("PATCH", "/api/jobs/$jobId", JSONObject().put("archived", archived)))

    fun deleteTake(jobId: String, n: Int): Job? {
        val raw = request("DELETE", "/api/jobs/$jobId/takes/$n")
        return if (raw.isBlank()) null else JsonCodec.parseJob(raw)
    }

    fun deleteJob(jobId: String): Job? {
        val raw = request("DELETE", "/api/jobs/$jobId")
        return if (raw.isBlank()) null else JsonCodec.parseJob(raw)
    }

    fun refineTake(
        jobId: String,
        n: Int,
        upscale: Boolean = false,
        upscaleMegapixels: Double? = null,
        upscalePreset: String? = null,
    ): Job {
        val body = JSONObject()
        if (upscale) body.put("upscale", true)
        if (upscaleMegapixels != null) body.put("upscale_megapixels", upscaleMegapixels)
        if (upscalePreset != null) body.put("upscale_preset", upscalePreset)
        return JsonCodec.parseJob(request("POST", "/api/jobs/$jobId/takes/$n/refine", body))
    }

    fun upscaleTake(jobId: String, n: Int, upscalePreset: String? = null): Job {
        val body = if (upscalePreset != null) JSONObject().put("upscale_preset", upscalePreset) else null
        return JsonCodec.parseJob(request("POST", "/api/jobs/$jobId/takes/$n/upscale", body))
    }

    fun addTakes(jobId: String, model: String?, opts: TakeQualityOpts): Job {
        val body = JSONObject()
        if (model != null) body.put("model", model)
        if (opts.steps != null) body.put("steps", opts.steps)
        if (opts.megapixels != null) body.put("megapixels", opts.megapixels)
        if (opts.count > 1) body.put("count", opts.count)
        return JsonCodec.parseJob(request("POST", "/api/jobs/$jobId/takes", body))
    }

    fun createJob(draft: RetakeDraft): Job {
        val form = MultipartBody.Builder().setType(MultipartBody.FORM)
            .addFormDataPart("kind", if (draft.kind == Kind.STILL) "still" else "video")
            .addFormDataPart("label", draft.label)
            .addFormDataPart("instruction", draft.instruction)
        if (draft.kind == Kind.VIDEO) {
            if (draft.setting.isNotBlank()) form.addFormDataPart("setting", draft.setting)
            form.addFormDataPart("seconds", draft.seconds.toString())
            form.addFormDataPart("shape", draft.shape)
            if (draft.cut) form.addFormDataPart("cut", "true")
            draft.between?.let { (firstId, lastId) ->
                form.addFormDataPart("between_first", firstId)
                form.addFormDataPart("between_last", lastId)
            }
            draft.sampleSteps?.let { form.addFormDataPart("steps", it.toString()) }
            draft.megapixels?.let { form.addFormDataPart("megapixels", it.toString()) }
            draft.firstRef?.let { form.addFormDataPart("first", it) }
            draft.lastRef?.let { form.addFormDataPart("last", it) }
            for (ref in draft.refPics) form.addFormDataPart("ref", ref)
        } else {
            if (draft.baseRef != null) {
                form.addFormDataPart("base", draft.baseRef)
            } else {
                form.addFormDataPart("shape", draft.shape)
            }
            for (ref in draft.refPics) form.addFormDataPart("ref", ref)
            for (step in draft.steps) {
                if (step.instruction.isBlank()) continue
                form.addFormDataPart("step", step.instruction)
                for (ref in step.refPics) form.addFormDataPart("ref", ref)
            }
        }
        draft.model?.takeIf { it.isNotBlank() }?.let { form.addFormDataPart("model", it) }
        if (draft.count > 1) form.addFormDataPart("count", draft.count.toString())
        val body = form.build()
        return JsonCodec.parseJob(executeWithFailover { base ->
            Request.Builder().url("$base/api/jobs").post(body).build()
        })
    }

    fun importKeyframePng(
        labelId: String,
        pngBytes: ByteArray,
        title: String,
        sourceJobId: String,
        sourceTake: Int,
        sourceTimeSecs: Double?,
    ): Job {
        val multipart = MultipartBody.Builder()
            .setType(MultipartBody.FORM)
            .addFormDataPart("label", labelId)
            .addFormDataPart("milestone", "false")
            .addFormDataPart("title", title)
            .addFormDataPart("source_job", sourceJobId)
            .addFormDataPart("source_take", sourceTake.toString())
            .apply {
                if (sourceTimeSecs != null) {
                    addFormDataPart("source_time", String.format(java.util.Locale.US, "%.3f", sourceTimeSecs))
                }
            }
            .addFormDataPart(
                "picture",
                "frame.png",
                pngBytes.toRequestBody("image/png".toMediaType()),
            )
            .build()
        return JsonCodec.parseJob(executeWithFailover { base ->
            Request.Builder().url("$base/api/jobs/keyframe").post(multipart).build()
        })
    }

    fun mediaUrl(path: String): String {
        val base = activeBaseUrl.ifEmpty { baseUrls.firstOrNull().orEmpty() }
        return "$base$path"
    }

    fun takeVideoUrl(jobId: String, n: Int): String = mediaUrl("/api/jobs/$jobId/takes/$n/video")

    fun takeStillUrl(jobId: String, n: Int): String = mediaUrl("/api/jobs/$jobId/takes/$n/still")

    fun jobPictureUrl(jobId: String, file: String): String =
        mediaUrl("/api/jobs/$jobId/pictures/${encode(file)}")

    fun downloadBytes(url: String): ByteArray {
        val req = Request.Builder().url(url).get().build()
        client.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) throw IOException("HTTP ${resp.code}")
            return resp.body?.bytes() ?: ByteArray(0)
        }
    }

    private fun request(method: String, path: String, jsonBody: JSONObject? = null): String {
        val reqBody = when {
            jsonBody != null -> jsonBody.toString().toRequestBody(JSON_MEDIA)
            method == "POST" || method == "PUT" || method == "PATCH" -> ByteArray(0).toRequestBody(null)
            else -> null
        }
        return executeWithFailover { base ->
            Request.Builder().url("$base$path").method(method, reqBody).build()
        }
    }

    private fun executeWithFailover(buildRequest: (String) -> Request): String {
        val candidates = buildList {
            if (activeBaseUrl.isNotEmpty()) add(activeBaseUrl)
            baseUrls.filter { it != activeBaseUrl }.forEach(::add)
        }
        if (candidates.isEmpty()) throw IOException("接続先 URL が設定されていません")
        var lastNetworkError: IOException? = null
        for (base in candidates) {
            try {
                client.newCall(buildRequest(base)).execute().use { resp ->
                    val text = resp.body?.string().orEmpty()
                    if (resp.isSuccessful) {
                        activeBaseUrl = base
                        return text
                    }
                    val parsed = runCatching { JSONObject(text) }.getOrNull()
                    val code = parsed?.optString("error").orEmpty().ifEmpty { "http_${resp.code}" }
                    val msg = parsed?.optString("message").orEmpty().ifEmpty { "HTTP ${resp.code}" }
                    throw DeskRefusedException(code, refusalMessage(code, msg))
                }
            } catch (e: DeskRefusedException) {
                throw e
            } catch (e: IOException) {
                lastNetworkError = e
            }
        }
        throw lastNetworkError ?: IOException("サーバーに接続できませんでした")
    }

    private fun encode(s: String): String = URLEncoder.encode(s, "UTF-8").replace("+", "%20")

    companion object {
        private val JSON_MEDIA = "application/json; charset=utf-8".toMediaType()

        fun refusalMessage(code: String, fallback: String): String = when (code) {
            "no_such_upscale_preset" -> "その清書設定は選べなくなりました。設定から選び直してください"
            "upscale_not_offered" -> "サーバーにアップスケール設定がありません"
            "not_refinable" -> "このテイクは清書できません"
            "not_upscalable" -> "このテイクは 2 倍化できません"
            "not_found", "no_such_job", "no_such_take" -> "対象はすでに削除されています"
            "milestone_archived" -> "絵コンテに採用済みの仕事は保管庫へ送れません"
            "models_of_templates" -> "テンプレート静止画はモデルを個別に指定できません"
            "no_such_model" -> "そのモデルは現在サーバーで利用できません"
            "instruction_empty" -> "プロンプトを入力してください"
            "picture_gone" -> "引き継ぎ元の画像が見つかりませんでした"
            "seconds_not_offered" -> "指定した長さはサーバーで選べません"
            else -> fallback
        }
    }
}
